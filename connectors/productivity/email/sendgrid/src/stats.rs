// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Email statistics: the account's (`GET /v3/stats`) or its categories'
//! (`GET /v3/categories/stats`), per day, week or month, with totals and
//! the rates people ask for.

use mesher_connectors_kit::{Failure, Transport, structured, with_query};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::sendgrid::{fetch, invalid, str_of};
use crate::time::date;

/// The most categories one stats request takes.
const MAX_CATEGORIES: usize = 10;

/// How the stats are grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    /// Per day.
    #[default]
    Day,
    /// Per week.
    Week,
    /// Per month.
    Month,
}

impl Period {
    /// `SendGrid`'s `aggregated_by`.
    const fn query(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

/// The input of `getEmailStats`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetEmailStats {
    start_date: String,
    end_date: Option<String>,
    #[serde(default)]
    aggregated_by: Period,
    #[serde(default)]
    categories: Vec<String>,
}

/// `getEmailStats`: requests, deliveries, opens, clicks, bounces, spam
/// reports and unsubscribes over a date range, per period, with totals
/// and rates; per category when `categories` are given.
pub fn get_email_stats(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetEmailStats,
) -> Result<ToolResponse, Failure> {
    let start = date("startDate", &input.start_date)?;
    let end = input
        .end_date
        .as_deref()
        .map(|end| date("endDate", end))
        .transpose()?;
    if end.as_deref().is_some_and(|end| end < start.as_str()) {
        return Err(invalid("endDate comes before startDate"));
    }
    let categories: Vec<String> = input
        .categories
        .iter()
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty())
        .collect();
    if categories.len() > MAX_CATEGORIES {
        return Err(invalid(format!(
            "at most {MAX_CATEGORIES} categories at a time"
        )));
    }
    let mut query = vec![
        ("start_date", Some(start.clone())),
        ("end_date", end.clone()),
        (
            "aggregated_by",
            Some(input.aggregated_by.query().to_owned()),
        ),
    ];
    query.extend(categories.iter().map(|c| ("categories", Some(c.clone()))));
    let path = if categories.is_empty() {
        "/v3/stats"
    } else {
        "/v3/categories/stats"
    };
    let days: Vec<Value> = fetch(transport, api.get(&with_query(path, query)))?;
    let mut totals = Map::new();
    let mut by_category: Vec<(String, Map<String, Value>)> =
        categories.iter().map(|c| (c.clone(), Map::new())).collect();
    let mut periods = Vec::new();
    for day in &days {
        let when = str_of(day, "date");
        let rows = day.get("stats").and_then(Value::as_array);
        for row in rows.into_iter().flatten() {
            let metrics = row.get("metrics").and_then(Value::as_object);
            let metrics = metrics.cloned().unwrap_or_default();
            add(&mut totals, &metrics);
            if categories.is_empty() {
                periods.push(json!({ "date": when, "metrics": metrics }));
            } else {
                let name = str_of(row, "name");
                if let Some((_, sums)) = by_category
                    .iter_mut()
                    .find(|(c, _)| c.eq_ignore_ascii_case(name))
                {
                    add(sums, &metrics);
                }
                periods.push(json!({ "date": when, "category": name, "metrics": metrics }));
            }
        }
    }
    let mut out = json!({
        "startDate": start,
        "endDate": end,
        "aggregatedBy": input.aggregated_by.query(),
        "totals": totals,
        "rates": rates(&totals),
        "periods": periods,
    });
    if !categories.is_empty() {
        out["byCategory"] = by_category
            .into_iter()
            .map(|(category, sums)| {
                json!({ "category": category, "totals": sums, "rates": rates(&sums) })
            })
            .collect();
    }
    structured(&out)
}

/// Adds every whole-number metric of `metrics` into `sums`.
fn add(sums: &mut Map<String, Value>, metrics: &Map<String, Value>) {
    for (key, value) in metrics {
        if let Some(value) = value.as_i64() {
            let total = sums.get(key).and_then(Value::as_i64).unwrap_or_default();
            sums.insert(key.clone(), json!(total + value));
        }
    }
}

/// The rates of `totals`, as fractions rounded to 4 places (`null` when
/// there is nothing to divide by): delivery and bounce rates of requests,
/// the others of deliveries, opens and clicks by unique recipients.
fn rates(totals: &Map<String, Value>) -> Value {
    let get = |key: &str| totals.get(key).and_then(Value::as_i64).unwrap_or_default();
    #[expect(
        clippy::cast_precision_loss,
        reason = "email counts stay far below 2^52"
    )]
    let ratio = |part: &str, whole: &str| {
        let whole = get(whole);
        if whole == 0 {
            Value::Null
        } else {
            json!((get(part) as f64 / whole as f64 * 10_000.0).round() / 10_000.0)
        }
    };
    json!({
        "delivery": ratio("delivered", "requests"),
        "bounce": ratio("bounces", "requests"),
        "uniqueOpen": ratio("unique_opens", "delivered"),
        "uniqueClick": ratio("unique_clicks", "delivered"),
        "spamReport": ratio("spam_reports", "delivered"),
        "unsubscribe": ratio("unsubscribes", "delivered"),
    })
}
