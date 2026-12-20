// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Freshservice through its API at `https://<subdomain>.freshservice.com/api/v2`:
//! tickets (incidents and service requests) found by filter or by list,
//! read with their conversation and requested items, created and updated
//! (fields, tags, a reply and a note in one call); service catalog items
//! found and requested; assets, requesters and agents, changes and
//! problems, solution articles, and the ticket fields behind the ids.
//!
//! The host signs every request with HTTP Basic `<API key>:X` (the
//! manifest's `basic` scheme with a fixed password) after it leaves the
//! component, so this code never sees the key. Freshservice refuses with
//! `{"code", "message"}` or `{"description", "errors": [{"field",
//! "message", "code"}]}`; a wrong or missing key gets 403 `access_denied`
//! like a role that may not, and a subdomain with no account answers 404
//! with no body.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::DAY;
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode, finish,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value};

mod account;
mod assets;
mod catalog;
mod changes;
mod people;
mod tickets;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Freshservice is unless the `base_url` input says otherwise:
/// `{subdomain}` stands for the `subdomain` input.
pub const DEFAULT_BASE_URL: &str = "https://{subdomain}.freshservice.com";

/// What `{subdomain}` in the base URL stands for.
const SUBDOMAIN_SLOT: &str = "{subdomain}";

/// The path every request goes under.
const API_PATH: &str = "/api/v2";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-freshservice/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Freshservice";

/// Where users learn where their API key is.
const KEY_PAGE: &str = "https://support.freshservice.com/support/solutions/articles/50000000306-where-do-i-find-my-api-key-";

/// The connector.
#[derive(Debug)]
pub struct Freshservice;

impl Connector for Freshservice {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let today = i64::try_from(seconds).unwrap_or_default() / DAY;
        finish(run(&request, &mut HostTransport, &HostSettings, today))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Freshservice);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindTickets,
    GetTicket,
    CreateTicket,
    UpdateTicket,
    FindCatalogItems,
    RequestCatalogItem,
    FindAssets,
    FindPeople,
    FindChanges,
    SearchSolutions,
    GetAccount,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "findTickets" => Ok(Self::FindTickets),
            "getTicket" => Ok(Self::GetTicket),
            "createTicket" => Ok(Self::CreateTicket),
            "updateTicket" => Ok(Self::UpdateTicket),
            "findCatalogItems" => Ok(Self::FindCatalogItems),
            "requestCatalogItem" => Ok(Self::RequestCatalogItem),
            "findAssets" => Ok(Self::FindAssets),
            "findPeople" => Ok(Self::FindPeople),
            "findChanges" => Ok(Self::FindChanges),
            "searchSolutions" => Ok(Self::SearchSolutions),
            "getAccount" => Ok(Self::GetAccount),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `today` is the day it is now, in days
/// since 1970-01-01 (UTC).
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut api = Api {
        base: base(settings)?,
        transport,
    };
    match tool {
        Tool::FindTickets => tickets::find(&mut api, &request.json()?, today),
        Tool::GetTicket => tickets::get(&mut api, &request.json()?),
        Tool::CreateTicket => tickets::create(&mut api, &request.json()?),
        Tool::UpdateTicket => tickets::update(&mut api, &request.json()?),
        Tool::FindCatalogItems => catalog::find(&mut api, &request.json()?),
        Tool::RequestCatalogItem => catalog::request(&mut api, &request.json()?),
        Tool::FindAssets => assets::find(&mut api, &request.json()?),
        Tool::FindPeople => people::find(&mut api, &request.json()?),
        Tool::FindChanges => changes::find(&mut api, &request.json()?, today),
        Tool::SearchSolutions => account::search_solutions(&mut api, &request.json()?),
        Tool::GetAccount => account::get(&mut api, &request.json()?),
    }
}

/// The account's address: the `base_url` input with `{subdomain}` filled
/// in from the `subdomain` input.
///
/// # Errors
///
/// [`Failure::Connector`] when the base URL needs a subdomain and none
/// that Freshservice could have is set.
fn base(settings: &impl Settings) -> Result<String, Failure> {
    let base = settings.base_url("base_url", DEFAULT_BASE_URL);
    if !base.contains(SUBDOMAIN_SLOT) {
        return Ok(base);
    }
    let subdomain = subdomain(settings.value("subdomain").as_deref())?;
    Ok(base.replace(SUBDOMAIN_SLOT, &subdomain))
}

