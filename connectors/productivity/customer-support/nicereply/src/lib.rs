// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Nicereply (CSAT, NPS and CES surveys) through its API at
//! `https://api.nicereply.com`: responses found by survey, agent, group,
//! time, score, sentiment, comment, tag, customer or ticket, read one by one
//! with their customer, issue status and ticket link, and summarized into
//! scores; responses recorded, their answers, tags, agent and issue status
//! changed; agents added; customers found; and the account's surveys,
//! questions, rating thresholds, agents, groups, users, tags and
//! integrations read.
//!
//! The host signs every request with HTTP Basic `<email>:<API token>` (the
//! manifest's `basic` scheme) after it leaves the component, so this code
//! never sees the key. Nicereply refuses with `{"errors": ["…"]}`: 401
//! `Authentication failed. Reason: No HTTP Basic authentication provided.`
//! when no credential came, `… Reason: Wrong credentials.` when it was
//! wrong. A route it does not know (an id that is not a UUID) answers an
//! HTML 404 page.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::{DAY, civil_from_days, parse_time, relative_day};
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, finish,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value};

mod account;
mod customers;
mod lookup;
mod responses;
mod summary;
mod writes;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Nicereply's API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.nicereply.com";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-nicereply/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Nicereply";

/// Where users learn how to sign in with an email and API token.
const KEY_PAGE: &str =
    "https://cdn.nicereply.com/s/api/latest/reference/getting-started/authentication";

/// The most items a page of a list holds.
pub(crate) const MAX_PAGE: u64 = 100;

/// The most pages a whole list (surveys, agents, tags) is read from.
const MAX_PAGES: u64 = 10;

/// The connector.
#[derive(Debug)]
pub struct Nicereply;

impl Connector for Nicereply {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let now = i64::try_from(seconds).unwrap_or_default();
        finish(run(&request, &mut HostTransport, &HostSettings, now))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Nicereply);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindResponses,
    GetResponse,
    GetScoreSummary,
    CreateResponse,
    UpdateResponse,
    CreateAgent,
    FindCustomers,
    GetAccount,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "findResponses" => Ok(Self::FindResponses),
            "getResponse" => Ok(Self::GetResponse),
            "getScoreSummary" => Ok(Self::GetScoreSummary),
            "createResponse" => Ok(Self::CreateResponse),
            "updateResponse" => Ok(Self::UpdateResponse),
            "createAgent" => Ok(Self::CreateAgent),
            "findCustomers" => Ok(Self::FindCustomers),
            "getAccount" => Ok(Self::GetAccount),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `now` is the time it is, in Unix
/// seconds.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut api = Api {
        base: settings.base_url("base_url", DEFAULT_BASE_URL),
        transport,
    };
    match tool {
        Tool::FindResponses => responses::find(&mut api, &request.json()?, now),
        Tool::GetResponse => responses::get(&mut api, &request.json()?),
        Tool::GetScoreSummary => summary::get(&mut api, &request.json()?, now),
        Tool::CreateResponse => writes::create(&mut api, &request.json()?),
        Tool::UpdateResponse => writes::update(&mut api, &request.json()?),
        Tool::CreateAgent => writes::create_agent(&mut api, &request.json()?),
        Tool::FindCustomers => customers::find(&mut api, &request.json()?),
        Tool::GetAccount => account::get(&mut api, &request.json()?),
    }
}

/// A refusal of the tool's input, before anything is sent.
pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A tool error the model can act on, such as a name that matches nothing.
pub(crate) fn tool_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// A tool error for a write refused after the writes `done` happened,
/// naming them so they are not sent again.
pub(crate) fn after(done: &[String], text: &str) -> Failure {
    if done.is_empty() {
        return tool_error(text);
    }
    tool_error(format!(
        "{text}. Already done, do not repeat it: {}",
        done.join(", ")
    ))
}

/// What Nicereply answered outside 2xx: what a tool error says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refused(pub(crate) String);

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Self {
        tool_error(refused.0)
    }
}

