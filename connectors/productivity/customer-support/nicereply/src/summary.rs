// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getScoreSummary`: CSAT, NPS and CES over a window, computed from the
//! responses (Nicereply's API has no report endpoint), for the whole
//! account or by agent or survey.

use std::collections::BTreeMap;

use mesher_connectors_kit::time::DAY;
use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::lookup::Lookup;
use crate::responses::Scope;
use crate::{Api, MAX_PAGE, Moment, iso, list, moment};

/// The most pages of 100 responses a summary reads.
const MAX_SUMMARY_PAGES: u64 = 50;

/// How the summary is split.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum GroupBy {
    Agent,
    Survey,
}

/// `getScoreSummary` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Get {
    survey: Option<String>,
    agent: Option<String>,
    group: Option<String>,
    from: Option<Moment>,
    to: Option<Moment>,
    group_by: Option<GroupBy>,
}

/// The scores of one scale.
#[derive(Default)]
struct Tally {
    answers: u64,
    sum: i64,
    positive: u64,
    neutral: u64,
    negative: u64,
    scores: BTreeMap<i64, u64>,
}

impl Tally {
    fn add(&mut self, score: i64, sentiment: Option<&str>) {
        self.answers += 1;
        self.sum = self.sum.saturating_add(score);
        match sentiment {
            Some("positive") => self.positive += 1,
            Some("neutral") => self.neutral += 1,
            Some(_) => self.negative += 1,
            None => {}
        }
        *self.scores.entry(score).or_default() += 1;
    }

    /// The scale's summary: the average, the sentiment counts, the score
    /// (NPS: promoters' share minus detractors', in points; other scales:
    /// the positive share, in percent) and how often each score came.
    #[expect(
        clippy::cast_precision_loss,
        reason = "counts of responses stay far below 2^52"
    )]
    fn summary(&self, scale: &str) -> Value {
        let count = self.answers as f64;
        let share = |part: u64| round(part as f64 * 100.0 / count);
        let (score, kind) = if scale == "NPS" {
            (
                round((self.positive as f64 - self.negative as f64) * 100.0 / count),
                "nps",
            )
        } else {
            (share(self.positive), "positivePercent")
        };
        let distribution: Vec<Value> = self
            .scores
            .iter()
            .map(|(score, count)| json!({ "score": score, "count": count }))
            .collect();
        json!({
            "scale": scale,
            "answers": self.answers,
            "average": round(self.sum as f64 / count),
            "positive": self.positive,
            "neutral": self.neutral,
            "negative": self.negative,
            "score": score,
            "scoreKind": kind,
            "positivePercent": share(self.positive),
            "negativePercent": share(self.negative),
            "distribution": distribution,
        })
    }
}

/// `value` to two decimals.
fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// The tallies of a set of responses, by scale (in the order first seen).
#[derive(Default)]
struct Scales {
    responses: u64,
    tallies: Vec<(String, Tally)>,
}

impl Scales {
    fn add(&mut self, lookup: &Lookup, response: &Value) {
        self.responses += 1;
        for answer in list(response.get("answers")) {
            let shaped = lookup.answer(answer);
            let (Some(scale), Some(score)) = (shaped["scale"].as_str(), shaped["score"].as_i64())
            else {
                continue;
            };
            let at = if let Some(at) = self.tallies.iter().position(|(name, _)| name == scale) {
                at
            } else {
                self.tallies.push((scale.to_owned(), Tally::default()));
                self.tallies.len() - 1
            };
            self.tallies[at].1.add(score, shaped["sentiment"].as_str());
        }
    }

    fn summary(&self) -> Vec<Value> {
        self.tallies
            .iter()
            .map(|(scale, tally)| tally.summary(scale))
            .collect()
    }
}

/// `getScoreSummary`: every response in the window (30 days to now when
/// left out), up to 5,000, tallied by scale, and by agent or survey when
/// asked.
pub(crate) fn get(api: &mut Api<'_>, input: &Get, now: i64) -> Result<ToolResponse, Failure> {
    let from = input
        .from
        .as_ref()
        .map_or(Ok(now.div_euclid(DAY) * DAY - 30 * DAY), |from| {
            moment("from", from, false, now)
        })?;
    let to = input
        .to
        .as_ref()
        .map_or(Ok(now), |to| moment("to", to, true, now))?;
    Scope::check(
        input.agent.as_deref(),
        input.group.as_deref(),
        Some(from),
        Some(to),
    )?;
    let mut lookup = Lookup::load(api)?;
    let scope = Scope::resolve(
        api,
        &mut lookup,
        input.survey.as_deref(),
        input.agent.as_deref(),
        input.group.as_deref(),
        (Some(from), Some(to)),
    )?;
    let mut all = Scales::default();
    let mut groups: Vec<(String, Scales)> = Vec::new();
    let key = match input.group_by {
        Some(GroupBy::Agent) => "feedback_object_id",
        Some(GroupBy::Survey) => "survey_id",
        None => "",
    };
    let mut truncated = false;
    for page in 1..=MAX_SUMMARY_PAGES {
        let (items, more, _) = scope.page(api, page, MAX_PAGE)?;
        for item in &items {
            all.add(&lookup, item);
            if input.group_by.is_some() {
                let id = item[key].as_str().unwrap_or_default().to_owned();
                let at = if let Some(at) = groups.iter().position(|(known, _)| *known == id) {
                    at
                } else {
                    groups.push((id, Scales::default()));
                    groups.len() - 1
                };
                groups[at].1.add(&lookup, item);
            }
        }
        if !more {
            break;
        }
        truncated = page == MAX_SUMMARY_PAGES;
    }
    let mut out = Map::new();
    out.insert("from".into(), Value::from(iso(from)));
    out.insert("to".into(), Value::from(iso(to)));
    out.insert("responses".into(), Value::from(all.responses));
    out.insert("truncated".into(), Value::Bool(truncated));
    out.insert("scales".into(), Value::Array(all.summary()));
    if let Some(by) = input.group_by {
        let names = if by == GroupBy::Survey {
            lookup.surveys(api)?.to_vec()
        } else {
            lookup.agents.clone()
        };
        let field = if by == GroupBy::Survey {
            "name"
        } else {
            "full_name"
        };
        let rows: Vec<Value> = groups
            .iter()
            .map(|(id, scales)| {
                let name = names
                    .iter()
                    .find(|item| item["id"].as_str() == Some(id))
                    .map_or(Value::Null, |item| item[field].clone());
                json!({
                    "id": id,
                    "name": name,
                    "responses": scales.responses,
                    "scales": scales.summary(),
                })
            })
            .collect();
        out.insert("groups".into(), Value::Array(rows));
    }
    structured(&out)
}
