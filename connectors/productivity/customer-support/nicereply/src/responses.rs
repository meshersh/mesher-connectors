// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `findResponses` (by survey, agent, group, time, score, sentiment,
//! comment, tag, customer or ticket) and `getResponse` (one response with
//! its survey, customer, issue status and ticket link).

use mesher_connectors_kit::{Failure, structured, with_query};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::lookup::{Lookup, named};
use crate::{Api, MAX_PAGE, Moment, fold, invalid, iso, list, moment, pick, uuid};

/// The most pages `findResponses` reads in one call.
const MAX_SCAN: u64 = 10;

/// A score's sentiment by the account's thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Sentiment {
    Positive,
    Neutral,
    Negative,
}

impl Sentiment {
    fn as_str(self) -> &'static str {
        match self {
            Self::Positive => "positive",
            Self::Neutral => "neutral",
            Self::Negative => "negative",
        }
    }
}

/// The responses a tool reads: one list Nicereply keeps (all, a survey's,
/// an agent's or a group's), with the survey checked here when the list
/// is an agent's or a group's, and the time window.
pub(crate) struct Scope {
    path: String,
    pub(crate) survey: Option<String>,
    window: (Option<i64>, Option<i64>),
}

impl Scope {
    /// Checks the filters before anything is sent.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when both an agent and a group are given, a
    /// time is unreadable, or `from` comes after `to`.
    pub(crate) fn check(
        agent: Option<&str>,
        group: Option<&str>,
        from: Option<i64>,
        to: Option<i64>,
    ) -> Result<(), Failure> {
        if agent.is_some() && group.is_some() {
            return Err(invalid(
                "give agent or group, not both: an agent's responses are already narrower",
            ));
        }
        if let (Some(from), Some(to)) = (from, to)
            && from > to
        {
            return Err(invalid(format!(
                "from ({}) comes after to ({})",
                iso(from),
                iso(to)
            )));
        }
        Ok(())
    }

    /// The list to read for `survey`, `agent` or `group` (ids or names).
    ///
    /// # Errors
    ///
    /// A tool error listing the choices when a name matches none or
    /// several; else as [`Api::get`].
    pub(crate) fn resolve(
        api: &mut Api<'_>,
        lookup: &mut Lookup,
        survey: Option<&str>,
        agent: Option<&str>,
        group: Option<&str>,
        window: (Option<i64>, Option<i64>),
    ) -> Result<Self, Failure> {
        let survey = match survey {
            Some(survey) => Some(lookup.survey_id(api, survey)?),
            None => None,
        };
        let (path, survey) = if let Some(agent) = agent {
            let id = lookup.agent_id(agent)?;
            (format!("/feedback-objects/{id}/responses"), survey)
        } else if let Some(group) = group {
            let id = group_id(api, group)?;
            (format!("/feedback-object-groups/{id}/responses"), survey)
        } else if let Some(id) = survey {
            (format!("/surveys/{id}/responses"), None)
        } else {
            ("/responses".to_owned(), None)
        };
        Ok(Self {
            path,
            survey,
            window,
        })
    }

    /// Page `page` of the responses, `size` a page: the responses, whether
    /// a next page exists, and how many the list holds.
    ///
    /// # Errors
    ///
    /// As [`Api::get`].
    pub(crate) fn page(
        &self,
        api: &mut Api<'_>,
        page: u64,
        size: u64,
    ) -> Result<(Vec<Value>, bool, Value), Failure> {
        let (from, to) = self.window;
        let url = with_query(
            &self.path,
            [
                ("created_after", from.map(iso)),
                ("created_before", to.map(iso)),
                ("page", Some(page.to_string())),
                ("per_page", Some(size.to_string())),
            ],
        );
        let answer = api.get(&url)?;
        let items: Vec<Value> = list(answer.get("data"))
            .iter()
            .filter(|item| {
                self.survey
                    .as_ref()
                    .is_none_or(|survey| item["survey_id"].as_str() == Some(survey))
            })
            .cloned()
            .collect();
        Ok((
            items,
            crate::has_next(&answer),
            answer["pagination"]["total"].clone(),
        ))
    }
}

/// The id of the group `name` names: an id as given, else the one group
/// with that name.
fn group_id(api: &mut Api<'_>, name: &str) -> Result<String, Failure> {
    if crate::is_uuid(name.trim()) {
        return Ok(fold(name));
    }
    let groups = api.all("/feedback-object-groups")??.0;
    named("group", name, &groups, &["name"])
}

/// `findResponses` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    survey: Option<String>,
    agent: Option<String>,
    group: Option<String>,
    from: Option<Moment>,
    to: Option<Moment>,
    sentiment: Option<Sentiment>,
    min_score: Option<i64>,
    max_score: Option<i64>,
    with_comment: Option<bool>,
    tag: Option<String>,
    customer_id: Option<String>,
    ticket_id: Option<String>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// The checks `findResponses` makes on a shaped response.
struct Filters {
    sentiment: Option<Sentiment>,
    min_score: Option<i64>,
    max_score: Option<i64>,
    with_comment: Option<bool>,
    tag: Option<String>,
    customer: Option<String>,
    ticket: Option<String>,
}

impl Filters {
    /// Whether any check is made on the responses Nicereply sends.
    fn any(&self) -> bool {
        self.sentiment.is_some()
            || self.min_score.is_some()
            || self.max_score.is_some()
            || self.with_comment.is_some()
            || self.tag.is_some()
            || self.customer.is_some()
            || self.ticket.is_some()
    }

