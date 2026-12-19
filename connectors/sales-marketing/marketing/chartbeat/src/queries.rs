// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The Historical API (Advanced Queries): one-time queries, submitted,
//! checked and fetched in one call, and recurring reports.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, Client, Pause, Query, api_error, bounded, format_day, id, invalid, iso, period, required,
    rows, timezone, upstream,
};

/// Page metrics, as Chartbeat names them.
const PAGE_METRICS: [&str; 8] = [
    "page_avg_scroll",
    "page_avg_time",
    "page_scroll_starts",
    "page_total_time",
    "page_uniques",
    "page_views",
    "page_views_loyal",
    "page_views_quality",
];

/// Video metrics.
const VIDEO_METRICS: [&str; 4] = [
    "video_avg_time",
    "video_loads",
    "video_play_rate",
    "video_plays",
];

/// Page dimensions.
const PAGE_DIMENSIONS: [&str; 41] = [
    "author",
    "canonical_referrer",
    "city",
    "client_day",
    "client_hour",
    "client_minute",
    "contenttype",
    "country",
    "device",
    "distribution",
    "internal_path",
    "os",
    "page_load_hist",
    "pagetype",
    "pagewidth_hist",
    "path",
    "publish_date",
    "referrer",
    "referrer_type",
    "region",
    "scroll_hist",
    "section",
    "site_experience",
    "sponsor",
    "subdomain",
    "subscriber",
    "title",
    "time_hist",
    "tz_day",
    "tz_hour",
    "tz_minute",
    "tz_month",
    "utc_day",
    "utc_hour",
    "utc_minute",
    "utm_campaign",
    "utm_content",
    "utm_medium",
    "utm_source",
    "utm_term",
    "visit_frequency",
];

/// Video dimensions.
const VIDEO_DIMENSIONS: [&str; 12] = [
    "device",
    "page_path",
    "play_state",
    "tz_day",
    "tz_hour",
    "tz_minute",
    "tz_month",
    "utc_day",
    "utc_hour",
    "utc_minute",
    "video_path",
    "video_title",
];

/// Page filters.
const PAGE_FILTERS: [&str; 25] = [
    "author",
    "canonical_referrer",
    "city",
    "contenttype",
    "country",
    "device",
    "distribution",
    "internal_path",
    "path",
    "pagetype",
    "publish_date",
    "referrer",
    "referrer_type",
    "section",
    "site_experience",
    "sponsor",
    "subdomain",
    "subscriber",
    "title",
    "utm_campaign",
    "utm_content",
    "utm_medium",
    "utm_source",
    "utm_term",
    "visit_frequency",
];

/// Video filters.
const VIDEO_FILTERS: [&str; 3] = ["device", "page_path", "video_path"];

/// The pauses between status checks, in seconds; the last repeats.
const PAUSES: [u64; 4] = [3, 5, 10, 10];

/// The longest a call waits for a query.
const MAX_WAIT: u64 = 240;

/// Page or video data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Endpoint {
    #[default]
    Page,
    Video,
}

impl Endpoint {
    /// Its name in paths and parameters.
    fn name(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Video => "video",
        }
    }

    /// Its metrics, dimensions and filters.
    fn columns(
        self,
    ) -> (
        &'static [&'static str],
        &'static [&'static str],
        &'static [&'static str],
    ) {
        match self {
            Self::Page => (&PAGE_METRICS, &PAGE_DIMENSIONS, &PAGE_FILTERS),
            Self::Video => (&VIDEO_METRICS, &VIDEO_DIMENSIONS, &VIDEO_FILTERS),
        }
    }

    /// The host its queries name: video data's has `video@` in front.
    fn host(self, host: String) -> String {
        if self == Self::Video && !host.starts_with("video@") {
            format!("video@{host}")
        } else {
            host
        }
    }
}

/// A sort order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Order {
    Desc,
    Asc,
}

/// What a one-time and a recurring query share, as the agent wrote it.
struct Fields<'a> {
    metrics: &'a [String],
    dimensions: &'a [String],
    filters: &'a Map<String, Value>,
    sort_column: Option<&'a str>,
    sort_order: Option<Order>,
    limit: Option<u32>,
    timezone: Option<&'a str>,
    endpoint: Option<Endpoint>,
}

