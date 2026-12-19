// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Redash (self-hosted) through its REST API at `<instance>/api`: queries
//! (find, open, write, schedule, archive), runs of a saved or ad-hoc query
//! that start the job, wait for it and answer its rows, dashboards (find,
//! open with each widget's rows, build), data sources with their tables and
//! columns, and alerts.
//!
//! The host adds the user's API key as `Authorization: Key <key>` after a
//! request leaves the component, so this code never sees it. Redash refuses
//! with `{"message": "…"}` or, for a run, `{"job": {"status": 4, "error":
//! "…"}}` (tool errors quote either), and answers a key it does not take
//! with a 404 asking to log in.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::Duration;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode,
    finish, refusal, structured,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value, json};

mod alerts;
mod dashboards;
mod jobs;
mod queries;
mod sources;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Redash is unless the `base_url` input says otherwise: `{instance}`
/// stands for the address in the `instance` input.
pub const DEFAULT_BASE_URL: &str = "https://{instance}";

/// What `{instance}` in the base URL stands for.
const INSTANCE_SLOT: &str = "{instance}";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-redash/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Redash";

/// Where users learn to find their API key.
const KEY_PAGE: &str = "https://redash.io/help/user-guide/integrations-and-api/api";

/// The message Redash answers (with a 404) to a request it cannot tie to a
/// user: no key, or one it does not know.
const LOGIN_MESSAGE: &str = "Please login and try again";

/// The first path segments of Redash's web pages, where an address pasted
/// from a browser stops being the instance's own.
const PAGES: [&str; 25] = [
    "admin",
    "alert",
    "alerts",
    "api",
    "dashboard",
    "dashboards",
    "data_sources",
    "destinations",
    "embed",
    "forgot",
    "groups",
    "invite",
    "login",
    "logout",
    "ping",
    "public",
    "queries",
    "query_snippets",
    "reset",
    "settings",
    "setup",
    "status",
    "users",
    "verification_email",
    "verify",
];

/// The connector.
#[derive(Debug)]
pub struct Redash;

impl Connector for Redash {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, &mut Sleep))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Redash);

/// Waits between checks of a running job.
pub trait Pause {
    /// Waits `seconds`.
    fn pause(&mut self, seconds: u64);
}

/// The real wait, on the component's clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sleep;

impl Pause for Sleep {
    fn pause(&mut self, seconds: u64) {
        std::thread::sleep(Duration::from_secs(seconds));
    }
}

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListQueries,
    GetQuery,
    RunQuery,
    SaveQuery,
    ListDashboards,
    GetDashboard,
    SaveDashboard,
    ListDataSources,
    ListAlerts,
    SaveAlert,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listQueries" => Ok(Self::ListQueries),
            "getQuery" => Ok(Self::GetQuery),
            "runQuery" => Ok(Self::RunQuery),
            "saveQuery" => Ok(Self::SaveQuery),
            "listDashboards" => Ok(Self::ListDashboards),
            "getDashboard" => Ok(Self::GetDashboard),
            "saveDashboard" => Ok(Self::SaveDashboard),
            "listDataSources" => Ok(Self::ListDataSources),
            "listAlerts" => Ok(Self::ListAlerts),
            "saveAlert" => Ok(Self::SaveAlert),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `pause` waits between checks of a job.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    pause: &mut dyn Pause,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut client = Client {
        base: instance(settings)?,
        transport,
        pause,
        waited: 0,
    };
    let answer = match tool {
        Tool::ListQueries => queries::list_queries(&mut client, &request.json()?),
        Tool::GetQuery => queries::get_query(&mut client, &request.json()?),
        Tool::RunQuery => jobs::run_query(&mut client, &request.json()?),
        Tool::SaveQuery => queries::save_query(&mut client, &request.json()?),
        Tool::ListDashboards => dashboards::list_dashboards(&mut client, &request.json()?),
        Tool::GetDashboard => dashboards::get_dashboard(&mut client, &request.json()?),
        Tool::SaveDashboard => dashboards::save_dashboard(&mut client, &request.json()?),
        Tool::ListDataSources => sources::list_data_sources(&mut client, &request.json()?),
        Tool::ListAlerts => alerts::list_alerts(&mut client, &request.json()?),
        Tool::SaveAlert => alerts::save_alert(&mut client, &request.json()?),
    }?;
    structured(&Value::Object(answer))
}

