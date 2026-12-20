// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Aircall through its Public API at `https://api.aircall.io`: calls found
//! by date, user, number, direction, tag or missed, and read with their
//! comments, tags and conversation intelligence (transcription, summary,
//! topics, sentiments, action items); calls commented and tagged, calls
//! started from a user's Aircall Workspace; contacts found and saved; and
//! the company's users (with their live availability), numbers, teams and
//! tags.
//!
//! The host signs every request with HTTP Basic `<API ID>:<API token>`
//! (the manifest's `basic` scheme) after it leaves the component, so this
//! code never sees the key. Aircall's gateway refuses with `{"message"}`:
//! 401 `Unauthorized` when no credential came, 403 `Forbidden` when it was
//! wrong. Its applications refuse with `{"error", "troubleshoot"}`.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::{DAY, civil_from_days, parse_time, relative_day};
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode, finish,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value, json};

mod account;
mod calls;
mod contacts;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Aircall's API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.aircall.io";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-aircall/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Aircall";

/// Where users learn how to make an API ID and token.
const KEY_PAGE: &str = "https://developer.aircall.io/docs/authentication";

/// The most items a page of a list holds.
pub(crate) const MAX_PAGE: u64 = 50;

/// The most calls or contacts Aircall pages through.
const MAX_RESULTS: u64 = 10_000;

/// The most pages a whole list (users, tags, numbers) is read from.
const MAX_PAGES: u64 = 20;

/// The connector.
#[derive(Debug)]
pub struct Aircall;

impl Connector for Aircall {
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

mesher_sdk::export_connector!(Aircall);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindCalls,
    GetCall,
    AnnotateCall,
    StartCall,
    FindContacts,
    SaveContact,
    GetAccount,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "findCalls" => Ok(Self::FindCalls),
            "getCall" => Ok(Self::GetCall),
            "annotateCall" => Ok(Self::AnnotateCall),
            "startCall" => Ok(Self::StartCall),
            "findContacts" => Ok(Self::FindContacts),
            "saveContact" => Ok(Self::SaveContact),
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
        Tool::FindCalls => calls::find(&mut api, &request.json()?, now),
        Tool::GetCall => calls::get(&mut api, &request.json()?),
        Tool::AnnotateCall => calls::annotate(&mut api, &request.json()?),
        Tool::StartCall => calls::start(&mut api, &request.json()?),
        Tool::FindContacts => contacts::find(&mut api, &request.json()?, now),
        Tool::SaveContact => contacts::save(&mut api, &request.json()?),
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

/// What Aircall answered outside 2xx: its status and what a tool error
/// says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) status: u16,
    pub(crate) text: String,
}

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Self {
        tool_error(refused.text)
    }
}

/// A decoded 2xx answer (null when it has no body), or Aircall's refusal.
pub(crate) type Answer = Result<Value, Refused>;

/// The company's API and the transport that reaches it.
pub(crate) struct Api<'a> {
    base: String,
    transport: &'a mut dyn Transport,
}

impl Api<'_> {
    /// GETs `path` (from `/v1` or `/v2`, with its query) and decodes the
    /// answer.
    ///
    /// # Errors
    ///
    /// - [`Failure::Api`] when Aircall answers outside 2xx, quoting it.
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
            return Ok(Err(Refused {
                status: response.status,
                text: refusal(&response),
            }));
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

    /// Every item under `key` of the list at `path` (a path without a
    /// query), read 50 a page, and whether more were left after
    /// [`MAX_PAGES`] pages; or the first refusal.
    ///
    /// # Errors
    ///
    /// As [`Api::try_get`].
    pub(crate) fn all(
        &mut self,
        path: &str,
        key: &str,
    ) -> Result<Result<(Vec<Value>, bool), Refused>, Failure> {
        let mut items = Vec::new();
        for page in 1..=MAX_PAGES {
            let answer = match self.try_get(&format!("{path}?page={page}&per_page={MAX_PAGE}"))? {
                Ok(answer) => answer,
                Err(refused) => return Ok(Err(refused)),
            };
            items.extend(list(answer.get(key)).iter().cloned());
            if !has_next(&answer) {
                return Ok(Ok((items, false)));
            }
        }
        Ok(Ok((items, true)))
    }
}

/// Whether a list answer's `meta` links a next page.
pub(crate) fn has_next(answer: &Value) -> bool {
    answer["meta"]["next_page_link"].is_string()
}

