// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Chartbeat through its REST APIs at `https://api.chartbeat.com`: live
//! concurrents, engagement, referrers, locations and top pages (Real-Time),
//! one-time and recurring Advanced Queries (Historical), headline tests and
//! the articles that drive conversions. The recurring report list lives on
//! `https://dashapi.chartbeat.com`.
//!
//! The host adds the user's API key as the `X-CB-AK` header after a request
//! leaves the component, so this code never sees it. Every call names a
//! site with `host`: the tool's, else the `host` input.

use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::{DAY, civil_from_days, relative_day};
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, cut, finish, refusal, with_query,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::{Map, Value};

mod insights;
mod live;
mod queries;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.chartbeat.com";

/// Where the dashboard API (the recurring report list) is unless the
/// `dashapi_base_url` input says otherwise.
pub const DEFAULT_DASHAPI_BASE_URL: &str = "https://dashapi.chartbeat.com";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-chartbeat/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Chartbeat";

/// The connector.
#[derive(Debug)]
pub struct Chartbeat;

impl Connector for Chartbeat {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(
            &request,
            &mut HostTransport,
            &HostSettings,
            &mut HostPause,
            now(),
        ))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Chartbeat);

/// Seconds since the Unix epoch, for relative dates.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or_default()
        })
}

/// Waits between checks of a running query.
pub trait Pause {
    /// Waits `seconds`.
    fn pause(&mut self, seconds: u64);
}

/// Sleeps on the host's clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostPause;

impl Pause for HostPause {
    fn pause(&mut self, seconds: u64) {
        std::thread::sleep(Duration::from_secs(seconds));
    }
}

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    GetLiveOverview,
    GetLiveTopPages,
    RunHistoricalQuery,
    ListRecurringReports,
    GetRecurringReport,
    CreateRecurringReport,
    CancelRecurringReport,
    GetHeadlineTests,
    GetTopConvertingArticles,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "getLiveOverview" => Ok(Self::GetLiveOverview),
            "getLiveTopPages" => Ok(Self::GetLiveTopPages),
            "runHistoricalQuery" => Ok(Self::RunHistoricalQuery),
            "listRecurringReports" => Ok(Self::ListRecurringReports),
            "getRecurringReport" => Ok(Self::GetRecurringReport),
            "createRecurringReport" => Ok(Self::CreateRecurringReport),
            "cancelRecurringReport" => Ok(Self::CancelRecurringReport),
            "getHeadlineTests" => Ok(Self::GetHeadlineTests),
            "getTopConvertingArticles" => Ok(Self::GetTopConvertingArticles),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `now` is the Unix time, for relative
/// dates, and `pause` waits between checks of a running query.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    pause: &mut impl Pause,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut client = Client {
        api: settings.base_url("base_url", DEFAULT_BASE_URL),
        dashapi: settings.base_url("dashapi_base_url", DEFAULT_DASHAPI_BASE_URL),
        transport,
        default_host: settings.value("host"),
    };
    let today = now.div_euclid(DAY);
    match tool {
        Tool::GetLiveOverview => live::overview(&mut client, &request.json()?),
        Tool::GetLiveTopPages => live::top_pages(&mut client, &request.json()?),
        Tool::RunHistoricalQuery => queries::run_query(&mut client, &request.json()?, pause, today),
        Tool::ListRecurringReports => queries::list_recurring(&mut client, &request.json()?),
        Tool::GetRecurringReport => queries::get_recurring(&mut client, &request.json()?),
        Tool::CreateRecurringReport => queries::create_recurring(&mut client, &request.json()?),
        Tool::CancelRecurringReport => queries::cancel_recurring(&mut client, &request.json()?),
        Tool::GetHeadlineTests => insights::headline_tests(&mut client, &request.json()?, today),
        Tool::GetTopConvertingArticles => {
            insights::top_converting(&mut client, &request.json()?, today)
        }
    }
}

/// A request's query parameters, in order.
type Query = Vec<(&'static str, String)>;

/// Which of Chartbeat's two API hosts a request goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Api {
    /// `api.chartbeat.com`: everything but the recurring report list.
    Main,
    /// `dashapi.chartbeat.com`: the recurring report list.
    Dash,
}

/// The APIs, the transport and the default site, for one tool call.
struct Client<'a, T: Transport> {
    api: String,
    dashapi: String,
    transport: &'a mut T,
    default_host: Option<String>,
}