/// The account's subdomain, from `acme`, `acme.freshservice.com` or
/// `https://acme.freshservice.com/…`, lowercased.
///
/// # Errors
///
/// [`Failure::Connector`] when it is missing or not a host label.
fn subdomain(value: Option<&str>) -> Result<String, Failure> {
    let Some(value) = value else {
        return Err(invalid(
            "the subdomain input is not set: run mesher freshservice tools auth login and give \
             your Freshservice subdomain, the acme of acme.freshservice.com",
        ));
    };
    let lower = value.to_ascii_lowercase();
    let host = lower
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let host = host.split('/').next().unwrap_or_default();
    let label = host.strip_suffix(".freshservice.com").unwrap_or(host);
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
            "the subdomain input {value:?} is not a Freshservice subdomain: give the acme of \
             acme.freshservice.com (custom domains are not supported)"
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
    /// The account's address, such as `https://acme.freshservice.com`.
    pub(crate) base: String,
    transport: &'a mut dyn Transport,
}

/// A decoded 2xx answer and whether a `Link` header names a next page,
/// or the refusal Freshservice sent instead.
type Exchange = Result<(Value, bool), String>;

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
    /// As [`Api::get_page`].
    pub(crate) fn get(&mut self, path: &str) -> Result<Value, Failure> {
        Ok(self.get_page(path)?.0)
    }

    /// GETs `path` and answers the decoded answer and whether another page
    /// follows (a `Link` header with `rel="next"`).
    ///
    /// # Errors
    ///
    /// - [`Failure::Api`] when Freshservice answers outside 2xx, quoting it.
    /// - [`Failure::Connector`] when the request fails or the answer is not
    ///   JSON.
    pub(crate) fn get_page(&mut self, path: &str) -> Result<(Value, bool), Failure> {
        let request = self.request(Method::Get, path);
        self.exchange(request)?.map_err(tool_error)
    }

    /// GETs `path`, answering a refusal as its text instead of failing.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    pub(crate) fn try_get(&mut self, path: &str) -> Result<Result<Value, String>, Failure> {
        Ok(self.try_get_page(path)?.map(|(value, _)| value))
    }

    /// GETs `path`: the decoded answer and whether another page follows,
    /// or the refusal's text.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    pub(crate) fn try_get_page(&mut self, path: &str) -> Result<Exchange, Failure> {
        let request = self.request(Method::Get, path);
        self.exchange(request)
    }

    /// Sends `body` as JSON to `path`, answering a refusal as its text
    /// instead of failing.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    pub(crate) fn try_write(
        &mut self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<Result<Value, String>, Failure> {
        let request = self
            .request(method, path)
            .json(body)
            .expect("a JSON value always encodes");
        Ok(self.exchange(request)?.map(|(value, _)| value))
    }

    /// Sends `body` as JSON to `path` and decodes the answer.
    ///
    /// # Errors
    ///
    /// As [`Api::get_page`].
    pub(crate) fn write(
        &mut self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<Value, Failure> {
        self.try_write(method, path, body)?.map_err(tool_error)
    }

    /// Sends `request`: the decoded 2xx answer, or the refusal's text.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or a 2xx answer is not
    /// JSON.
    fn exchange(&mut self, request: Request) -> Result<Exchange, Failure> {
        let response = self.transport.send(request)?;
        if !(200..300).contains(&response.status) {
            return Ok(Err(refusal(&self.base, &response)));
        }
        let value = serde_json::from_slice(&response.body).map_err(|err| {
            Failure::Connector(ConnectorError::Upstream(format!(
                "{PROVIDER} sent an answer that could not be read: {err}"
            )))
        })?;
        let next = response
            .headers
            .iter()
            .any(|(name, value)| name == "link" && value.contains("rel=\"next\""));
        Ok(Ok((value, next)))
    }

    /// Where an agent opens `path` (`helpdesk/tickets/12`) in the account.
    pub(crate) fn web_url(&self, path: &str, id: &Value) -> Value {
        if id.is_null() {
            Value::Null
        } else {
            Value::from(format!("{}/{path}/{id}", self.base))
        }
    }
}

