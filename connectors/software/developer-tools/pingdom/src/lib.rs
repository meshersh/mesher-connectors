// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Pingdom (`SolarWinds`) through its REST API 3.1 at
//! `https://api.pingdom.com/api/3.1`: uptime checks and transaction (TMS)
//! checks, their uptime, outages, response times and raw results, the
//! alerts sent, maintenance windows, alert contacts and teams, live tests
//! and the account's check slots and probes.
//!
//! The host adds the user's API token as `Authorization: Bearer` after a
//! request leaves the component, so this code never sees it. Pingdom
//! refuses with `{"error": {"statuscode", "statusdesc", "errormessage"}}`,
//! which tool errors quote.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::{DAY, civil_from_days, parse_time, relative_day};
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, cut, encode, finish, refusal,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::{Map, Value};

mod account;
mod alerting;
mod checks;
mod maintenance;
mod reports;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.pingdom.com/api/3.1";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-pingdom/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Pingdom";

/// The connector.
#[derive(Debug)]
pub struct Pingdom;

impl Connector for Pingdom {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Pingdom);

/// Seconds since the Unix epoch, for default periods and relative times.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or_default()
        })
}

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListChecks,
    GetCheck,
    CreateCheck,
    UpdateCheck,
    PauseChecks,
    DeleteChecks,
    GetCheckReport,
    GetCheckResults,
    ListAlerts,
    ListMaintenance,
    ScheduleMaintenance,
    UpdateMaintenance,
    DeleteMaintenance,
    ListContacts,
    SaveContact,
    SaveTeam,
    DeleteContacts,
    RunTest,
    GetAccount,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listChecks" => Ok(Self::ListChecks),
            "getCheck" => Ok(Self::GetCheck),
            "createCheck" => Ok(Self::CreateCheck),
            "updateCheck" => Ok(Self::UpdateCheck),
            "pauseChecks" => Ok(Self::PauseChecks),
            "deleteChecks" => Ok(Self::DeleteChecks),
            "getCheckReport" => Ok(Self::GetCheckReport),
            "getCheckResults" => Ok(Self::GetCheckResults),
            "listAlerts" => Ok(Self::ListAlerts),
            "listMaintenance" => Ok(Self::ListMaintenance),
            "scheduleMaintenance" => Ok(Self::ScheduleMaintenance),
            "updateMaintenance" => Ok(Self::UpdateMaintenance),
            "deleteMaintenance" => Ok(Self::DeleteMaintenance),
            "listContacts" => Ok(Self::ListContacts),
            "saveContact" => Ok(Self::SaveContact),
            "saveTeam" => Ok(Self::SaveTeam),
            "deleteContacts" => Ok(Self::DeleteContacts),
            "runTest" => Ok(Self::RunTest),
            "getAccount" => Ok(Self::GetAccount),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `now` is the Unix time, for default
/// periods and relative times.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut client = Client {
        base: settings.base_url("base_url", DEFAULT_BASE_URL),
        transport,
    };
    match tool {
        Tool::ListChecks => checks::list_checks(&mut client, &request.json()?),
        Tool::GetCheck => checks::get_check(&mut client, &request.json()?),
        Tool::CreateCheck => checks::create_check(&mut client, &request.json()?),
        Tool::UpdateCheck => checks::update_check(&mut client, &request.json()?),
        Tool::PauseChecks => checks::pause_checks(&mut client, &request.json()?),
        Tool::DeleteChecks => checks::delete_checks(&mut client, &request.json()?),
        Tool::GetCheckReport => reports::get_check_report(&mut client, &request.json()?, now),
        Tool::GetCheckResults => reports::get_check_results(&mut client, &request.json()?, now),
        Tool::ListAlerts => reports::list_alerts(&mut client, &request.json()?, now),
        Tool::ListMaintenance => maintenance::list_maintenance(&mut client, &request.json()?, now),
        Tool::ScheduleMaintenance => {
            maintenance::schedule_maintenance(&mut client, &request.json()?, now)
        }
        Tool::UpdateMaintenance => {
            maintenance::update_maintenance(&mut client, &request.json()?, now)
        }
        Tool::DeleteMaintenance => maintenance::delete_maintenance(&mut client, &request.json()?),
        Tool::ListContacts => alerting::list_contacts(&mut client, &request.json()?),
        Tool::SaveContact => alerting::save_contact(&mut client, &request.json()?),
        Tool::SaveTeam => alerting::save_team(&mut client, &request.json()?),
        Tool::DeleteContacts => alerting::delete_contacts(&mut client, &request.json()?),
        Tool::RunTest => account::run_test(&mut client, &request.json()?),
        Tool::GetAccount => account::get_account(&mut client, &request.json()?),
    }
}

/// A request's query parameters, in order.
type Query = Vec<(&'static str, String)>;

/// The address of `path` under `base`, with `query` percent-encoded.
fn url(base: &str, path: &str, query: &Query) -> String {
    let mut out = format!("{base}/{path}");
    for (at, (key, value)) in query.iter().enumerate() {
        let separator = if at == 0 { '?' } else { '&' };
        let _ = write!(out, "{separator}{key}={}", encode(value));
    }
    out
}

/// The API and the transport, for one tool call.
struct Client<'a, T: Transport> {
    base: String,
    transport: &'a mut T,
}