/// A decoded 2xx answer (null when it has no body), or Nicereply's refusal.
pub(crate) type Answer = Result<Value, Refused>;

/// The account's API and the transport that reaches it.
pub(crate) struct Api<'a> {
    base: String,
    transport: &'a mut dyn Transport,
}

impl Api<'_> {
    /// GETs `path` (with its query) and decodes the answer.
    ///
    /// # Errors
    ///
    /// - [`Failure::Api`] when Nicereply answers outside 2xx, quoting it.
    /// - [`Failure::Connector`] when the request fails or the answer is not
    ///   JSON.
    pub(crate) fn get(&mut self, path: &str) -> Result<Value, Failure> {
        Ok(self.try_get(path)??)
    }

    /// GETs `path`, answering a refusal instead of failing.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    pub(crate) fn try_get(&mut self, path: &str) -> Result<Answer, Failure> {
        self.send(Method::Get, path, None)
    }

    /// Sends `body` (as JSON, when there is one) to `path` with `method`,
    /// answering a refusal instead of failing.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or a 2xx answer with
    /// a body is not JSON.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    pub(crate) fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Answer, Failure> {
        let mut request = Request::new(method, format!("{}{path}", self.base))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request.json(body).expect("a JSON value always encodes");
        }
        let response = self.transport.send(request)?;
        if !(200..300).contains(&response.status) {
            return Ok(Err(Refused(refusal(&response))));
        }
        if response.body.iter().all(u8::is_ascii_whitespace) {
            return Ok(Ok(Value::Null));
        }
        serde_json::from_slice(&response.body)
            .map(Ok)
            .map_err(|err| {
                Failure::Connector(ConnectorError::Upstream(format!(
                    "{PROVIDER} sent an answer that could not be read: {err}"
                )))
            })
    }

    /// Sends a write and fails on a refusal, naming the writes `done`
    /// before it.
    ///
    /// # Errors
    ///
    /// A tool error quoting Nicereply (and naming `done`); else as
    /// [`Api::send`].
    pub(crate) fn write(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        done: &[String],
    ) -> Result<Value, Failure> {
        self.send(method, path, body)?
            .map_err(|refused| after(done, &refused.0))
    }

    /// Every item of the list at `path` (a path without a query), read 100
    /// a page, and whether more were left after [`MAX_PAGES`] pages; or the
    /// first refusal.
    ///
    /// # Errors
    ///
    /// As [`Api::try_get`].
    pub(crate) fn all(
        &mut self,
        path: &str,
    ) -> Result<Result<(Vec<Value>, bool), Refused>, Failure> {
        let mut items = Vec::new();
        for page in 1..=MAX_PAGES {
            let answer = match self.try_get(&format!("{path}?page={page}&per_page={MAX_PAGE}"))? {
                Ok(answer) => answer,
                Err(refused) => return Ok(Err(refused)),
            };
            items.extend(list(answer.get("data")).iter().cloned());
            if !has_next(&answer) {
                return Ok(Ok((items, false)));
            }
        }
        Ok(Ok((items, true)))
    }
}

/// Whether a list answer's `pagination` links a next page.
pub(crate) fn has_next(answer: &Value) -> bool {
    answer["pagination"]["links"]["next"].is_string()
}

/// What a refusal says: `Nicereply answered <status>: <errors>`, with a
/// hint for a missing or refused credential, an unpaid account, a missing
/// record and the rate limit.
fn refusal(response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let body = body.trim();
    let message = match serde_json::from_str::<Value>(body) {
        Ok(value) => message_of(&value),
        Err(_) if body.starts_with('<') => String::new(),
        Err(_) => body.to_owned(),
    };
    let mut text = format!("{PROVIDER} answered {}", response.status);
    if !message.is_empty() {
        let _ = write!(text, ": {}", cut(&message, MAX_ERROR_CHARS));
    }
    text.truncate(text.trim_end_matches('.').len());
    match response.status {
        401 if message.contains("No HTTP Basic") => {
            let _ = write!(
                text,
                ". No credential reached Nicereply: run mesher nicereply tools auth login and \
                 give your Nicereply email and an API token ({KEY_PAGE})"
            );
        }
        401 => {
            let _ = write!(
                text,
                ". The email or API token was refused: check both ({KEY_PAGE}), then run mesher \
                 nicereply tools auth logout and auth login again"
            );
        }
        402 => text.push_str(". The Nicereply account's trial has ended or it is not paid for"),
        404 => text.push_str(". Check the id: getAccount and findResponses list them"),
        429 => text.push_str(". Too many requests: wait a minute and retry"),
        _ => {}
    }
    text
}

