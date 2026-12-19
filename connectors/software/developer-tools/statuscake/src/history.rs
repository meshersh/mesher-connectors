// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What a check recorded over a period: an uptime check's up and down
//! periods (with its uptime and downtime), the alerts it sent and its test
//! results; a pagespeed check's runs and their aggregates.

use mesher_connectors_kit::time::{DAY, parse_time};
use mesher_connectors_kit::{Failure, Transport};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::checks::Kind;
use crate::{Client, Id, bounded, camelize, invalid, iso, moment};

/// `getCheckHistory`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetCheckHistory {
    kind: Option<Kind>,
    check_id: Id,
    from: Option<String>,
    to: Option<String>,
    include: Option<Vec<String>>,
    limit: Option<usize>,
}

/// The sections an uptime check has.
const UPTIME_SECTIONS: [&str; 3] = ["periods", "alerts", "results"];

/// The most periods read: a check has one each time it goes up or down.
const MOST_PERIODS: usize = 1000;

/// An uptime or pagespeed check's history from `from` to `to`.
pub(crate) fn get_check_history(
    client: &mut Client<'_, impl Transport>,
    args: &GetCheckHistory,
    now: i64,
) -> Result<Map<String, Value>, Failure> {
    let kind = args.kind.unwrap_or(Kind::Uptime);
    let sections: &[&str] = match kind {
        Kind::Uptime => &UPTIME_SECTIONS,
        Kind::Pagespeed => &["results"],
        other => {
            return Err(invalid(format!(
                "{} checks keep no history here: getCheck shows their state",
                other.path()
            )));
        }
    };
    let id = args.check_id.digits("checkId")?;
    let to = args
        .to
        .as_deref()
        .map_or(Ok(now), |to| moment("to", to, now))?;
    let from = args
        .from
        .as_deref()
        .map_or(Ok(to - 7 * DAY), |from| moment("from", from, now))?;
    if from >= to {
        return Err(invalid(format!(
            "from ({}) must be before to ({})",
            iso(from),
            iso(to)
        )));
    }
    let include = match &args.include {
        Some(include) if !include.is_empty() => include.clone(),
        _ => sections
            .iter()
            .map(|section| (*section).to_owned())
            .collect(),
    };
    if let Some(other) = include
        .iter()
        .find(|section| !sections.contains(&section.as_str()))
    {
        return Err(invalid(format!(
            "include {other:?} is not one of {} for a {} check",
            sections.join(", "),
            kind.path()
        )));
    }
    let limit = bounded("limit", args.limit, 100, 1, 1000)?;
    let mut out = Map::new();
    out.insert("kind".into(), json!(kind.path()));
    out.insert("checkId".into(), json!(id));
    out.insert("from".into(), json!(iso(from)));
    out.insert("to".into(), json!(iso(to)));
    let base = format!("{}/{id}", kind.path());
    let wants = |section: &str| include.iter().any(|given| given == section);
    let mut more = Vec::new();
    if wants("periods") {
        let path = format!("{base}/periods");
        let (periods, truncated) = periods(client, &path, from, to, now)?;
        out.extend(periods);
        if truncated {
            more.push("periods");
        }
    }
    if wants("alerts") {
        let (alerts, truncated, _) = client.records(&format!("{base}/alerts"), from, to, limit)?;
        out.insert("alerts".into(), camelize(&Value::Array(alerts)));
        if truncated {
            more.push("alerts");
        }
    }
    if wants("results") {
        let path = format!("{base}/history");
        let (results, truncated, metadata) = client.records(&path, from, to, limit)?;
        out.extend(results_of(kind, &results, &metadata));
        if truncated {
            more.push("results");
        }
    }
    if !more.is_empty() {
        out.insert("more".into(), json!(more));
    }
    Ok(out)
}

/// The up and down periods at `path` from `from` to `to`, with the one
/// going on at `from`, summed up; and whether more were left unread.
fn periods(
    client: &mut Client<'_, impl Transport>,
    path: &str,
    from: i64,
    to: i64,
    now: i64,
) -> Result<(Map<String, Value>, bool), Failure> {
    let (periods, truncated, _) = client.records(path, from, to, MOST_PERIODS)?;
    let earlier = if truncated {
        None
    } else {
        let (before, _, _) = client.records(path, 0, from, 1)?;
        before.into_iter().next().filter(|period| {
            period["ended_at"]
                .as_str()
                .and_then(parse_time)
                .is_none_or(|end| end > from)
        })
    };
    Ok((uptime(&periods, earlier.as_ref(), from, to, now), truncated))
}

/// Test results with their average and, for a pagespeed check, the
/// aggregates `StatusCake` gives over the period.
fn results_of(kind: Kind, results: &[Value], metadata: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    let (field, name) = if kind == Kind::Pagespeed {
        ("loadtime", "averageLoadMs")
    } else {
        ("performance", "averageResponseMs")
    };
    if let Some(average) = average(results, field) {
        out.insert(name.into(), json!(average));
    }
    if metadata["aggregates"].is_object() {
        out.insert("aggregates".into(), camelize(&metadata["aggregates"]));
    }
    out.insert("results".into(), camelize(&Value::Array(results.to_vec())));
    out
}

/// The mean of `field` over the `results` that timed something (a failed
/// test gives 0), rounded, when any did.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "a mean of response times, far inside both"
)]
fn average(results: &[Value], field: &str) -> Option<i64> {
    let values: Vec<f64> = results
        .iter()
        .filter_map(|result| result[field].as_f64())
        .filter(|value| *value > 0.0)
        .collect();
    if values.is_empty() {
        None
    } else {
        Some((values.iter().sum::<f64>() / values.len() as f64).round() as i64)
    }
}

/// The periods (newest first) and what they add up to from `from` to
/// `to`: the seconds down, the outages and the uptime over the time known,
/// counting the period `earlier` that was going on at `from`.
fn uptime(
    periods: &[Value],
    earlier: Option<&Value>,
    from: i64,
    to: i64,
    now: i64,
) -> Map<String, Value> {
    let mut rows = Vec::new();
    let mut down = 0;
    let mut outages = 0;
    let mut known_from = to;
    for period in periods.iter().chain(earlier) {
        let Some(start) = period["created_at"].as_str().and_then(parse_time) else {
            continue;
        };
        let end = period["ended_at"].as_str().and_then(parse_time);
        let status = period["status"].as_str().unwrap_or_default();
        let (first, last) = (start.max(from), end.unwrap_or(now).min(to));
        known_from = known_from.min(first);
        if status == "down" && last > first {
            down += last - first;
            outages += 1;
        }
        let mut row = Map::new();
        row.insert("status".into(), json!(status));
        row.insert("startedAt".into(), json!(iso(start)));
        row.insert(
            "endedAt".into(),
            end.map_or(Value::Null, |end| json!(iso(end))),
        );
        row.insert("durationSeconds".into(), json!(end.unwrap_or(now) - start));
        rows.push(Value::Object(row));
    }
    let mut out = Map::new();
    let known = to - known_from;
    if known > 0 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "seconds in a window, far inside f64's exact range"
        )]
        let percent = 100.0 * (known - down) as f64 / known as f64;
        out.insert(
            "uptimePercent".into(),
            json!((percent * 1000.0).round() / 1000.0),
        );
    }
    out.insert("downSeconds".into(), json!(down));
    out.insert("outages".into(), json!(outages));
    out.insert("periods".into(), Value::Array(rows));
    out
}