/// A checked query: its endpoint, its parameters and its filters.
struct Spec {
    endpoint: Endpoint,
    params: Query,
    filters: Vec<(String, String)>,
}

/// `fields` checked against the endpoint's columns.
///
/// # Errors
///
/// [`Failure::Connector`] for anything Chartbeat would refuse.
fn spec(fields: &Fields<'_>) -> Result<Spec, Failure> {
    let endpoint = fields.endpoint.unwrap_or_default();
    let (metrics, dimensions, filters) = endpoint.columns();
    if fields.metrics.is_empty() {
        return Err(invalid(format!(
            "metrics is empty: name at least one of {}",
            metrics.join(", ")
        )));
    }
    let known = |kind: &str, given: &[String], allowed: &[&str]| -> Result<Vec<String>, Failure> {
        given
            .iter()
            .map(|item| {
                let item = item.trim();
                if allowed.contains(&item) {
                    Ok(item.to_owned())
                } else {
                    Err(invalid(format!(
                        "{kind} {item:?} is not one of the {} endpoint's: {}",
                        endpoint.name(),
                        allowed.join(", ")
                    )))
                }
            })
            .collect()
    };
    let metric_names = known("metric", fields.metrics, metrics)?;
    let dimension_names = known("dimension", fields.dimensions, dimensions)?;
    let sort = match fields.sort_column {
        Some(column) => required("sortColumn", column)?,
        None => metric_names[0].clone(),
    };
    if !metric_names.contains(&sort) && !dimension_names.contains(&sort) {
        return Err(invalid(format!(
            "sortColumn {sort:?} must be one of the query's metrics or dimensions"
        )));
    }
    let order = match fields.sort_order {
        Some(Order::Asc) => "asc",
        _ => "desc",
    };
    let mut params: Query = vec![("metrics", metric_names.join(","))];
    if !dimension_names.is_empty() {
        params.push(("dimensions", dimension_names.join(",")));
    }
    params.extend([
        ("sort_column", sort),
        ("sort_order", order.to_owned()),
        (
            "limit",
            bounded("limit", fields.limit, 100, 1, 10_000)?.to_string(),
        ),
        ("tz", timezone(fields.timezone)?),
    ]);
    let filters = fields
        .filters
        .iter()
        .map(|(name, value)| filter(endpoint, filters, name, value))
        .collect::<Result<_, _>>()?;
    Ok(Spec {
        endpoint,
        params,
        filters,
    })
}

/// A filter as a query parameter: its name and its values, joined with
/// commas.
///
/// # Errors
///
/// [`Failure::Connector`] for a filter the endpoint lacks or a value that
/// is blank or not text.
fn filter(
    endpoint: Endpoint,
    allowed: &[&str],
    name: &str,
    value: &Value,
) -> Result<(String, String), Failure> {
    if !allowed.contains(&name) {
        return Err(invalid(format!(
            "filter {name:?} is not one of the {} endpoint's: {}",
            endpoint.name(),
            allowed.join(", ")
        )));
    }
    let field = format!("filters.{name}");
    let values = match value {
        Value::String(text) => vec![required(&field, text)?],
        Value::Array(items) if !items.is_empty() => items
            .iter()
            .map(|item| match item {
                Value::String(text) => required(&field, text),
                _ => Err(invalid(format!("{field} must hold text"))),
            })
            .collect::<Result<_, _>>()?,
        _ => {
            return Err(invalid(format!("{field} must be text or a list of text")));
        }
    };
    if name == "publish_date" && values != ["match_query_range"] {
        return Err(invalid(
            "filters.publish_date takes only match_query_range (articles published in the range)",
        ));
    }
    Ok((name.to_owned(), values.join(",")))
}

/// `runHistoricalQuery`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RunQuery {
    host: Option<String>,
    start: Option<String>,
    end: Option<String>,
    #[serde(default)]
    metrics: Vec<String>,
    #[serde(default)]
    dimensions: Vec<String>,
    #[serde(default)]
    filters: Map<String, Value>,
    sort_column: Option<String>,
    sort_order: Option<Order>,
    limit: Option<u32>,
    timezone: Option<String>,
    endpoint: Option<Endpoint>,
    query_id: Option<String>,
    wait_seconds: Option<u64>,
}

