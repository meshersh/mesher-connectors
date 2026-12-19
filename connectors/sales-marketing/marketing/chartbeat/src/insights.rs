// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The Headline Testing API and the Conversion API's top articles.

use mesher_connectors_kit::time::{DAY, parse_time, relative_day};
use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Api, Client, Query, bounded, format_day, invalid, period, rows, timezone};

/// `getHeadlineTests`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct HeadlineTests {
    host: Option<String>,
    report: Option<Report>,
    start: Option<String>,
    end: Option<String>,
    timezone: Option<String>,
    test_type: Option<TestType>,
    status: Option<TestStatus>,
    limit: Option<u32>,
}

/// Which headline testing report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Report {
    #[default]
    Tests,
    Variants,
    Raw,
}

impl Report {
    /// Its name in the answer, and the endpoint that serves it.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Tests => ("tests", "summary_report"),
            Self::Variants => ("variants", "variant_report"),
            Self::Raw => ("raw", "raw_data"),
        }
    }
}

/// Which kind of test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TestType {
    All,
    Headline,
    Image,
    HeadlineAndImage,
}

impl TestType {
    /// Its name as Chartbeat takes it.
    fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Headline => "headline",
            Self::Image => "image",
            Self::HeadlineAndImage => "headline_and_image",
        }
    }
}

/// Which tests the raw report covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum TestStatus {
    All,
    Active,
    Archived,
}

impl TestStatus {
    /// Its name as Chartbeat takes it.
    fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Active => "active",
            Self::Archived => "archived",
        }
    }
}

/// A headline testing report over a period.
///
/// # Errors
///
/// [`Failure::Connector`] for input Chartbeat would refuse, and as
/// [`Client::get`].
pub(crate) fn headline_tests<T: Transport>(
    client: &mut Client<'_, T>,
    input: &HeadlineTests,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let host = client.host(input.host.as_deref())?;
    let report = input.report.unwrap_or_default();
    if input.status.is_some() && report != Report::Raw {
        return Err(invalid(
            "status applies to the raw report only: tests and variants cover finished tests",
        ));
    }
    let (first, last) = period(input.start.as_deref(), input.end.as_deref(), today)?;
    let (start, end) = (format_day(first), format_day(last));
    let mut query: Query = vec![
        ("host", host.clone()),
        ("start", start.clone()),
        ("end", end.clone()),
        ("tz", timezone(input.timezone.as_deref())?),
    ];
    query.extend(
        input
            .test_type
            .map(|kind| ("test_type", kind.name().to_owned())),
    );
    query.extend(
        input
            .status
            .map(|status| ("status", status.name().to_owned())),
    );
    if let Some(limit) = input.limit {
        query.push((
            "limit",
            bounded("limit", Some(limit), 1, 1, 10_000)?.to_string(),
        ));
    }
    let (name, endpoint) = report.names();
    let path = format!("mab/htapi/v1/experiments/{endpoint}/");
    let tests = rows(client.get(Api::Main, &path, &query, &[])?);
    structured(&json!({
        "host": host,
        "report": name,
        "start": start,
        "end": end,
        "count": tests.len(),
        "tests": tests,
    }))
}

/// `getTopConvertingArticles`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TopConverting {
    host: Option<String>,
    event_type: String,
    start: Option<String>,
    end: Option<String>,
    limit: Option<u32>,
}

/// The actions of a conversion event.
const ACTIONS: [&str; 4] = ["shown", "start", "complete", "cancel"];

/// The articles that drove the most events of a type.
///
/// # Errors
///
/// [`Failure::Connector`] for input Chartbeat would refuse, and as
/// [`Client::get`].
pub(crate) fn top_converting<T: Transport>(
    client: &mut Client<'_, T>,
    input: &TopConverting,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let host = client.host(input.host.as_deref())?;
    let event_type = event_type(&input.event_type)?;
    let limit = bounded("limit", input.limit, 10, 1, 1000)?;
    let start = input
        .start
        .as_deref()
        .map(|given| moment("start", given, today))
        .transpose()?;
    let end = input
        .end
        .as_deref()
        .map(|given| moment("end", given, today))
        .transpose()?;
    if let (Some((start, from)), Some((end, to))) = (&start, &end)
        && to <= from
    {
        return Err(invalid(format!("end {end} must come after start {start}")));
    }
    let start = start.map(|(text, _)| text);
    let end = end.map(|(text, _)| text);
    let mut query: Query = vec![("host", host.clone())];
    query.extend(start.clone().map(|start| ("start", start)));
    query.extend(end.clone().map(|end| ("end", end)));
    query.extend([
        ("sort_event_type", event_type.clone()),
        ("limit", limit.to_string()),
    ]);
    let body = client.get(
        Api::Main,
        "milkyway_dashboard/v1/top_articles_by_event_type",
        &query,
        &[],
    )?;
    let articles: Vec<Value> = body
        .pointer("/data/top_pages")
        .and_then(Value::as_array)
        .map_or_default(|pages| {
            pages
                .iter()
                .map(|page| {
                    json!({
                        "path": page["attribution_path"],
                        "count": page["sort_value"],
                        "events": page["event_types"],
                    })
                })
                .collect()
        });
    let mut out = json!({ "host": host, "eventType": event_type });
    if let Some(start) = start {
        out["start"] = Value::String(start);
    }
    if let Some(end) = end {
        out["end"] = Value::String(end);
    }
    out["count"] = json!(articles.len());
    out["articles"] = Value::Array(articles);
    structured(&out)
}

/// `given` as an event type: a lowercase category, `_` and an action.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else.
fn event_type(given: &str) -> Result<String, Failure> {
    let given = given.trim();
    let category = ACTIONS
        .iter()
        .find_map(|action| given.strip_suffix(&format!("_{action}")))
        .unwrap_or_default();
    if category.is_empty()
        || !category
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(invalid(format!(
            "eventType {given:?} is not a category and an action such as paywall_complete \
             (actions: {})",
            ACTIONS.join(", ")
        )));
    }
    Ok(given.to_owned())
}

/// A moment as the Conversion API takes it: an ISO 8601 date-time kept
/// as given, or a day (`YYYY-MM-DD`, `today`, `yesterday`, `NdaysAgo`) at
/// midnight UTC; with its Unix time.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else; `field` names the input.
fn moment(field: &str, given: &str, today: i64) -> Result<(String, i64), Failure> {
    let given = given.trim();
    if given.contains('T')
        && let Some(seconds) = parse_time(given)
    {
        return Ok((given.to_owned(), seconds));
    }
    match relative_day(given, today) {
        Some(day) => Ok((format!("{}T00:00:00Z", format_day(day)), day * DAY)),
        None => Err(invalid(format!(
            "{field} {given:?} is not a moment: give an ISO 8601 date-time such as \
             2026-12-18T00:00:00Z, or YYYY-MM-DD, today, yesterday or NdaysAgo"
        ))),
    }
}