/// What a refusal says: `Freshservice answered <status>: <message>`, with
/// a hint for a refused key or role, a missing record and a rate limit.
fn refusal(base: &str, response: &Response) -> String {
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
        401 | 403 => {
            let _ = write!(
                text,
                ". Either the API key was refused (Freshservice answers a wrong key like this \
                 too: copy yours from your profile settings, {KEY_PAGE}, then run mesher \
                 freshservice tools auth logout and auth login again), or the agent's role or \
                 the account's plan does not allow this"
            );
        }
        404 if message.is_empty() => {
            let _ = write!(
                text,
                ": not found. Check the id, and that {base} is your Freshservice account"
            );
        }
        429 => {
            let wait = response
                .headers
                .iter()
                .find(|(name, _)| name == "retry-after")
                .map_or("a minute", |(_, value)| value.as_str());
            let _ = write!(
                text,
                ". Too many requests for the plan's per-minute limit: wait {wait} (seconds) \
                 and retry"
            );
        }
        _ => {}
    }
    text
}

/// The message in a Freshservice error body: the `description` or
/// `message` with its `code`, then each `errors[]` entry as
/// `field: message (code)`.
fn message_of(value: &Value) -> Option<String> {
    let mut text = ["description", "message"]
        .into_iter()
        .filter_map(|key| value.get(key).and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(": ");
    text.truncate(text.trim_end_matches('.').len());
    if let Some(code) = value.get("code").and_then(Value::as_str) {
        let _ = write!(text, " ({code})");
    }
    let errors: Vec<String> = list(value.get("errors"))
        .iter()
        .map(|error| {
            let mut entry = [error.get("field"), error.get("message")]
                .into_iter()
                .filter_map(|part| part.and_then(Value::as_str))
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(": ");
            entry.truncate(entry.trim_end_matches('.').len());
            if let Some(code) = error.get("code").and_then(Value::as_str) {
                let _ = write!(entry, " ({code})");
            }
            entry
        })
        .collect();
    let mut text = text.trim().to_owned();
    if !errors.is_empty() {
        if !text.is_empty() {
            text.push_str(": ");
        }
        text.push_str(&errors.join("; "));
    }
    (!text.is_empty()).then_some(text)
}

/// The items of a JSON list, none for anything else.
pub(crate) fn list(value: Option<&Value>) -> &[Value] {
    value.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// A number, or text (a name, an email, `none`, or digits), as agents
/// name an agent, a group, a person or an item.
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

/// The one of `found` that `name` means: the one whose `key` is `name`
/// (case ignored), else the only one.
///
/// # Errors
///
/// A tool error listing the choices (by `id_key`) when none or several
/// match.
pub(crate) fn choose<'a>(
    kind: &str,
    name: &str,
    found: &'a [Value],
    key: &str,
    id_key: &str,
) -> Result<&'a Value, Failure> {
    let named = |item: &Value| item[key].as_str().unwrap_or_default().to_owned();
    let exact = found
        .iter()
        .find(|item| named(item).eq_ignore_ascii_case(name));
    let only = if found.len() == 1 {
        found.first()
    } else {
        None
    };
    if let Some(item) = exact.or(only) {
        return Ok(item);
    }
    if found.is_empty() {
        return Err(tool_error(format!(
            "no {kind} is named like {name:?}: check the name, or give its id"
        )));
    }
    let choices: Vec<String> = found
        .iter()
        .take(10)
        .map(|item| format!("{} ({})", item[id_key], named(item)))
        .collect();
    Err(tool_error(format!(
        "several {kind}s match {name:?}: {}; give one's id",
        choices.join(", ")
    )))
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

/// The page after `page` when `more` says one follows, else null.
pub(crate) fn next_page(more: bool, page: u64) -> Value {
    if more {
        Value::from(page.saturating_add(1))
    } else {
        Value::Null
    }
}

/// Filter queries answer 30 records a page.
pub(crate) const FILTER_PAGE: u64 = 30;

/// The page of a filter query, checked: filters take no `limit`, and
/// answer pages from 1, up to `pages` when Freshservice caps them.
///
/// # Errors
///
/// [`Failure::Connector`] when `limit` is given or the page is out of
/// range.
pub(crate) fn filter_page(
    kind: &str,
    limit: Option<u64>,
    page: Option<u64>,
    pages: Option<u64>,
) -> Result<u64, Failure> {
    if limit.is_some() {
        return Err(invalid(format!(
            "limit applies to lists only: filtered {kind} come {FILTER_PAGE} a page"
        )));
    }
    let page = page.unwrap_or(1);
    if page == 0 {
        return Err(invalid("page counts from 1"));
    }
    if let Some(pages) = pages
        && page > pages
    {
        return Err(invalid(format!(
            "page must be 1 to {pages}: Freshservice answers the first {} filtered {kind} only, \
             so narrow the filter instead",
            FILTER_PAGE * pages
        )));
    }
    Ok(page)
}

/// The `terms` joined with `AND` as a filter query value, quoted and
/// encoded: `"a AND b"`.
///
/// # Errors
///
/// [`Failure::Connector`] when the query is longer than Freshservice
/// takes.
pub(crate) fn filter_query(kind: &str, terms: &[String]) -> Result<String, Failure> {
    let query = terms.join(" AND ");
    if query.chars().count() > 510 {
        return Err(invalid(format!(
            "the {kind} filter is {} characters long, and Freshservice takes 510 at most: \
             narrow it",
            query.chars().count()
        )));
    }
    Ok(encode(&format!("\"{query}\"")))
}

/// `value` as a quoted filter value: `'value'`, without quotes inside.
pub(crate) fn quoted(value: &str) -> String {
    format!("'{}'", value.trim().replace(['\'', '"'], ""))
}

/// `values` as one filter condition: `field:v`, or `(field:a OR field:b)`.
pub(crate) fn any_of(field: &str, values: &[String]) -> String {
    let terms: Vec<String> = values
        .iter()
        .map(|value| format!("{field}:{value}"))
        .collect();
    if terms.len() == 1 {
        terms.concat()
    } else {
        format!("({})", terms.join(" OR "))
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

    /// A part whose value goes as it is (digits, fixed words).
    pub(crate) fn raw(mut self, key: &str, value: Option<String>) -> Self {
        if let Some(value) = value {
            let separator = if self.0.is_empty() { '?' } else { '&' };
            let _ = write!(self.0, "{separator}{key}={value}");
        }
        self
    }

    /// A part with a number.
    pub(crate) fn number(self, key: &str, value: Option<u64>) -> Self {
        self.raw(key, value.map(|value| value.to_string()))
    }

    /// `path` followed by the query.
    pub(crate) fn on(self, path: &str) -> String {
        format!("{path}{}", self.0)
    }
}

/// A Freshservice number code and the name it is shown as.
pub(crate) type Codes = [(u64, &'static str)];

/// The name of the code `value` holds, its digits as text for a code
/// the table lacks (a custom status), null for none.
pub(crate) fn named(table: &Codes, value: &Value) -> Value {
    match value.as_u64() {
        Some(number) => table.iter().find(|(code, _)| *code == number).map_or_else(
            || Value::from(number.to_string()),
            |(_, name)| Value::from(*name),
        ),
        None => Value::Null,
    }
}

/// A code given as a number or as text: a name of a table, or digits.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Code {
    Number(u64),
    Text(String),
}

/// One code or a list of them, as filters take them.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum CodeList {
    One(Code),
    Many(Vec<Code>),
}

impl CodeList {
    /// The codes, each checked against `table` as [`code`] does.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the list is empty or a code is unknown.
    pub(crate) fn numbers(
        &self,
        field: &str,
        table: &Codes,
        custom: Option<u64>,
    ) -> Result<Vec<String>, Failure> {
        let codes = match self {
            Self::One(one) => std::slice::from_ref(one),
            Self::Many(many) => many.as_slice(),
        };
        if codes.is_empty() {
            return Err(invalid(format!("{field} is an empty list")));
        }
        codes
            .iter()
            .map(|value| code(field, value, table, custom).map(|number| number.to_string()))
            .collect()
    }
}

/// The number `value` means: a name of `table`, else digits that are a
/// code of `table` or, when `custom`, any number from `custom` up.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` and the names it takes.
pub(crate) fn code(
    field: &str,
    value: &Code,
    table: &Codes,
    custom: Option<u64>,
) -> Result<u64, Failure> {
    let number = match value {
        Code::Number(number) => Some(*number),
        Code::Text(text) => {
            let text = text.trim().to_ascii_lowercase().replace([' ', '-'], "_");
            table
                .iter()
                .find(|(_, name)| *name == text)
                .map(|(code, _)| *code)
                .or_else(|| text.parse().ok())
        }
    };
    let known = |number: u64| {
        table.iter().any(|(code, _)| *code == number) || custom.is_some_and(|from| number >= from)
    };
    match number {
        Some(number) if known(number) => Ok(number),
        _ => {
            let names: Vec<&str> = table.iter().map(|(_, name)| *name).collect();
            let more = if custom.is_some() {
                ", or a custom status's number (getAccount lists them)"
            } else {
                ""
            };
            Err(invalid(format!(
                "{field} {} is not one of {}{more}",
                match value {
                    Code::Number(number) => number.to_string(),
                    Code::Text(text) => format!("{text:?}"),
                },
                names.join(", ")
            )))
        }
    }
}

/// Priorities of tickets, problems and changes.
pub(crate) const PRIORITIES: [(u64, &str); 4] =
    [(1, "low"), (2, "medium"), (3, "high"), (4, "urgent")];

/// Urgency and impact levels.
pub(crate) const LEVELS: [(u64, &str); 3] = [(1, "low"), (2, "medium"), (3, "high")];

/// `text` as the HTML Freshservice takes: as it is when it holds a tag,
/// else escaped, with line breaks kept as `<br>`.
pub(crate) fn html(text: &str) -> String {
    let tagged = text
        .as_bytes()
        .windows(2)
        .any(|pair| pair[0] == b'<' && (pair[1].is_ascii_alphabetic() || pair[1] == b'/'));
    if tagged {
        return text.to_owned();
    }
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace("\r\n", "\n")
        .replace('\n', "<br>")
}

/// The text of `html`: tags dropped, block ends as line breaks, the
/// common entities decoded.
pub(crate) fn text_of(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        let tag = &rest[at..];
        let end = tag.find('>').map_or(tag.len(), |end| end + 1);
        let name = tag[1..end.min(tag.len())]
            .trim_start_matches('/')
            .split(|c: char| !c.is_ascii_alphanumeric())
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if matches!(
            name.as_str(),
            "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3"
        ) && !out.ends_with('\n')
            && !out.is_empty()
        {
            out.push('\n');
        }
        rest = &tag[end..];
    }
    out.push_str(rest);
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_owned()
}

/// The text of `object`'s `text` field (trimmed), else of its `html`
/// field.
pub(crate) fn plain(object: &Value, text: &str, html_key: &str) -> Value {
    match object[text].as_str() {
        Some(text) => text.trim().into(),
        None => object[html_key]
            .as_str()
            .map_or(Value::Null, |html| text_of(html).into()),
    }
}

/// `fields` of `object` copied under their camelCase names
/// (`due_by` as `dueBy`).
pub(crate) fn pick(object: &Value, fields: &[&str]) -> Map<String, Value> {
    fields
        .iter()
        .map(|field| (camel(field), object[*field].clone()))
        .collect()
}

/// `name` in camelCase (`total_calls` as `totalCalls`).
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

/// A date as filters take it (`2026-12-01`, `today`, `yesterday`,
/// `7daysAgo`), as `YYYY-MM-DD`.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when `value` is none of them.
pub(crate) fn day(field: &str, value: &str, today: i64) -> Result<String, Failure> {
    mesher_connectors_kit::time::relative_day(value, today)
        .map(mesher_connectors_kit::time::format_day)
        .ok_or_else(|| {
            invalid(format!(
                "{field} {value:?} is not a date: give 2026-12-01, today, yesterday or 7daysAgo"
            ))
        })
}

#[cfg(test)]
mod tests;