impl RunQuery {
    /// Whether any field of a new query is given.
    fn has_query(&self) -> bool {
        !self.metrics.is_empty()
            || !self.dimensions.is_empty()
            || !self.filters.is_empty()
            || self.start.is_some()
            || self.end.is_some()
            || self.sort_column.is_some()
            || self.sort_order.is_some()
            || self.limit.is_some()
            || self.timezone.is_some()
            || self.endpoint.is_some()
    }
}

/// Submits a one-time query (or takes `queryId`), waits for it and
/// returns its rows.
///
/// # Errors
///
/// [`Failure::Connector`] for input Chartbeat would refuse, and as
/// [`Client::get`].
pub(crate) fn run_query<T: Transport>(
    client: &mut Client<'_, T>,
    input: &RunQuery,
    pause: &mut impl Pause,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let wait = input.wait_seconds.unwrap_or(60);
    if wait > MAX_WAIT {
        return Err(invalid(format!(
            "waitSeconds must be at most {MAX_WAIT}, not {wait}"
        )));
    }
    let host = client.host(input.host.as_deref())?;
    let (host, query_id) = if let Some(given) = &input.query_id {
        if input.has_query() {
            return Err(invalid(
                "give queryId alone (with host and waitSeconds) to resume a query, or a new \
                 query without it",
            ));
        }
        (host, id("queryId", given)?)
    } else {
        let spec = spec(&Fields {
            metrics: &input.metrics,
            dimensions: &input.dimensions,
            filters: &input.filters,
            sort_column: input.sort_column.as_deref(),
            sort_order: input.sort_order,
            limit: input.limit,
            timezone: input.timezone.as_deref(),
            endpoint: input.endpoint,
        })?;
        let (first, last) = period(input.start.as_deref(), input.end.as_deref(), today)?;
        let host = spec.endpoint.host(host);
        let mut query: Query = vec![
            ("host", host.clone()),
            ("endpoint", spec.endpoint.name().to_owned()),
            ("start", format_day(first)),
            ("end", format_day(last)),
        ];
        query.extend(spec.params);
        let path = format!("query/v2/submit/{}/", spec.endpoint.name());
        let body = client.get(Api::Main, &path, &query, &spec.filters)?;
        let query_id = body["query_id"]
            .as_str()
            .ok_or_else(|| upstream("a submitted query without a query_id"))?
            .to_owned();
        (host, query_id)
    };
    wait_for(client, &host, &query_id, wait, pause)
}

/// Checks query `query_id` until it completes (then fetches its rows) or
/// `wait` seconds have passed (then answers its status).
///
/// # Errors
///
/// [`Failure::Api`] when Chartbeat deleted the query, and as
/// [`Client::get`].
fn wait_for<T: Transport>(
    client: &mut Client<'_, T>,
    host: &str,
    query_id: &str,
    wait: u64,
    pause: &mut impl Pause,
) -> Result<ToolResponse, Failure> {
    let query: Query = vec![("query_id", query_id.to_owned()), ("host", host.to_owned())];
    let mut waited = 0;
    let mut step = 0;
    loop {
        let body = client.get(Api::Main, "query/v2/status/", &query, &[])?;
        let status = body["status"].as_str().unwrap_or("unknown").to_owned();
        let mut out = json!({
            "host": host,
            "queryId": query_id,
            "status": status,
            "waitedSeconds": waited,
        });
        match status.as_str() {
            "completed" | "downloaded" => {
                let mut fetch = query.clone();
                fetch.push(("format", "json".to_owned()));
                let rows = rows(client.get(Api::Main, "query/v2/fetch/", &fetch, &[])?);
                out["rowCount"] = json!(rows.len());
                out["rows"] = Value::Array(rows);
                return structured(&out);
            }
            "deleted" => {
                return Err(api_error(format!(
                    "Chartbeat deleted query {query_id}: submit it again"
                )));
            }
            _ if waited >= wait => return structured(&out),
            _ => {}
        }
        let seconds = PAUSES[step.min(PAUSES.len() - 1)].min(wait - waited);
        pause.pause(seconds);
        waited += seconds;
        step += 1;
    }
}