/// What a refusal says: `Aircall answered <status>: <message>`, with a
/// hint for a missing or refused credential, a missing record and the
/// rate limit.
fn refusal(response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let message = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|value| message_of(&value))
        .unwrap_or_else(|| body.trim().to_owned());
    let mut text = format!("{PROVIDER} answered {}", response.status);
    if !message.is_empty() {
        let _ = write!(text, ": {}", cut(&message, MAX_ERROR_CHARS));
    }
    text.truncate(text.trim_end_matches('.').len());
    match (response.status, message.as_str()) {
        (401, _) => {
            let _ = write!(
                text,
                ". No API key reached Aircall: run mesher aircall tools auth login and give the \
                 API ID and API token from Dashboard > Integrations > API keys ({KEY_PAGE})"
            );
        }
        (403, "Forbidden") => {
            let _ = write!(
                text,
                ". The API ID or API token was refused: copy both from Dashboard > Integrations \
                 > API keys ({KEY_PAGE}), then run mesher aircall tools auth logout and auth \
                 login again"
            );
        }
        (404, _) => text.push_str(". Check the id"),
        (429, _) => {
            text.push_str(". Aircall takes 120 requests a minute per company");
            if let Some((_, reset)) = response
                .headers
                .iter()
                .find(|(name, _)| name == "x-aircallapi-reset")
            {
                let at = reset.parse().map_or_else(|_| reset.clone(), iso);
                let _ = write!(text, ": wait until {at} and retry");
            } else {
                text.push_str(": wait a minute and retry");
            }
        }
        _ => {}
    }
    text
}

/// The message in an Aircall error body: `error: troubleshoot`, else the
/// gateway's `message`, else the `error` alone.
fn message_of(value: &Value) -> Option<String> {
    let error = value.get("error").and_then(Value::as_str);
    let troubleshoot = value.get("troubleshoot").and_then(Value::as_str);
    let message = value.get("message").and_then(Value::as_str);
    let text = match (error, troubleshoot, message) {
        (Some(error), Some(troubleshoot), _) => format!("{error}: {troubleshoot}"),
        (None, Some(troubleshoot), _) => troubleshoot.to_owned(),
        (_, None, Some(message)) => message.to_owned(),
        (Some(error), None, None) => error.to_owned(),
        (None, None, None) => return None,
    };
    Some(text)
}

/// The items of a JSON list, none for anything else.
pub(crate) fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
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

/// A time Aircall sent as Unix seconds, as ISO 8601; anything else (an
/// ISO string already, null) as it came.
pub(crate) fn time_of(value: &Value) -> Value {
    value
        .as_i64()
        .map_or_else(|| value.clone(), |seconds| Value::from(iso(seconds)))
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
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Moment {
    Seconds(i64),
    Text(String),
}

/// The page size and page number, checked: `limit` from 1 to 50 (20 when
/// left out), `page` from 1, and, for calls and contacts, no further than
/// Aircall's 10,000th result.
///
/// # Errors
///
/// [`Failure::Connector`] when either is out of range.
pub(crate) fn paging(
    kind: &str,
    limit: Option<u64>,
    page: Option<u64>,
) -> Result<(u64, u64), Failure> {
    let limit = limit.unwrap_or(20);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_PAGE}")));
    }
    let page = page.unwrap_or(1);
    if page == 0 {
        return Err(invalid("page counts from 1"));
    }
    if page.saturating_mul(limit) > MAX_RESULTS {
        return Err(invalid(format!(
            "page {page} of {limit} goes past the first {MAX_RESULTS} {kind}, which is all \
             Aircall pages through: narrow the time range instead"
        )));
    }
    Ok((limit, page))
}

/// The page after `page` when the answer links one, else null.
pub(crate) fn next_page(answer: &Value, page: u64) -> Value {
    if has_next(answer) {
        Value::from(page.saturating_add(1))
    } else {
        Value::Null
    }
}

/// An id or a name, as agents give a user, a tag or a call.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Ref {
    Id(u64),
    Text(String),
}

impl Ref {
    /// The id, when given as a number or as digits, else the text as
    /// given, trimmed.
    pub(crate) fn resolve(&self) -> Result<u64, String> {
        match self {
            Self::Id(id) => Ok(*id),
            Self::Text(text) => text.trim().parse().map_err(|_| text.trim().to_owned()),
        }
    }
}