impl<T: Transport> Client<'_, T> {
    /// The answer to a GET of `path` on `api` with `query` and then
    /// `extra` (filters, named by the agent).
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn get(
        &mut self,
        api: Api,
        path: &str,
        query: &Query,
        extra: &[(String, String)],
    ) -> Result<Value, Failure> {
        let base = match api {
            Api::Main => &self.api,
            Api::Dash => &self.dashapi,
        };
        let pairs = query
            .iter()
            .map(|(key, value)| (*key, Some(value.clone())))
            .chain(
                extra
                    .iter()
                    .map(|(key, value)| (key.as_str(), Some(value.clone()))),
            );
        let request = Request::new(Method::Get, with_query(&format!("{base}/{path}"), pairs))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        let response = self.transport.send(request)?;
        answer(&response)
    }

    /// The site `given` names, else the `host` input.
    ///
    /// # Errors
    ///
    /// As [`site`].
    fn host(&self, given: Option<&str>) -> Result<String, Failure> {
        site(given.or(self.default_host.as_deref()))
    }
}

/// What Chartbeat answered: its JSON (null for an empty body), or the
/// refusal in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx, quoting Chartbeat's message,
/// and [`Failure::Connector`] when the body is not JSON.
fn answer(response: &Response) -> Result<Value, Failure> {
    if !(200..300).contains(&response.status) {
        return Err(Failure::Api(ToolResponse::error(refusal(
            PROVIDER, response,
        ))));
    }
    if response.body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&response.body).map_err(|_| {
        let start = String::from_utf8_lossy(&response.body);
        upstream(format!(
            "an answer that is not JSON ({})",
            cut(start.trim(), 80)
        ))
    })
}

/// `given` as a Chartbeat site ID: lowercase, without a scheme or a path
/// (`https://Example.com/news` is `example.com`).
///
/// # Errors
///
/// [`Failure::Connector`] when there is none or it cannot be one.
fn site(given: Option<&str>) -> Result<String, Failure> {
    let Some(given) = given.map(str::trim).filter(|given| !given.is_empty()) else {
        return Err(invalid(
            "name the site with host (its Chartbeat site ID, usually the root domain such as \
             example.com), or set the host input in the connector's settings",
        ));
    };
    let bare = given
        .split_once("://")
        .map_or(given, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if bare.is_empty()
        || !bare
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'@'))
    {
        return Err(invalid(format!(
            "host {given:?} is not a Chartbeat site ID such as example.com"
        )));
    }
    Ok(bare)
}

/// `given` as a query or run ID: letters, digits and hyphens.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else; `field` names it.
fn id(field: &str, given: &str) -> Result<String, Failure> {
    let given = given.trim();
    if given.is_empty()
        || !given
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(invalid(format!(
            "{field} {given:?} is not a Chartbeat query ID such as \
             4ed64430-9049-469b-8eee-e38d265017dc"
        )));
    }
    Ok(given.to_owned())
}

/// The day `given` names (else `default`), in days since the epoch.
///
/// # Errors
///
/// [`Failure::Connector`] when it names none; `field` names the input.
fn day(field: &str, given: Option<&str>, default: &str, today: i64) -> Result<i64, Failure> {
    let given = given.unwrap_or(default).trim();
    relative_day(given, today).ok_or_else(|| {
        invalid(format!(
            "{field} {given:?} is not a day: give YYYY-MM-DD, today, yesterday or NdaysAgo"
        ))
    })
}

/// The first and last day of a period, as `YYYY-MM-DD`.
///
/// # Errors
///
/// As [`day`], and [`Failure::Connector`] when `end` comes before
/// `start`.
fn period(start: Option<&str>, end: Option<&str>, today: i64) -> Result<(i64, i64), Failure> {
    let first = day("start", start, "7daysAgo", today)?;
    let last = day("end", end, "today", today)?;
    if last < first {
        return Err(invalid(format!(
            "end {} comes before start {}",
            format_day(last),
            format_day(first)
        )));
    }
    Ok((first, last))
}

/// The `YYYY-MM-DD` of `days` since the epoch.
fn format_day(days: i64) -> String {
    mesher_connectors_kit::time::format_day(days)
}

