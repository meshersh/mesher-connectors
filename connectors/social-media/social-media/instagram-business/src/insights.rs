// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getInsights`: an account's metrics (views, reach, engagement, follows,
//! audience) over a range, or one post's, reel's or story's.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::accounts::account_id;
use crate::{Api, Data, Time, call, ig_id, invalid, range};

/// The account metrics read unless a call names some: each takes
/// `period=day` with `metric_type=total_value`.
const ACCOUNT_METRICS: [&str; 6] = [
    "views",
    "reach",
    "accounts_engaged",
    "total_interactions",
    "profile_views",
    "website_clicks",
];

/// The media metrics read unless a call names some: the ones posts, reels
/// and stories all have.
const MEDIA_METRICS: [&str; 4] = ["views", "reach", "total_interactions", "shares"];

/// The most metrics or breakdowns one call names.
const MAX_NAMES: usize = 30;

const PERIODS: [&str; 6] = [
    "day",
    "week",
    "days_28",
    "month",
    "lifetime",
    "total_over_range",
];
const METRIC_TYPES: [&str; 2] = ["total_value", "time_series"];
const TIMEFRAMES: [&str; 6] = [
    "this_week",
    "this_month",
    "last_14_days",
    "last_30_days",
    "last_90_days",
    "prev_month",
];

/// `getInsights`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetInsights {
    account_id: Option<String>,
    media_id: Option<String>,
    metrics: Option<Vec<String>>,
    period: Option<String>,
    metric_type: Option<String>,
    breakdown: Option<Vec<String>>,
    timeframe: Option<String>,
    since: Option<Time>,
    until: Option<Time>,
}

#[derive(Debug, Deserialize)]
struct RawMetric {
    name: String,
    period: Option<String>,
    title: Option<String>,
    values: Option<Vec<RawValue>>,
    total_value: Option<RawTotal>,
}

#[derive(Debug, Deserialize)]
struct RawValue {
    #[serde(default)]
    value: Value,
    end_time: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawTotal {
    value: Option<Value>,
    #[serde(default)]
    breakdowns: Vec<RawBreakdown>,
}

#[derive(Debug, Deserialize)]
struct RawBreakdown {
    #[serde(default)]
    dimension_keys: Vec<String>,
    #[serde(default)]
    results: Vec<RawResult>,
}

#[derive(Debug, Deserialize)]
struct RawResult {
    #[serde(default)]
    dimension_values: Vec<String>,
    #[serde(default)]
    value: Value,
}

/// One value of a time series.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Point {
    value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_time: Option<String>,
}

/// A breakdown's results, each keyed by its dimensions.
#[derive(Debug, Serialize)]
struct Breakdown {
    dimensions: Vec<String>,
    results: Vec<Slice>,
}

#[derive(Debug, Serialize)]
struct Slice {
    dimensions: Map<String, Value>,
    value: Value,
}

#[derive(Debug, Serialize)]
struct Metric {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    period: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total: Option<Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    values: Vec<Point>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    breakdowns: Vec<Breakdown>,
}

