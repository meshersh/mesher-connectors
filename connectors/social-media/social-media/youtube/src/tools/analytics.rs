// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `queryAnalytics`: a YouTube Analytics report of the user's channel
//! (views, watch time, subscribers, likes, traffic sources, audience…), by
//! day, video, country, device or any other dimension, with rows as
//! objects and video titles added.

use mesher_connectors_kit::time::{
    civil_from_days, days_from_civil, format_day, pacific_today, relative_day,
};
use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{invalid, video_id, videos_by_id};
use crate::wire::{Client, text};

/// The metrics a report has when the call names none.
const DEFAULT_METRICS: [&str; 5] = [
    "views",
    "estimatedMinutesWatched",
    "averageViewDuration",
    "subscribersGained",
    "subscribersLost",
];

/// The most rows a report of top videos or playlists gives.
const MAX_TOP: u32 = 200;

/// The most rows a report of traffic source or playback location details
/// gives.
const MAX_DETAIL: u32 = 25;

/// A filter's value: one, or several (any of them).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum FilterValue {
    One(String),
    Many(Vec<String>),
}

/// `queryAnalytics`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QueryAnalytics {
    #[serde(default)]
    metrics: Vec<String>,
    #[serde(default)]
    dimensions: Vec<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    #[serde(default)]
    filters: Map<String, Value>,
    #[serde(default)]
    sort: Vec<String>,
    limit: Option<u32>,
    start_index: Option<u32>,
    currency: Option<String>,
}

/// Whether `name` is a metric or dimension name (letters only).
fn is_name(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphabetic())
}

/// The report's query, checked: everything but `ids`.
fn check(input: &QueryAnalytics, now: i64) -> Result<Vec<(&'static str, Option<String>)>, Failure> {
    let metrics: Vec<String> = if input.metrics.is_empty() {
        DEFAULT_METRICS
            .iter()
            .map(|name| (*name).to_owned())
            .collect()
    } else {
        input
            .metrics
            .iter()
            .map(|name| name.trim().to_owned())
            .collect()
    };
    for name in metrics.iter().chain(&input.dimensions) {
        if !is_name(name.trim()) {
            return Err(invalid(format!(
                "{name:?} is not a metric or dimension name"
            )));
        }
    }
    let today = pacific_today(now);
    let day = |field: &str, given: Option<&String>, default: &str| {
        let text = given.map_or(default, String::as_str);
        relative_day(text, today).ok_or_else(|| {
            invalid(format!(
                "{field} {text:?} is not a date: give YYYY-MM-DD, today, yesterday or NdaysAgo"
            ))
        })
    };
    let mut start = day("startDate", input.start_date.as_ref(), "28daysAgo")?;
    let mut end = day("endDate", input.end_date.as_ref(), "today")?;
    if start > end {
        return Err(invalid("startDate is after endDate"));
    }
    let filters = filters(&input.filters)?;
    let dimensions: Vec<&str> = input.dimensions.iter().map(|name| name.trim()).collect();
    if dimensions.contains(&"month") {
        start = first_of_month(start);
        end = first_of_month(end);
    }
    let top = dimensions
        .iter()
        .any(|name| matches!(*name, "video" | "playlist"));
    let detail = dimensions.iter().any(|name| {
        matches!(
            *name,
            "insightTrafficSourceDetail" | "insightPlaybackLocationDetail"
        )
    });
    let max = if detail {
        Some(MAX_DETAIL)
    } else {
        top.then_some(MAX_TOP)
    };
    if let (Some(max), Some(limit)) = (max, input.limit)
        && limit > max
    {
        return Err(invalid(format!(
            "this report gives at most {max} rows: lower limit"
        )));
    }
    let limit = input.limit.or(max.map(|max| max.min(10)));
    let mut sort: Vec<String> = input.sort.iter().map(|key| key.trim().to_owned()).collect();
    if sort.is_empty() && max.is_some() {
        sort.push(format!("-{}", metrics[0]));
    }
    if let Some(currency) = &input.currency {
        let ok = currency.len() == 3 && currency.bytes().all(|b| b.is_ascii_uppercase());
        if !ok {
            return Err(invalid("currency is an ISO 4217 code such as EUR"));
        }
    }
    Ok(vec![
        ("startDate", Some(format_day(start))),
        ("endDate", Some(format_day(end))),
        ("metrics", Some(metrics.join(","))),
        (
            "dimensions",
            (!dimensions.is_empty()).then(|| dimensions.join(",")),
        ),
        ("filters", filters),
        ("sort", (!sort.is_empty()).then(|| sort.join(","))),
        ("maxResults", limit.map(|limit| limit.to_string())),
        (
            "startIndex",
            input.start_index.map(|index| index.to_string()),
        ),
        ("currency", input.currency.clone()),
    ])
}