/// An input naming a site only.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Site {
    host: Option<String>,
}

/// A recurring query's fields as the list sends them, their names here,
/// and whether they are Unix times.
const REPORT_FIELDS: [(&str, &str, bool); 15] = [
    ("query_id", "queryId", false),
    ("query_name", "name", false),
    ("status", "status", false),
    ("date_range", "dateRange", false),
    ("endpoint", "endpoint", false),
    ("metrics", "metrics", false),
    ("dimensions", "dimensions", false),
    ("filters", "filters", false),
    ("sort_column", "sortColumn", false),
    ("row_limit", "rowLimit", false),
    ("query_timezone", "timezone", false),
    ("email_addresses", "emailAddresses", false),
    ("next_report_time", "nextReportTime", true),
    ("query_submission_ts", "submittedAt", true),
    ("expiration_ts", "expiresAt", true),
];

/// The site's active recurring queries.
///
/// # Errors
///
/// As [`Client::get`].
pub(crate) fn list_recurring<T: Transport>(
    client: &mut Client<'_, T>,
    input: &Site,
) -> Result<ToolResponse, Failure> {
    let host = client.host(input.host.as_deref())?;
    let body = client.get(
        Api::Dash,
        "query/v2/recurring/list/",
        &vec![("host", host.clone())],
        &[],
    )?;
    let reports: Vec<Value> = body["queries"]
        .as_array()
        .map_or_default(|queries| queries.iter().map(report).collect());
    structured(&json!({ "host": host, "count": reports.len(), "reports": reports }))
}

/// A recurring query from the list, with readable names and UTC times.
fn report(query: &Value) -> Value {
    let mut out = Map::new();
    for (from, to, time) in REPORT_FIELDS {
        if let Some(value) = query.get(from) {
            let value = match value.as_i64() {
                Some(seconds) if time => Value::String(iso(seconds)),
                _ => value.clone(),
            };
            out.insert(to.to_owned(), value);
        }
    }
    Value::Object(out)
}

/// `getRecurringReport`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetRecurring {
    host: Option<String>,
    query_id: String,
    run_id: Option<String>,
}

/// A recurring query's state, its past runs and the rows of its latest
/// completed run (or of `runId`).
///
/// # Errors
///
/// [`Failure::Connector`] for an ID that cannot be one, and as
/// [`Client::get`].
pub(crate) fn get_recurring<T: Transport>(
    client: &mut Client<'_, T>,
    input: &GetRecurring,
) -> Result<ToolResponse, Failure> {
    let host = client.host(input.host.as_deref())?;
    let query_id = id("queryId", &input.query_id)?;
    let run_id = input
        .run_id
        .as_deref()
        .map(|run| id("runId", run))
        .transpose()?;
    let query: Query = vec![("query_id", query_id.clone()), ("host", host.clone())];
    let mut out = Map::new();
    out.insert("host".to_owned(), Value::String(host.clone()));
    out.insert("queryId".to_owned(), Value::String(query_id));
    let fetch = if let Some(run) = run_id {
        out.insert("runId".to_owned(), Value::String(run.clone()));
        Some((
            "query/v2/fetch/",
            vec![
                ("query_id", run),
                ("host", host),
                ("format", "json".to_owned()),
            ],
        ))
    } else {
        let status = client.get(Api::Main, "query/v2/recurring/status/", &query, &[])?;
        out.insert("status".to_owned(), status["status"].clone());
        out.insert("runStatus".to_owned(), status["run_status"].clone());
        let mut latest = query.clone();
        latest.push(("format", "json".to_owned()));
        (status["run_status"] == "completed").then_some(("query/v2/recurring/fetch/", latest))
    };
    let runs = client.get(Api::Main, "query/v2/recurring/runs/", &query, &[])?;
    let runs: Vec<Value> = runs["runs"].as_array().map_or_default(|runs| {
        runs.iter()
            .map(|run| {
                let through = run["max_ts"]
                    .as_i64()
                    .map_or(Value::Null, |seconds| Value::String(iso(seconds)));
                json!({ "runId": run["run_id"], "through": through })
            })
            .collect()
    });
    out.insert("runs".to_owned(), Value::Array(runs));
    if let Some((path, params)) = fetch {
        let rows = rows(client.get(Api::Main, path, &params, &[])?);
        out.insert("rowCount".to_owned(), json!(rows.len()));
        out.insert("rows".to_owned(), Value::Array(rows));
    }
    structured(&Value::Object(out))
}