/// Unix time `seconds` as an ISO 8601 UTC date-time.
fn iso(seconds: i64) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(DAY));
    let rest = seconds.rem_euclid(DAY);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// `given` as an Olson time zone name, else UTC.
///
/// # Errors
///
/// [`Failure::Connector`] when it cannot be one.
fn timezone(given: Option<&str>) -> Result<String, Failure> {
    let zone = given.map_or("UTC", str::trim);
    if zone.is_empty()
        || zone.len() > 64
        || !zone
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'-' | b'+'))
    {
        return Err(invalid(format!(
            "timezone {zone:?} is not an Olson time zone such as America/New_York"
        )));
    }
    Ok(zone.to_owned())
}

/// `given`, else `default`, when it lies in `min..=max`.
///
/// # Errors
///
/// [`Failure::Connector`] when it does not; `field` names it.
fn bounded(
    field: &str,
    given: Option<u32>,
    default: u32,
    min: u32,
    max: u32,
) -> Result<u32, Failure> {
    let value = given.unwrap_or(default);
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} must be from {min} to {max}, not {value}"
        )))
    }
}

/// `given` trimmed, when it is given and not blank.
///
/// # Errors
///
/// [`Failure::Connector`] when it is blank; `field` names it.
fn optional(field: &str, given: Option<&str>) -> Result<Option<String>, Failure> {
    given.map(|given| required(field, given)).transpose()
}

/// `given` trimmed, when it is not blank.
///
/// # Errors
///
/// [`Failure::Connector`] when it is; `field` names it.
fn required(field: &str, given: &str) -> Result<String, Failure> {
    let given = given.trim();
    if given.is_empty() {
        Err(invalid(format!("{field} is empty")))
    } else {
        Ok(given.to_owned())
    }
}

/// The rows of an answer: the answer itself when it is a list, else its
/// `data` (a lone object as one row).
fn rows(answer: Value) -> Vec<Value> {
    match answer {
        Value::Array(rows) => rows,
        Value::Object(mut map) => match map.remove("data") {
            Some(Value::Array(rows)) => rows,
            Some(Value::Null) | None => Vec::new(),
            Some(other) => vec![other],
        },
        _ => Vec::new(),
    }
}

/// `value` with each histogram (`breaks`, `hist`…) cut to its `median`,
/// `avg`, `sum` and `count`.
fn compact(value: Value) -> Value {
    match value {
        Value::Object(map) if map.contains_key("hist") && map.contains_key("breaks") => {
            let mut out = Map::new();
            for (from, to) in [
                ("median", "median"),
                ("avg", "avg"),
                ("sum", "sum"),
                ("num_values", "count"),
            ] {
                if let Some(value) = map.get(from) {
                    out.insert(to.to_owned(), value.clone());
                }
            }
            Value::Object(out)
        }
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| (key, compact(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(compact).collect()),
        other => other,
    }
}

/// The counts in a `{name: count}` object as a list of `{key: name,
/// concurrents: count}`, most first.
fn counts(value: &Value, key: &str) -> Vec<Value> {
    let mut list: Vec<(String, Value)> = value.as_object().map_or_default(|map| {
        map.iter()
            .map(|(name, count)| (name.clone(), count.clone()))
            .collect()
    });
    list.sort_by(|a, b| {
        let count = |value: &Value| value.as_f64().unwrap_or_default();
        count(&b.1).total_cmp(&count(&a.1))
    });
    list.into_iter()
        .map(|(name, count)| {
            let mut entry = Map::new();
            entry.insert(key.to_owned(), Value::String(name));
            entry.insert("concurrents".to_owned(), count);
            Value::Object(entry)
        })
        .collect()
}

/// `items` joined with commas, each trimmed.
///
/// # Errors
///
/// [`Failure::Connector`] when one is blank; `field` names the list.
fn joined(field: &str, items: &[String]) -> Result<String, Failure> {
    let mut out = String::new();
    for (at, item) in items.iter().enumerate() {
        let item = required(field, item)?;
        if at > 0 {
            out.push(',');
        }
        out.push_str(&item);
    }
    Ok(out)
}

/// A refusal of the agent's input, before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// An answer that could not be read.
fn upstream(what: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!(
        "{PROVIDER} sent {}",
        what.into()
    )))
}

/// A tool error that says why, for the model to act on.
fn api_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

#[cfg(test)]
mod tests;