    /// Whether `response` (shaped) passes every check.
    fn keep(&self, response: &Value) -> bool {
        let score = response["score"].as_i64();
        self.sentiment
            .is_none_or(|wanted| response["sentiment"] == wanted.as_str())
            && self
                .min_score
                .is_none_or(|min| score.is_some_and(|score| score >= min))
            && self
                .max_score
                .is_none_or(|max| score.is_some_and(|score| score <= max))
            && self
                .with_comment
                .is_none_or(|wanted| response["comment"].is_string() == wanted)
            && self.tag.as_ref().is_none_or(|tag| {
                list(response.get("tags"))
                    .iter()
                    .any(|name| name.as_str().is_some_and(|name| fold(name) == *tag))
            })
            && self
                .customer
                .as_ref()
                .is_none_or(|customer| response["customerId"] == customer.as_str())
            && self
                .ticket
                .as_ref()
                .is_none_or(|ticket| response["ticketId"] == ticket.as_str())
    }
}

/// `findResponses`: pages of the responses (newest first) that pass the
/// filters, read until `limit` match, the list ends or ten pages were read.
pub(crate) fn find(api: &mut Api<'_>, input: &Find, now: i64) -> Result<ToolResponse, Failure> {
    let limit = input.limit.unwrap_or(25);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_PAGE}")));
    }
    let first = input.page.unwrap_or(1);
    if first == 0 {
        return Err(invalid("page counts from 1"));
    }
    let from = input
        .from
        .as_ref()
        .map(|from| moment("from", from, false, now))
        .transpose()?;
    let to = input
        .to
        .as_ref()
        .map(|to| moment("to", to, true, now))
        .transpose()?;
    Scope::check(input.agent.as_deref(), input.group.as_deref(), from, to)?;
    if let (Some(min), Some(max)) = (input.min_score, input.max_score)
        && min > max
    {
        return Err(invalid(format!("minScore {min} is above maxScore {max}")));
    }
    let customer = input
        .customer_id
        .as_deref()
        .map(|id| uuid("customerId", id))
        .transpose()?;
    let filters = Filters {
        sentiment: input.sentiment,
        min_score: input.min_score,
        max_score: input.max_score,
        with_comment: input.with_comment,
        tag: input.tag.as_deref().map(fold),
        customer,
        ticket: input
            .ticket_id
            .as_deref()
            .map(|ticket| ticket.trim().to_owned()),
    };
    let mut lookup = Lookup::load(api)?;
    let scope = Scope::resolve(
        api,
        &mut lookup,
        input.survey.as_deref(),
        input.agent.as_deref(),
        input.group.as_deref(),
        (from, to),
    )?;
    let size = if filters.any() || scope.survey.is_some() {
        MAX_PAGE
    } else {
        limit.max(10)
    };
    let mut found = Vec::new();
    let mut scanned = 0_usize;
    let mut total = Value::Null;
    let mut page = first;
    let next_page = loop {
        let (items, more, count) = scope.page(api, page, size)?;
        if page == first {
            total = count;
        }
        scanned += items.len();
        found.extend(
            items
                .iter()
                .map(|item| lookup.response(item))
                .filter(|response| filters.keep(response)),
        );
        let done = found.len() >= usize::try_from(limit).unwrap_or(usize::MAX);
        if !more {
            break Value::Null;
        }
        if done || page.saturating_sub(first) + 1 >= MAX_SCAN {
            break Value::from(page.saturating_add(1));
        }
        page = page.saturating_add(1);
    };
    structured(&json!({
        "total": total,
        "pageSize": size,
        "scanned": scanned,
        "responses": found,
        "nextPage": next_page,
    }))
}

/// `getResponse` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Get {
    id: String,
}

/// `getResponse`: the response, then its survey, customer, issue status
/// and ticket link; a refused part is under `errors`.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let id = uuid("id", &input.id)?;
    let response = api.get(&format!("/responses/{id}"))?["data"].clone();
    let lookup = Lookup::load(api)?;
    let mut out = Map::new();
    out.insert("response".into(), lookup.response(&response));
    let mut errors = Map::new();
    let survey = response["survey_id"].as_str().unwrap_or_default();
    match api.try_get(&format!("/surveys/{survey}"))? {
        Ok(answer) => {
            out.insert(
                "survey".into(),
                Value::Object(pick(&answer["data"], &["id", "name", "distribution"])),
            );
        }
        Err(refused) => {
            errors.insert("survey".into(), Value::from(refused.0));
        }
    }
    if let Some(customer) = response["customer_id"].as_str() {
        match api.try_get(&format!("/customers/{customer}"))? {
            Ok(answer) => {
                out.insert("customer".into(), crate::customers::shape(&answer["data"]));
            }
            Err(refused) => {
                errors.insert("customer".into(), Value::from(refused.0));
            }
        }
    }
    match api.try_get(&format!("/responses/{id}/issue-status"))? {
        Ok(answer) => {
            out.insert("issueStatus".into(), answer["data"]["issue_status"].clone());
        }
        Err(refused) => {
            errors.insert("issueStatus".into(), Value::from(refused.0));
        }
    }
    if response["ticket_id"].is_string() {
        match api.try_get(&format!("/responses/{id}/ticket-link"))? {
            Ok(answer) => {
                out.insert("ticketLink".into(), answer["data"]["ticket_link"].clone());
            }
            Err(refused) => {
                errors.insert("ticketLink".into(), Value::from(refused.0));
            }
        }
    }
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&out)
}