impl From<RawMetric> for Metric {
    fn from(raw: RawMetric) -> Self {
        let (mut total, breakdowns) = match raw.total_value {
            Some(total) => (total.value, total.breakdowns),
            None => (None, Vec::new()),
        };
        let mut values = raw.values.unwrap_or_default();
        // A media metric comes as one value without an end time: its total.
        if total.is_none() && values.len() == 1 && values[0].end_time.is_none() {
            total = values.pop().map(|point| point.value);
        }
        Self {
            name: raw.name,
            period: raw.period,
            title: raw.title,
            total,
            values: values
                .into_iter()
                .map(|point| Point {
                    value: point.value,
                    end_time: point.end_time,
                })
                .collect(),
            breakdowns: breakdowns
                .into_iter()
                .map(|breakdown| Breakdown {
                    results: breakdown
                        .results
                        .into_iter()
                        .map(|result| Slice {
                            dimensions: breakdown
                                .dimension_keys
                                .iter()
                                .cloned()
                                .zip(result.dimension_values.into_iter().map(Value::String))
                                .collect(),
                            value: result.value,
                        })
                        .collect(),
                    dimensions: breakdown.dimension_keys,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Insights {
    #[serde(skip_serializing_if = "Option::is_none")]
    account_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_id: Option<String>,
    metrics: Vec<Metric>,
}

/// `names` joined with commas when each is a metric or breakdown name
/// (lowercase letters, digits and `_`), at most 30; else an error naming
/// `field`.
fn names(names: &[String], field: &str) -> Result<String, Failure> {
    let ok = (1..=MAX_NAMES).contains(&names.len())
        && names.iter().all(|name| {
            !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        });
    if ok {
        Ok(names.join(","))
    } else {
        Err(invalid(format!(
            "{field}: name 1 to {MAX_NAMES} metrics such as views or reach (lowercase, with _)"
        )))
    }
}

/// `value` when it is one of `allowed`; else an error naming `field`.
fn one_of(value: Option<&str>, allowed: &[&str], field: &str) -> Result<Option<String>, Failure> {
    match value.map(str::trim) {
        None => Ok(None),
        Some(value) if allowed.contains(&value) => Ok(Some(value.to_owned())),
        Some(value) => Err(invalid(format!(
            "{field} {value:?}: use one of {}",
            allowed.join(", ")
        ))),
    }
}

/// An account's metrics over a range, or one media object's.
pub fn get_insights(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetInsights,
) -> Result<ToolResponse, Failure> {
    let metrics = match &input.metrics {
        Some(metrics) => Some(names(metrics, "metrics")?),
        None => None,
    };
    let breakdown = match &input.breakdown {
        Some(breakdown) => Some(names(breakdown, "breakdown")?),
        None => None,
    };
    let period = one_of(input.period.as_deref(), &PERIODS, "period")?;
    if let Some(media_id) = input.media_id.as_deref() {
        let account_only = input.account_id.is_some()
            || input.metric_type.is_some()
            || input.timeframe.is_some()
            || input.since.is_some()
            || input.until.is_some();
        if account_only {
            return Err(invalid(
                "accountId, metricType, timeframe, since and until are for account insights: leave them out with mediaId",
            ));
        }
        let media_id = ig_id(media_id, "mediaId")?;
        let found: Data<RawMetric> = call(
            transport,
            api.get(
                &format!("{media_id}/insights"),
                vec![
                    (
                        "metric",
                        Some(metrics.unwrap_or_else(|| MEDIA_METRICS.join(","))),
                    ),
                    ("period", period),
                    ("breakdown", breakdown),
                ],
            ),
        )?;
        return structured(&Insights {
            account_id: None,
            media_id: Some(media_id.to_owned()),
            metrics: found.data.into_iter().map(Metric::from).collect(),
        });
    }
    let metric_type = one_of(input.metric_type.as_deref(), &METRIC_TYPES, "metricType")?;
    let timeframe = one_of(input.timeframe.as_deref(), &TIMEFRAMES, "timeframe")?;
    let (since, until) = range(input.since.as_ref(), input.until.as_ref())?;
    let account_id = account_id(api, transport, input.account_id.as_deref())?;
    let found: Data<RawMetric> = call(
        transport,
        api.get(
            &format!("{account_id}/insights"),
            vec![
                (
                    "metric",
                    Some(metrics.unwrap_or_else(|| ACCOUNT_METRICS.join(","))),
                ),
                ("period", Some(period.unwrap_or_else(|| "day".into()))),
                (
                    "metric_type",
                    Some(metric_type.unwrap_or_else(|| "total_value".into())),
                ),
                ("breakdown", breakdown),
                ("timeframe", timeframe),
                ("since", since.map(|since| since.to_string())),
                ("until", until.map(|until| until.to_string())),
            ],
        ),
    )?;
    structured(&Insights {
        account_id: Some(account_id),
        media_id: None,
        metrics: found.data.into_iter().map(Metric::from).collect(),
    })
}