/// The instance's address: the `base_url` input, else the `instance` input
/// filled into it.
///
/// # Errors
///
/// [`Failure::Connector`] when no instance is set or it is not an https
/// address.
fn instance(settings: &impl Settings) -> Result<String, Failure> {
    let base = settings.base_url("base_url", DEFAULT_BASE_URL);
    if !base.contains(INSTANCE_SLOT) {
        return Ok(base);
    }
    let Some(instance) = settings.value("instance") else {
        return Err(invalid(
            "the instance input is not set: run mesher redash auth login and give the address of \
             your Redash, such as https://redash.example.com",
        ));
    };
    Ok(base.replace(INSTANCE_SLOT, &address(&instance)?))
}

/// The host and path of the Redash at `given`: a host
/// (`redash.example.com`) or an https URL, with a page's path
/// (`/queries/12`), query and trailing slash left out, so a multi-org
/// instance's `/<org>` stays.
///
/// # Errors
///
/// [`Failure::Connector`] for a plain http address, a bare name, or one with
/// characters a host cannot have.
fn address(given: &str) -> Result<String, Failure> {
    let lower = given.to_ascii_lowercase();
    if lower.starts_with("http://") {
        return Err(invalid(format!(
            "the instance input {given:?} uses plain http: mesher reaches Redash over https only"
        )));
    }
    let rest = if lower.starts_with("https://") {
        &given["https://".len()..]
    } else {
        given
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let path: Vec<&str> = path
        .split('/')
        .take_while(|segment| !PAGES.contains(segment))
        .filter(|segment| !segment.is_empty())
        .collect();
    let valid = host.contains(['.', ':'])
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b':'));
    if !valid
        || path
            .iter()
            .any(|segment| segment.contains(char::is_whitespace))
    {
        return Err(invalid(format!(
            "the instance input {given:?} is not the address of a Redash: give one such as \
             https://redash.example.com (Redash is self-hosted; app.redash.io closed in 2021)"
        )));
    }
    let mut out = host;
    for segment in path {
        let _ = write!(out, "/{segment}");
    }
    Ok(out)
}

/// A request's query parameters, in order (a key may repeat).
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

/// The instance, the transport and the clock, for one tool call.
pub(crate) struct Client<'a, T: Transport> {
    base: String,
    transport: &'a mut T,
    pause: &'a mut dyn Pause,
    /// Seconds this call has waited for jobs so far.
    waited: u64,
}

impl<T: Transport> Client<'_, T> {
    /// The answer to a GET of `path` (under `<instance>/api`) with `query`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn get(&mut self, path: &str, query: &Query) -> Result<Value, Failure> {
        let response = self.send(Method::Get, path, query, None)?;
        answer(&response)
    }

    /// The answer to a POST of `path` with a JSON `body`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn post(&mut self, path: &str, body: &Value) -> Result<Value, Failure> {
        let response = self.send(Method::Post, path, &Query::new(), Some(body))?;
        answer(&response)
    }

    /// The answer to a DELETE of `path`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn delete(&mut self, path: &str) -> Result<Value, Failure> {
        let response = self.send(Method::Delete, path, &Query::new(), None)?;
        answer(&response)
    }

    /// Sends one request.
    fn send(
        &mut self,
        method: Method,
        path: &str,
        query: &Query,
        body: Option<&Value>,
    ) -> Result<Response, Failure> {
        let mut request = Request::new(method, url(&self.base, &format!("api/{path}"), query))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        Ok(self.transport.send(request)?)
    }

    /// The web page at `path` in the instance.
    fn page(&self, path: &str) -> String {
        format!("{}/{path}", self.base)
    }

    /// Waits `seconds`, counting them.
    fn wait(&mut self, seconds: u64) {
        self.pause.pause(seconds);
        self.waited += seconds;
    }
}

/// What Redash answered: its JSON (null for an empty body), or the refusal
/// in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx, quoting Redash, and
/// [`Failure::Connector`] when the body is not JSON.
fn answer(response: &Response) -> Result<Value, Failure> {
    if !(200..300).contains(&response.status) {
        return Err(api_error(refused(response)));
    }
    if response.body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&response.body).map_err(|_| {
        let start = String::from_utf8_lossy(&response.body);
        upstream(format!(
            "an answer that is not JSON ({}): is the instance input the address of your Redash?",
            cut(start.trim(), 80)
        ))
    })
}

