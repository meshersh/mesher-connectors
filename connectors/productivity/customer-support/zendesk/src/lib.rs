// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Zendesk Support, Talk and the Help Center through the API at
//! `https://<subdomain>.zendesk.com/api/v2`: tickets found by search or by
//! view, read with their conversation, created and updated (replies,
//! internal notes, macros, tags and fields in one update), users and
//! organizations, help center articles, and Talk's stats and calls.
//!
//! The host signs every request with HTTP Basic `<email>/token:<api
//! token>` (the manifest's `basic` scheme with the `/token` suffix) after
//! it leaves the component, so this code never sees the credential.
//! Zendesk refuses with `{"error": "Code", "description"}`, `{"error":
//! {"title", "message"}}` or `{"errors": [{"code", "title"}]}`, and a
//! subdomain with no help desk answers 404 `No help desk at …`.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::str::FromStr;

use mesher_connectors_kit::time::civil_from_days;
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode, finish,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value};

mod articles;
mod people;
mod talk;
mod tickets;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Zendesk is unless the `base_url` input says otherwise:
/// `{subdomain}` stands for the `subdomain` input.
pub const DEFAULT_BASE_URL: &str = "https://{subdomain}.zendesk.com";

/// What `{subdomain}` in the base URL stands for.
const SUBDOMAIN_SLOT: &str = "{subdomain}";

/// The path every request goes under.
const API_PATH: &str = "/api/v2";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-zendesk/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Zendesk";

/// Where users learn to make an API token.
const KEY_PAGE: &str = "https://support.zendesk.com/hc/en-us/articles/4408889192858";

/// The connector.
#[derive(Debug)]
pub struct Zendesk;

impl Connector for Zendesk {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Zendesk);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindTickets,
    GetTicket,
    CreateTicket,
    UpdateTicket,
    FindUsers,
    SaveUser,
    FindOrganizations,
    SearchArticles,
    GetTalkStats,
    FindCalls,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "findTickets" => Ok(Self::FindTickets),
            "getTicket" => Ok(Self::GetTicket),
            "createTicket" => Ok(Self::CreateTicket),
            "updateTicket" => Ok(Self::UpdateTicket),
            "findUsers" => Ok(Self::FindUsers),
            "saveUser" => Ok(Self::SaveUser),
            "findOrganizations" => Ok(Self::FindOrganizations),
            "searchArticles" => Ok(Self::SearchArticles),
            "getTalkStats" => Ok(Self::GetTalkStats),
            "findCalls" => Ok(Self::FindCalls),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut api = Api {
        base: base(settings)?,
        transport,
    };
    match tool {
        Tool::FindTickets => tickets::find(&mut api, &request.json()?),
        Tool::GetTicket => tickets::get(&mut api, &request.json()?),
        Tool::CreateTicket => tickets::create(&mut api, &request.json()?),
        Tool::UpdateTicket => tickets::update(&mut api, &request.json()?),
        Tool::FindUsers => people::find_users(&mut api, &request.json()?),
        Tool::SaveUser => people::save_user(&mut api, &request.json()?),
        Tool::FindOrganizations => people::find_organizations(&mut api, &request.json()?),
        Tool::SearchArticles => articles::search(&mut api, &request.json()?),
        Tool::GetTalkStats => talk::stats(&mut api, &request.json()?),
        Tool::FindCalls => talk::calls(&mut api, &request.json()?),
    }
}

/// The account's address: the `base_url` input with `{subdomain}` filled
/// in from the `subdomain` input.
///
/// # Errors
///
/// [`Failure::Connector`] when the base URL needs a subdomain and none
/// that Zendesk could have is set.
fn base(settings: &impl Settings) -> Result<String, Failure> {
    let base = settings.base_url("base_url", DEFAULT_BASE_URL);
    if !base.contains(SUBDOMAIN_SLOT) {
        return Ok(base);
    }
    let subdomain = subdomain(settings.value("subdomain").as_deref())?;
    Ok(base.replace(SUBDOMAIN_SLOT, &subdomain))
}

