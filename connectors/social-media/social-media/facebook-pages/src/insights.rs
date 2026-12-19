// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getInsights`: a Page's metrics over days, weeks or 28 days, or a post's
//! lifetime metrics.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Api, List, Time, call, graph_id, invalid};

/// The Page metrics `getInsights` reads unless a call names some: views of
/// the Page's content and the people reached, engagement, new follows,
/// Page views and video views (Graph API v27; `page_impressions*` and
/// `page_fans*` are gone).
const PAGE_METRICS: [&str; 6] = [
    "page_media_view",
    "page_total_media_view_unique",
    "page_post_engagements",
    "page_daily_follows_unique",
    "page_views_total",
    "page_video_views",
];

/// The post metrics `getInsights` reads unless a call names some.
const POST_METRICS: [&str; 4] = [
    "post_media_view",
    "post_total_media_view_unique",
    "post_clicks",
    "post_reactions_by_type_total",
];

/// The most metrics one call asks for.
const MAX_METRICS: usize = 25;

/// The longest `since`-`until` window Graph serves: 90 days.
const MAX_WINDOW: i64 = 90 * 86_400;

/// The date preset a Page call without dates reads.
const DEFAULT_PRESET: &str = "last_7d";

/// Graph's date presets.
const PRESETS: [&str; 20] = [
    "today",
    "yesterday",
    "this_week_mon_today",
    "this_week_sun_today",
    "last_week_mon_sun",
    "last_week_sun_sat",
    "this_month",
    "last_month",
    "this_quarter",
    "last_quarter",
    "this_year",
    "last_year",
    "last_3d",
    "last_7d",
    "last_14d",
    "last_28d",
    "last_30d",
    "last_90d",
    "maximum",
    "data_maximum",
];

/// The span each value of a metric covers.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Period {
    Day,
    Week,
    #[serde(rename = "days_28")]
    Days28,
    Month,
    Lifetime,
    TotalOverRange,
}

impl Period {
    fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Days28 => "days_28",
            Self::Month => "month",
            Self::Lifetime => "lifetime",
            Self::TotalOverRange => "total_over_range",
        }
    }
}

/// `getInsights`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetInsights {
    page_id: String,
    post_id: Option<String>,
    metrics: Option<Vec<String>>,
    period: Option<Period>,
    since: Option<Time>,
    until: Option<Time>,
    date_preset: Option<String>,
}

/// The dates of an insights call, as Graph's query pairs.
fn window(input: &GetInsights) -> Result<Vec<(&'static str, Option<String>)>, Failure> {
    let since = input
        .since
        .as_ref()
        .map(|time| time.seconds("since"))
        .transpose()?;
    let until = input
        .until
        .as_ref()
        .map(|time| time.seconds("until"))
        .transpose()?;
    if let (Some(since), Some(until)) = (since, until) {
        if since >= until {
            return Err(invalid("since must be before until"));
        }
        if until - since > MAX_WINDOW {
            return Err(invalid(
                "Facebook serves at most 90 days of insights at once: shorten since–until",
            ));
        }
    }
    let preset = match input.date_preset.as_deref().map(str::trim) {
        Some(preset) if since.is_some() || until.is_some() => {
            return Err(invalid(format!(
                "datePreset {preset} or since/until, not both"
            )));
        }
        Some(preset) if PRESETS.contains(&preset) => Some(preset.to_owned()),
        Some(preset) => {
            return Err(invalid(format!(
                "datePreset {preset:?}: use one of {}",
                PRESETS.join(", ")
            )));
        }
        None if since.is_none() && until.is_none() && input.post_id.is_none() => {
            Some(DEFAULT_PRESET.to_owned())
        }
        None => None,
    };
    Ok(vec![
        ("since", since.map(|at| at.to_string())),
        ("until", until.map(|at| at.to_string())),
        ("date_preset", preset),
    ])
}

/// The metric names to ask for, checked.
fn metrics(input: &GetInsights) -> Result<Vec<String>, Failure> {
    let Some(named) = &input.metrics else {
        let defaults: &[&str] = if input.post_id.is_some() {
            &POST_METRICS
        } else {
            &PAGE_METRICS
        };
        return Ok(defaults.iter().map(|name| (*name).to_owned()).collect());
    };
    if named.is_empty() || named.len() > MAX_METRICS {
        return Err(invalid(format!("metrics: name 1 to {MAX_METRICS} metrics")));
    }
    named
        .iter()
        .map(|name| {
            let name = name.trim();
            let shape_ok = !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
            if shape_ok {
                Ok(name.to_owned())
            } else {
                Err(invalid(format!(
                    "metrics {name:?}: use a Graph metric name such as page_media_view"
                )))
            }
        })
        .collect()
}

#[derive(Debug, Deserialize)]
struct RawMetric {
    name: String,
    #[serde(default)]
    period: String,
    title: Option<String>,
    description: Option<String>,
    #[serde(default)]
    values: Vec<RawValue>,
}

#[derive(Debug, Deserialize)]
struct RawValue {
    #[serde(default)]
    value: Value,
    end_time: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Point {
    #[serde(skip_serializing_if = "Option::is_none")]
    end_time: Option<String>,
    value: Value,
}

#[derive(Debug, Serialize)]
struct Metric {
    name: String,
    period: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sum: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    latest: Option<Value>,
    values: Vec<Point>,
}

impl From<RawMetric> for Metric {
    fn from(metric: RawMetric) -> Self {
        let sum = if metric.period == "day" {
            metric
                .values
                .iter()
                .map(|point| point.value.as_i64())
                .sum::<Option<i64>>()
        } else {
            None
        };
        Self {
            sum,
            latest: metric.values.last().map(|point| point.value.clone()),
            values: metric
                .values
                .into_iter()
                .map(|point| Point {
                    end_time: point.end_time,
                    value: point.value,
                })
                .collect(),
            name: metric.name,
            period: metric.period,
            title: metric.title,
            description: metric.description,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Insights {
    page_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    post_id: Option<String>,
    count: usize,
    metrics: Vec<Metric>,
}

/// A Page's or a post's insights, each metric with its values, its latest
/// value and, for daily values, their sum.
pub fn get_insights(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetInsights,
) -> Result<ToolResponse, Failure> {
    let post_id = input
        .post_id
        .as_deref()
        .map(|id| graph_id(id, "postId").map(str::to_owned))
        .transpose()?;
    let names = metrics(input)?;
    let mut query = vec![("metric", Some(names.join(",")))];
    let period = match (input.period, &post_id) {
        (Some(period), _) => Some(period),
        (None, None) => Some(Period::Day),
        (None, Some(_)) => None,
    };
    query.push(("period", period.map(|period| period.name().to_owned())));
    query.extend(window(input)?);
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let token = api.page_token(transport, &page_id)?;
    let object = post_id.as_deref().unwrap_or(&page_id);
    let path = format!("{object}/insights");
    let raw: List<RawMetric> = call(transport, api.get(&path, query, &token))?;
    let metrics: Vec<Metric> = raw.data.into_iter().map(Metric::from).collect();
    structured(&Insights {
        page_id,
        post_id,
        count: metrics.len(),
        metrics,
    })
}