impl<T: Transport> Client<'_, T> {
    /// The answer to a GET of `path` with `query`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn get(&mut self, path: &str, query: &Query) -> Result<Value, Failure> {
        self.call(Method::Get, path, query, None)
    }

    /// The answer to a `method` request of `path`, with `query` and a JSON
    /// `body`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn call(
        &mut self,
        method: Method,
        path: &str,
        query: &Query,
        body: Option<&Value>,
    ) -> Result<Value, Failure> {
        let response = self.send(method, path, query, body)?;
        answer(&response)
    }

    /// The answer to a `method` request, or Pingdom's refusal as text, so
    /// a tool that makes several changes can report each one.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    fn attempt(
        &mut self,
        method: Method,
        path: &str,
        query: &Query,
        body: Option<&Value>,
    ) -> Result<Result<Value, String>, Failure> {
        let response = self.send(method, path, query, body)?;
        if success(&response) {
            decode(&response).map(Ok)
        } else {
            Ok(Err(refused(&response)))
        }
    }

    /// Sends one request.
    fn send(
        &mut self,
        method: Method,
        path: &str,
        query: &Query,
        body: Option<&Value>,
    ) -> Result<Response, Failure> {
        let mut request = Request::new(method, url(&self.base, path, query))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        Ok(self.transport.send(request)?)
    }
}

/// Whether `response` is a 2xx.
fn success(response: &Response) -> bool {
    (200..300).contains(&response.status)
}

/// What Pingdom answered: its JSON (null for an empty body), or the refusal
/// in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx, quoting Pingdom's message,
/// and [`Failure::Connector`] when the body is not JSON.
fn answer(response: &Response) -> Result<Value, Failure> {
    if success(response) {
        decode(response)
    } else {
        Err(api_error(refused(response)))
    }
}

/// The JSON of a 2xx answer, null when it is empty.
///
/// # Errors
///
/// [`Failure::Connector`] when the body is not JSON.
fn decode(response: &Response) -> Result<Value, Failure> {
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

/// What a refusal says: `Pingdom answered <status>: <errormessage>`, else
/// as the kit reads other error bodies.
fn refused(response: &Response) -> String {
    let message = serde_json::from_slice::<Value>(&response.body)
        .ok()
        .and_then(|body| {
            body["error"]["errormessage"]
                .as_str()
                .map(|text| text.trim().to_owned())
        })
        .filter(|text| !text.is_empty());
    match message {
        Some(message) => format!(
            "{PROVIDER} answered {}: {}",
            response.status,
            cut(&message, mesher_connectors_kit::MAX_ERROR_CHARS)
        ),
        None => refusal(PROVIDER, response),
    }
}

/// A moment as agents write it: `now`, Unix seconds, an ISO 8601 date or
/// date-time, `today`, `yesterday`, `NdaysAgo` (midnight UTC) or
/// `NhoursAgo`, in Unix seconds.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else; `field` names the input.
fn moment(field: &str, given: &str, now: i64) -> Result<i64, Failure> {
    let given = given.trim();
    if given == "now" {
        return Ok(now);
    }
    if let Some(hours) = given.strip_suffix("hoursAgo")
        && !hours.is_empty()
        && hours.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(hours) = hours.parse::<i64>()
    {
        return Ok(now - hours * 3600);
    }
    if let Some(seconds) = parse_time(given) {
        return Ok(seconds);
    }
    if let Some(day) = relative_day(given, now.div_euclid(DAY)) {
        return Ok(day * DAY);
    }
    Err(invalid(format!(
        "{field} {given:?} is not a time: give now, Unix seconds, an ISO 8601 date or \
         date-time (2026-12-01T09:00:00Z), today, yesterday, NdaysAgo or NhoursAgo"
    )))
}

/// The period `from`..`to`, where `to` defaults to `now` and `from` to
/// `span` seconds before `to`.
///
/// # Errors
///
/// As [`moment`], and [`Failure::Connector`] when `from` is not before
/// `to`.
fn period(
    from: Option<&str>,
    to: Option<&str>,
    now: i64,
    span: i64,
) -> Result<(i64, i64), Failure> {
    let to = to.map_or(Ok(now), |to| moment("to", to, now))?;
    let from = from.map_or(Ok(to - span), |from| moment("from", from, now))?;
    if from >= to {
        return Err(invalid(format!(
            "from ({}) must be before to ({})",
            iso(from),
            iso(to)
        )));
    }
    Ok((from, to))
}

/// Unix seconds as an ISO 8601 UTC date-time (`2026-12-19T08:00:00Z`).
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

/// A Unix time in an answer (a number or digits; 0 means none) as an ISO
/// date-time.
fn iso_of(value: &Value) -> Option<Value> {
    int(value)
        .filter(|seconds| *seconds > 0)
        .map(|seconds| Value::String(iso(seconds)))
}

/// A number in an answer, which Pingdom sometimes sends as digits.
#[expect(
    clippy::cast_possible_truncation,
    reason = "a rounded figure far inside i64"
)]
fn int(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_f64().map(|float| float.round() as i64))
        .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
}

/// A boolean in an answer, which Pingdom sometimes sends as text.
fn boolean(value: &Value) -> Option<bool> {
    value.as_bool().or_else(|| match value.as_str() {
        Some(text) if text.eq_ignore_ascii_case("true") => Some(true),
        Some(text) if text.eq_ignore_ascii_case("false") => Some(false),
        _ => None,
    })
}

/// The list in `value`, or none.
fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// `ids` as Pingdom's comma-separated list.
fn joined(ids: &[u64]) -> String {
    ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",")
}

/// `map` with `key` set to `value`, unless it is null.
fn put(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value.filter(|value| !value.is_null()) {
        map.insert(key.to_owned(), value);
    }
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

/// The offset of the next page when a full page came back.
fn next_offset(offset: u32, limit: u32, got: usize) -> Option<u32> {
    (got >= usize::try_from(limit).unwrap_or(usize::MAX)).then(|| offset.saturating_add(limit))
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