/// The account's subdomain, from `acme`, `acme.zendesk.com` or
/// `https://acme.zendesk.com/…`, lowercased.
///
/// # Errors
///
/// [`Failure::Connector`] when it is missing or not a host label.
fn subdomain(value: Option<&str>) -> Result<String, Failure> {
    let Some(value) = value else {
        return Err(invalid(
            "the subdomain input is not set: run mesher zendesk auth login and give your \
             Zendesk subdomain, the acme of acme.zendesk.com",
        ));
    };
    let lower = value.to_ascii_lowercase();
    let host = lower
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let host = host.split('/').next().unwrap_or_default();
    let label = host.strip_suffix(".zendesk.com").unwrap_or(host);
    let valid = !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if valid {
        Ok(label.to_owned())
    } else {
        Err(invalid(format!(
            "the subdomain input {value:?} is not a Zendesk subdomain: give the acme of \
             acme.zendesk.com"
        )))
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

/// The account's API and the transport that reaches it.
pub(crate) struct Api<'a> {
    /// The account's address, such as `https://acme.zendesk.com`.
    pub(crate) base: String,
    transport: &'a mut dyn Transport,
}

impl Api<'_> {
    /// A request of `path` (with its query) under the API path.
    fn request(&self, method: Method, path: &str) -> Request {
        Request::new(method, format!("{}{API_PATH}{path}", self.base))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT)
    }

    /// GETs `path` and decodes the answer.
    ///
    /// # Errors
    ///
    /// As [`Api::send`].
    pub(crate) fn get(&mut self, path: &str) -> Result<Value, Failure> {
        let request = self.request(Method::Get, path);
        Ok(self.send(request)?.1)
    }

    /// Sends `body` as JSON to `path` and answers the status and the
    /// decoded answer.
    ///
    /// # Errors
    ///
    /// As [`Api::send`].
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    pub(crate) fn write(
        &mut self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<(u16, Value), Failure> {
        let request = self
            .request(method, path)
            .json(body)
            .expect("a JSON value always encodes");
        self.send(request)
    }

    /// Sends `request` and decodes a 2xx JSON answer.
    ///
    /// # Errors
    ///
    /// - [`Failure::Api`] when Zendesk answers outside 2xx, quoting it.
    /// - [`Failure::Connector`] when the request fails or the answer is not
    ///   JSON.
    fn send(&mut self, request: Request) -> Result<(u16, Value), Failure> {
        let response = self.transport.send(request)?;
        if !(200..300).contains(&response.status) {
            return Err(tool_error(refusal(&response)));
        }
        let value = serde_json::from_slice(&response.body).map_err(|err| {
            Failure::Connector(ConnectorError::Upstream(format!(
                "{PROVIDER} sent an answer that could not be read: {err}"
            )))
        })?;
        Ok((response.status, value))
    }

    /// Where an agent opens `kind` (`tickets`, `users`, `organizations`)
    /// number `id`.
    pub(crate) fn agent_url(&self, kind: &str, id: &Value) -> String {
        format!("{}/agent/{kind}/{id}", self.base)
    }
}

/// What a refusal says: `Zendesk answered <status>: <message>`, with a
/// hint for a refused credential, a refused role and a rate limit.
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
    if text.ends_with('.') {
        text.pop();
    }
    match response.status {
        401 => {
            let _ = write!(
                text,
                ". The email or API token was refused: check that token access is on and the \
                 token exists in Admin Center > Apps and integrations > APIs > Zendesk API \
                 ({KEY_PAGE}), then mesher zendesk auth logout and auth login again"
            );
        }
        403 => text.push_str(". The agent's role does not allow this"),
        429 => {
            let wait = response
                .headers
                .iter()
                .find(|(name, _)| name == "retry-after")
                .map_or("a minute", |(_, value)| value.as_str());
            let _ = write!(text, ". Too many requests: wait {wait} (seconds) and retry");
        }
        _ => {}
    }
    text
}

/// The message in a Zendesk error body: the `error` code or its `title`
/// and `message`, the `description` or `message`, each `errors[]` entry,
/// and the field `details` of a refused record.
fn message_of(value: &Value) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    match value.get("error") {
        Some(Value::String(code)) => parts.push(code.clone()),
        Some(Value::Object(error)) => parts.extend(
            ["title", "message"]
                .into_iter()
                .filter_map(|key| error.get(key).and_then(Value::as_str))
                .map(str::to_owned),
        ),
        _ => {}
    }
    for key in ["description", "message"] {
        parts.extend(value.get(key).and_then(Value::as_str).map(str::to_owned));
    }
    parts.extend(list(value.get("errors")).iter().map(|error| {
        ["code", "title", "detail"]
            .into_iter()
            .filter_map(|key| error.get(key).and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(": ")
    }));
    let mut text = parts.join(": ");
    let details: Vec<String> = value
        .get("details")
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(Map::values)
        .flat_map(|field| list(Some(field)))
        .filter_map(|detail| detail.get("description").and_then(Value::as_str))
        .map(str::to_owned)
        .collect();
    if !details.is_empty() {
        let _ = write!(text, " ({})", details.join("; "));
    }
    (!text.is_empty()).then_some(text)
}

/// The items of a JSON list, none for anything else.
pub(crate) fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// A number or a name, as agents give a view or a macro.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum IdOrName {
    Id(u64),
    Name(String),
}

impl IdOrName {
    /// The id, when given as a number or as digits, else the name as
    /// given, trimmed.
    pub(crate) fn resolve(&self) -> Result<u64, String> {
        match self {
            Self::Id(id) => Ok(*id),
            Self::Name(name) => name.trim().parse().map_err(|_| name.trim().to_owned()),
        }
    }
}