/// The id of a record (a call, a contact): a number or digits.
///
/// # Errors
///
/// [`Failure::Connector`] when `value` is text that is not digits.
pub(crate) fn id_of(field: &str, value: &Ref) -> Result<u64, Failure> {
    value
        .resolve()
        .map_err(|text| invalid(format!("{field} {text:?} is not an id: give its number")))
}

/// The id of the user `user` names: the id given, else the user with that
/// email (`GET /v2/users/<email>`).
///
/// # Errors
///
/// [`Failure::Connector`] when it is neither an id nor an email; else as
/// [`Api::get`].
pub(crate) fn user_id(api: &mut Api<'_>, user: &Ref) -> Result<u64, Failure> {
    let email = match user.resolve() {
        Ok(id) => return Ok(id),
        Err(text) => text,
    };
    if !email.contains('@') {
        return Err(invalid(format!(
            "user {email:?} is neither an id nor an email: getAccount lists the users"
        )));
    }
    let path = format!("/v2/users/{}", encode(&email).replace("%40", "@"));
    let answer = api.get(&path)?;
    answer["user"]["id"]
        .as_u64()
        .ok_or_else(|| tool_error(format!("{PROVIDER} found no user {email:?}")))
}

/// The ids of the tags `tags` name: ids as given, names looked up in the
/// company's tags (case ignored).
///
/// # Errors
///
/// A tool error listing the tags when a name matches none; else as
/// [`Api::get`].
pub(crate) fn tag_ids(api: &mut Api<'_>, tags: &[Ref]) -> Result<Vec<u64>, Failure> {
    let mut known: Option<Vec<Value>> = None;
    let mut ids = Vec::with_capacity(tags.len());
    for tag in tags {
        let name = match tag.resolve() {
            Ok(id) => {
                ids.push(id);
                continue;
            }
            Err(name) => name,
        };
        if known.is_none() {
            known = Some(api.all("/v1/tags", "tags")??.0);
        }
        let all = known.as_deref().unwrap_or_default();
        let found = all.iter().find(|item| {
            item["name"]
                .as_str()
                .is_some_and(|known| known.trim().eq_ignore_ascii_case(&name))
        });
        let Some(id) = found.and_then(|item| item["id"].as_u64()) else {
            let names: Vec<&str> = all
                .iter()
                .filter_map(|item| item["name"].as_str())
                .collect();
            return Err(tool_error(format!(
                "no tag is named {name:?}; the tags are: {}",
                if names.is_empty() {
                    "none".to_owned()
                } else {
                    names.join(", ")
                }
            )));
        };
        ids.push(id);
    }
    Ok(ids)
}

/// A user as calls, comments and tags name them: `{id, name, email}`, or
/// null.
pub(crate) fn person(user: &Value) -> Value {
    if user.is_object() {
        json!({ "id": user["id"], "name": user["name"], "email": user["email"] })
    } else {
        Value::Null
    }
}

/// `fields` of `object` copied under their camelCase names
/// (`time_zone` as `timeZone`).
pub(crate) fn pick(object: &Value, fields: &[&str]) -> Map<String, Value> {
    fields
        .iter()
        .map(|field| (camel(field), object[*field].clone()))
        .collect()
}

/// `name` in camelCase (`wrap_up_time` as `wrapUpTime`).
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

/// A phone number as Aircall dials it: E.164 (`+18001231234`), with the
/// spaces, dashes, dots and brackets people write taken out.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is not `+` and 7 to 15
/// digits.
pub(crate) fn e164(field: &str, value: &str) -> Result<String, Failure> {
    let number: String = value
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '.' | '(' | ')'))
        .collect();
    let digits = number.strip_prefix('+').unwrap_or_default();
    if (7..=15).contains(&digits.len())
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit())
    {
        Ok(number)
    } else {
        Err(invalid(format!(
            "{field} {value:?} is not a phone number in E.164 form: give + and the country \
             code, such as +18001231234"
        )))
    }
}

/// A phone number as Aircall looks it up: `+` and its digits when it
/// starts with `+` (`+1 900-111-2222` as `+19001112222`), else as given.
pub(crate) fn lookup(value: &str) -> String {
    let value = value.trim();
    if value.starts_with('+') {
        format!("+{}", digits(value))
    } else {
        value.to_owned()
    }
}

/// The digits of a phone number, to compare numbers however they are
/// written.
pub(crate) fn digits(value: &str) -> String {
    value.chars().filter(char::is_ascii_digit).collect()
}

#[cfg(test)]
mod tests;