/// `createRecurringReport`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CreateRecurring {
    host: Option<String>,
    date_range: DateRange,
    metrics: Vec<String>,
    #[serde(default)]
    dimensions: Vec<String>,
    #[serde(default)]
    filters: Map<String, Value>,
    sort_column: Option<String>,
    sort_order: Option<Order>,
    limit: Option<u32>,
    timezone: Option<String>,
    endpoint: Option<Endpoint>,
    #[serde(default)]
    emails: Vec<String>,
    user_id: Option<u64>,
}

/// How often a recurring query runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum DateRange {
    Day,
    Week,
    Month,
}

impl DateRange {
    /// Its name as Chartbeat takes it.
    fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
        }
    }
}

/// Submits a recurring query.
///
/// # Errors
///
/// [`Failure::Connector`] for input Chartbeat would refuse, and as
/// [`Client::get`].
pub(crate) fn create_recurring<T: Transport>(
    client: &mut Client<'_, T>,
    input: &CreateRecurring,
) -> Result<ToolResponse, Failure> {
    let host = client.host(input.host.as_deref())?;
    let spec = spec(&Fields {
        metrics: &input.metrics,
        dimensions: &input.dimensions,
        filters: &input.filters,
        sort_column: input.sort_column.as_deref(),
        sort_order: input.sort_order,
        limit: input.limit,
        timezone: input.timezone.as_deref(),
        endpoint: input.endpoint,
    })?;
    let emails = input
        .emails
        .iter()
        .map(|email| {
            let email = email.trim();
            if email.contains('@') && !email.contains([',', ' ']) {
                Ok(email.to_owned())
            } else {
                Err(invalid(format!(
                    "emails: {email:?} is not an email address"
                )))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if input.user_id == Some(0) {
        return Err(invalid("userId must be at least 1"));
    }
    let host = spec.endpoint.host(host);
    let mut query: Query = vec![
        ("host", host.clone()),
        ("endpoint", spec.endpoint.name().to_owned()),
        ("date_range", input.date_range.name().to_owned()),
    ];
    query.extend(spec.params);
    let mut extra = spec.filters;
    if !emails.is_empty() {
        extra.push(("email".to_owned(), emails.join(",")));
    }
    extra.extend(
        input
            .user_id
            .map(|user| ("user_id".to_owned(), user.to_string())),
    );
    let path = format!("query/v2/recurring/submit/{}/", spec.endpoint.name());
    let body = client.get(Api::Main, &path, &query, &extra)?;
    let query_id = body["query_id"]
        .as_str()
        .ok_or_else(|| upstream("a submitted query without a query_id"))?;
    structured(&json!({
        "host": host,
        "queryId": query_id,
        "dateRange": input.date_range.name(),
        "endpoint": spec.endpoint.name(),
    }))
}

/// `cancelRecurringReport`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CancelRecurring {
    host: Option<String>,
    query_id: String,
}

/// Cancels a recurring query.
///
/// # Errors
///
/// [`Failure::Connector`] for an ID that cannot be one, and as
/// [`Client::get`].
pub(crate) fn cancel_recurring<T: Transport>(
    client: &mut Client<'_, T>,
    input: &CancelRecurring,
) -> Result<ToolResponse, Failure> {
    let host = client.host(input.host.as_deref())?;
    let query_id = id("queryId", &input.query_id)?;
    client.get(
        Api::Main,
        "query/v2/recurring/cancel/",
        &vec![("query_id", query_id.clone()), ("host", host.clone())],
        &[],
    )?;
    structured(&json!({ "host": host, "queryId": query_id, "cancelled": true }))
}