/// The messages in a Nicereply error body (`errors`, joined by `; `), else
/// the body as sent.
fn message_of(value: &Value) -> String {
    let errors: Vec<String> = list(value.get("errors"))
        .iter()
        .map(|error| {
            error
                .as_str()
                .map_or_else(|| error.to_string(), str::to_owned)
        })
        .collect();
    if errors.is_empty() {
        value.to_string()
    } else {
        errors.join("; ")
    }
}

/// The items of a JSON list, none for anything else.
pub(crate) fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Whether `text` is a UUID, the form of every Nicereply id.
pub(crate) fn is_uuid(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(at, byte)| {
            if matches!(at, 8 | 13 | 18 | 23) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

/// The id `value` gives, trimmed and lowercased.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is not a UUID.
pub(crate) fn uuid(field: &str, value: &str) -> Result<String, Failure> {
    let id = value.trim().to_ascii_lowercase();
    if is_uuid(&id) {
        Ok(id)
    } else {
        Err(invalid(format!(
            "{field} {value:?} is not a Nicereply id (a UUID such as \
             018a88f2-c3bf-777b-ac48-f53263563fe0)"
        )))
    }
}

/// Unix seconds as an ISO 8601 UTC date-time (`2026-12-18T09:30:00Z`).
pub(crate) fn iso(seconds: i64) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(DAY));
    let clock = seconds.rem_euclid(DAY);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        clock / 3600,
        clock % 3600 / 60,
        clock % 60
    )
}

/// A moment as agents write it: Unix seconds, an ISO 8601 date or
/// date-time, `today`, `yesterday` or `NdaysAgo`. A day alone means its
/// start, or its end when `end` is set (so `to: "today"` covers today).
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when `value` is none of them.
pub(crate) fn moment(field: &str, value: &Moment, end: bool, now: i64) -> Result<i64, Failure> {
    let text = match value {
        Moment::Seconds(seconds) => return Ok(*seconds),
        Moment::Text(text) => text.trim(),
    };
    if (text.len() != 10 || !text.contains('-'))
        && let Some(seconds) = parse_time(text)
    {
        return Ok(seconds);
    }
    relative_day(text, now.div_euclid(DAY))
        .map(|day| if end { (day + 1) * DAY - 1 } else { day * DAY })
        .ok_or_else(|| {
            invalid(format!(
                "{field} {text:?} is not a time: give Unix seconds, 2026-12-01, \
                 2026-12-01T09:30:00Z, today, yesterday or 7daysAgo"
            ))
        })
}

/// A time given as Unix seconds or as text.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Moment {
    Seconds(i64),
    Text(String),
}

/// `fields` of `object` copied under their camelCase names
/// (`full_name` as `fullName`).
pub(crate) fn pick(object: &Value, fields: &[&str]) -> Map<String, Value> {
    fields
        .iter()
        .map(|field| (camel(field), object[*field].clone()))
        .collect()
}

/// `name` in camelCase (`created_at` as `createdAt`).
pub(crate) fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for ch in name.chars() {
        if ch == '_' {
            upper = true;
        } else if upper {
            out.push(ch.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// `name` folded for comparing names however they are written.
pub(crate) fn fold(name: &str) -> String {
    name.trim().to_lowercase()
}

#[cfg(test)]
mod tests;