/// What a refusal says: `Redash answered <status>: <message>`, from its
/// `message` or a run's `job.error`; a web page instead of the API says to
/// check the instance's address, and the 404 Redash answers a key it does
/// not take says how to get one.
fn refused(response: &Response) -> String {
    let status = response.status;
    let body = String::from_utf8_lossy(&response.body);
    let body = body.trim();
    let mut text = if let Ok(json) = serde_json::from_str::<Value>(body) {
        match json["job"]["error"].as_str().map(str::trim) {
            Some(message) if !message.is_empty() => format!(
                "{PROVIDER} answered {status}: {}",
                cut(message, MAX_ERROR_CHARS)
            ),
            _ => refusal(PROVIDER, response),
        }
    } else if body.starts_with('<') {
        format!(
            "{PROVIDER} answered {status} with a web page, not its API: is the instance input the \
             address of your Redash?"
        )
    } else {
        refusal(PROVIDER, response)
    };
    if status == 404 && body.contains(LOGIN_MESSAGE) {
        text.truncate(text.trim_end_matches('.').len());
        let _ = write!(
            text,
            ". The API key was refused (wrong, or regenerated since): copy your user API key from \
             your Redash profile (Settings > Account, or <instance>/users/me) and sign in again \
             with it ({KEY_PAGE})"
        );
    }
    text
}

/// A refusal's text, from the tool error `failure` carries; any other
/// failure stays one.
///
/// # Errors
///
/// The [`Failure::Connector`] it is.
fn soft<V>(result: Result<V, Failure>) -> Result<Result<V, String>, Failure> {
    match result {
        Ok(value) => Ok(Ok(value)),
        Err(Failure::Api(response)) => Ok(Err(text_of(&response))),
        Err(failure) => Err(failure),
    }
}

/// The text of a tool answer.
fn text_of(response: &ToolResponse) -> String {
    serde_json::from_str::<Value>(&response.content)
        .ok()
        .and_then(|blocks| blocks[0]["text"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// An id as agents give it: a number or its digits.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Id {
    /// `123`.
    Number(i64),
    /// `"123"`.
    Text(String),
}

impl Id {
    /// The id.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when it is not a positive whole number;
    /// `field` names it.
    fn number(&self, field: &str) -> Result<u64, Failure> {
        let text = match self {
            Self::Number(number) => number.to_string(),
            Self::Text(text) => text.trim().to_owned(),
        };
        number_of(&text)
            .ok_or_else(|| invalid(format!("{field} must be a number such as 12, not {text:?}")))
    }
}

/// The positive whole number `text` writes.
fn number_of(text: &str) -> Option<u64> {
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        text.parse().ok().filter(|number| *number > 0)
    } else {
        None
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

/// `given` trimmed, when it is set and not blank.
fn optional(given: Option<&String>) -> Option<String> {
    given
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// `given`, else `default`, when it lies in `min..=max`.
///
/// # Errors
///
/// [`Failure::Connector`] when it does not; `field` names it.
fn bounded(
    field: &str,
    given: Option<u64>,
    default: u64,
    min: u64,
    max: u64,
) -> Result<u64, Failure> {
    let value = given.unwrap_or(default);
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} must be from {min} to {max}, not {value}"
        )))
    }
}

/// The tags in `given`, trimmed, blanks left out.
fn tags(given: Option<&Vec<String>>) -> Vec<String> {
    given
        .into_iter()
        .flatten()
        .map(|tag| tag.trim().to_owned())
        .filter(|tag| !tag.is_empty())
        .collect()
}

/// The list in `value`, or none.
fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Sets `key` to `value` unless it is null or an empty string.
fn put(map: &mut Map<String, Value>, key: &str, value: &Value) {
    if !value.is_null() && value.as_str() != Some("") {
        map.insert(key.into(), value.clone());
    }
}

/// Whether Redash's flag `value` (a boolean, or 0 and 1) is set.
fn flag(value: &Value) -> bool {
    value
        .as_bool()
        .unwrap_or_else(|| value.as_i64().is_some_and(|n| n != 0))
}

/// A page of a Redash list (`count`, `page`, `page_size`, `results`): the
/// count, the page and whether more pages follow.
fn paging(answer: &Value) -> Map<String, Value> {
    let count = answer["count"].as_u64().unwrap_or_default();
    let page = answer["page"].as_u64().unwrap_or(1);
    let size = answer["page_size"].as_u64().unwrap_or_default();
    let mut out = Map::new();
    out.insert("count".into(), json!(count));
    out.insert("page".into(), json!(page));
    out.insert("more".into(), json!(page * size < count));
    out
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