/// The one of `found` (views or macros, with `id` and `title`) that
/// `name` means: the one titled `name` (case ignored), else the only one.
///
/// # Errors
///
/// A tool error listing the choices when none or several match.
pub(crate) fn choose(kind: &str, name: &str, found: &[Value]) -> Result<(u64, String), Failure> {
    let title = |item: &Value| item["title"].as_str().unwrap_or_default().to_owned();
    let exact = found
        .iter()
        .find(|item| title(item).eq_ignore_ascii_case(name));
    let only = if found.len() == 1 {
        found.first()
    } else {
        None
    };
    if let Some(item) = exact.or(only) {
        return Ok((item["id"].as_u64().unwrap_or_default(), title(item)));
    }
    if found.is_empty() {
        return Err(tool_error(format!(
            "no {kind} is titled like {name:?}: check the name, or give its id"
        )));
    }
    let choices: Vec<String> = found
        .iter()
        .take(10)
        .map(|item| format!("{} ({})", item["id"], title(item)))
        .collect();
    Err(tool_error(format!(
        "several {kind}s match {name:?}: {}; give one's id",
        choices.join(", ")
    )))
}

/// `value` when it is one of `allowed`.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` and the values it takes.
pub(crate) fn one_of<'a>(
    field: &str,
    value: Option<&'a String>,
    allowed: &[&str],
) -> Result<Option<&'a str>, Failure> {
    match value {
        Some(given) if !allowed.contains(&given.as_str()) => Err(invalid(format!(
            "{field} {given:?} is not one of {}",
            allowed.join(", ")
        ))),
        other => Ok(other.map(String::as_str)),
    }
}

/// The page size and page number, checked: `limit` from 1 to `max`
/// (`default` when left out), `page` from 1.
///
/// # Errors
///
/// [`Failure::Connector`] when either is out of range.
pub(crate) fn paging(
    limit: Option<u64>,
    page: Option<u64>,
    default: u64,
    max: u64,
) -> Result<(u64, u64), Failure> {
    let limit = limit.unwrap_or(default);
    if !(1..=max).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {max}")));
    }
    let page = page.unwrap_or(1);
    if page == 0 {
        return Err(invalid("page counts from 1"));
    }
    Ok((limit, page))
}

/// The page after `page` when Zendesk says one follows, else null.
pub(crate) fn next_page(answer: &Value, page: u64) -> Value {
    if answer["next_page"].is_string() {
        Value::from(page.saturating_add(1))
    } else {
        Value::Null
    }
}

/// A query string built from parts, each left out when `None`.
#[derive(Debug, Default)]
pub(crate) struct Query(String);

impl Query {
    /// A part whose value is encoded.
    pub(crate) fn text(self, key: &str, value: Option<&str>) -> Self {
        self.raw(key, value.map(encode))
    }

    /// A part whose value goes as it is (digits, commas, fixed words).
    pub(crate) fn raw(mut self, key: &str, value: Option<String>) -> Self {
        if let Some(value) = value {
            let separator = if self.0.is_empty() { '?' } else { '&' };
            let _ = write!(self.0, "{separator}{key}={value}");
        }
        self
    }

    /// `path` followed by the query.
    pub(crate) fn on(self, path: &str) -> String {
        format!("{path}{}", self.0)
    }
}

/// Ids joined by commas, as Zendesk takes lists.
pub(crate) fn joined(ids: &[u64]) -> String {
    ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",")
}

/// Users by id, from sideloaded or fetched user lists.
pub(crate) type People = HashMap<u64, Value>;

/// Adds the users in `users` to `people`.
pub(crate) fn add_people(people: &mut People, users: Option<&Value>) {
    for user in list(users) {
        if let Some(id) = user["id"].as_u64() {
            people.insert(id, user.clone());
        }
    }
}

/// The user `id` names: id, name and email when known, null for no id.
pub(crate) fn person(id: &Value, people: &People) -> Value {
    let Some(number) = id.as_u64() else {
        return Value::Null;
    };
    let mut out = Map::new();
    out.insert("id".into(), Value::from(number));
    if let Some(user) = people.get(&number) {
        out.insert("name".into(), user["name"].clone());
        out.insert("email".into(), user["email"].clone());
    }
    Value::Object(out)
}

/// `object` with its keys in camelCase (`total_calls` as `totalCalls`).
pub(crate) fn camel(object: &Value) -> Value {
    let pairs = object
        .as_object()
        .into_iter()
        .flatten()
        .map(|(key, value)| {
            let mut name = String::with_capacity(key.len());
            let mut upper = false;
            for ch in key.chars() {
                if ch == '_' {
                    upper = true;
                } else if upper {
                    name.push(ch.to_ascii_uppercase());
                    upper = false;
                } else {
                    name.push(ch);
                }
            }
            (name, value.clone())
        });
    Value::Object(pairs.collect())
}

/// Unix seconds as an ISO 8601 UTC date-time, `2026-12-18T00:00:00Z`.
pub(crate) fn iso(seconds: i64) -> String {
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let time = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}

#[cfg(test)]
mod tests;