/// The first day of the month of `days`: a report by `month` must start
/// and end on one.
fn first_of_month(days: i64) -> i64 {
    let (year, month, _) = civil_from_days(days);
    days_from_civil(year, month, 1)
}

/// The `filters` parameter: `dimension==value[,value…]` joined by `;`
/// (a `video` filter takes ids or links).
fn filters(given: &Map<String, Value>) -> Result<Option<String>, Failure> {
    let mut parts = Vec::new();
    for (name, value) in given {
        if !is_name(name) {
            return Err(invalid(format!("{name:?} is not a dimension to filter by")));
        }
        let values: Vec<String> = match serde_json::from_value::<FilterValue>(value.clone()) {
            Ok(FilterValue::One(one)) => vec![one],
            Ok(FilterValue::Many(many)) if !many.is_empty() => many,
            _ => {
                return Err(invalid(format!(
                    "filter {name} takes a value or a list of values"
                )));
            }
        };
        let values = values
            .iter()
            .map(|value| {
                if name == "video" {
                    return video_id(value);
                }
                let value = value.trim();
                if value.is_empty() || value.contains([',', ';']) {
                    return Err(invalid(format!("filter {name} has a bad value {value:?}")));
                }
                Ok(value.to_owned())
            })
            .collect::<Result<Vec<_>, _>>()?;
        parts.push(format!("{name}=={}", values.join(",")));
    }
    Ok((!parts.is_empty()).then(|| parts.join(";")))
}

/// The report for the user's channel (its own quota), with the titles of
/// the videos in a `video` column (1 Data API unit per 50 videos).
pub fn query<T: Transport>(
    client: &mut Client<'_, T>,
    input: &QueryAnalytics,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let mut query = vec![("ids", Some("channel==MINE".to_owned()))];
    query.extend(check(input, now)?);
    let start = query[1].1.clone().unwrap_or_default();
    let end = query[2].1.clone().unwrap_or_default();
    let answer = client.report(query)?;
    let headers: &[Value] = answer
        .get("columnHeaders")
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice);
    let names: Vec<&str> = headers.iter().map(|header| text(header, "/name")).collect();
    let columns: Vec<Value> = headers
        .iter()
        .map(|header| {
            json!({
                "name": text(header, "/name"),
                "columnType": text(header, "/columnType"),
                "dataType": text(header, "/dataType"),
            })
        })
        .collect();
    let mut rows: Vec<Map<String, Value>> = answer
        .get("rows")
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
        .iter()
        .map(|row| {
            let cells = row.as_array().map_or_default(Vec::as_slice);
            names
                .iter()
                .zip(cells)
                .map(|(name, cell)| ((*name).to_owned(), cell.clone()))
                .collect()
        })
        .collect();
    if names.contains(&"video") {
        let mut ids: Vec<String> = rows
            .iter()
            .filter_map(|row| row.get("video").and_then(Value::as_str).map(str::to_owned))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        let found = videos_by_id(client, &ids, "snippet")?;
        for row in &mut rows {
            let title = found
                .iter()
                .find(|video| video.get("id") == row.get("video"))
                .and_then(|video| video.pointer("/snippet/title"));
            if let Some(title) = title {
                row.insert("videoTitle".into(), title.clone());
            }
        }
    }
    structured(&json!({
        "startDate": start,
        "endDate": end,
        "columns": columns,
        "rows": rows,
        "quotaUnits": client.units,
    }))
}
