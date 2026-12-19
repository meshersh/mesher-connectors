// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `StatusCake` through its REST API v1 at `https://api.statuscake.com/v1`:
//! uptime, pagespeed, SSL and heartbeat checks, an uptime check's results,
//! up and down periods and alerts, a pagespeed check's runs, maintenance
//! windows, contact groups and the monitoring locations.
//!
//! The host adds the user's API token as `Authorization: Bearer` after a
//! request leaves the component, so this code never sees it. Writes are
//! form-encoded, lists as `field[]=a&field[]=b`. `StatusCake` refuses with
//! `{"message", "errors": {field: [reasons]}}`, which tool errors quote; a
//! token it does not know gets a 403 with an empty body from its edge.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::{DAY, civil_from_days, parse_time, relative_day};
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode,
    finish, refusal, structured,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value, json};

mod checks;
mod contacts;
mod history;
mod maintenance;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.statuscake.com/v1";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-statuscake/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "StatusCake";

/// Where users make API tokens.
const KEY_PAGE: &str = "https://app.statuscake.com/User.php";

/// The most items a list endpoint gives per page.
const PAGE_SIZE: usize = 100;

/// The most pages a list reads, so 1000 items.
const MAX_PAGES: u64 = 10;

/// The connector.
#[derive(Debug)]
pub struct StatusCake;

impl Connector for StatusCake {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(StatusCake);

/// Seconds since the Unix epoch, for default periods and days left.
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
    GetCheckHistory,
    ListMaintenanceWindows,
    SaveMaintenanceWindow,
    DeleteMaintenanceWindows,
    ListContactGroups,
    SaveContactGroup,
    DeleteContactGroups,
    ListLocations,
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
            "getCheckHistory" => Ok(Self::GetCheckHistory),
            "listMaintenanceWindows" => Ok(Self::ListMaintenanceWindows),
            "saveMaintenanceWindow" => Ok(Self::SaveMaintenanceWindow),
            "deleteMaintenanceWindows" => Ok(Self::DeleteMaintenanceWindows),
            "listContactGroups" => Ok(Self::ListContactGroups),
            "saveContactGroup" => Ok(Self::SaveContactGroup),
            "deleteContactGroups" => Ok(Self::DeleteContactGroups),
            "listLocations" => Ok(Self::ListLocations),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `now` is the Unix time, for default
/// periods and days left.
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
    let answer = match tool {
        Tool::ListChecks => checks::list_checks(&mut client, &request.json()?, now),
        Tool::GetCheck => checks::get_check(&mut client, &request.json()?, now),
        Tool::CreateCheck => checks::create_check(&mut client, &request.json()?, now),
        Tool::UpdateCheck => checks::update_check(&mut client, &request.json()?, now),
        Tool::PauseChecks => checks::pause_checks(&mut client, &request.json()?),
        Tool::DeleteChecks => checks::delete_checks(&mut client, &request.json()?),
        Tool::GetCheckHistory => history::get_check_history(&mut client, &request.json()?, now),
        Tool::ListMaintenanceWindows => maintenance::list_windows(&mut client, &request.json()?),
        Tool::SaveMaintenanceWindow => maintenance::save_window(&mut client, &request.json()?),
        Tool::DeleteMaintenanceWindows => {
            maintenance::delete_windows(&mut client, &request.json()?)
        }
        Tool::ListContactGroups => contacts::list_groups(&mut client, &request.json()?),
        Tool::SaveContactGroup => contacts::save_group(&mut client, &request.json()?),
        Tool::DeleteContactGroups => contacts::delete_groups(&mut client, &request.json()?),
        Tool::ListLocations => contacts::list_locations(&mut client, &request.json()?),
    }?;
    structured(&Value::Object(answer))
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

/// A form-encoded request body, in the order fields were added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Form(Vec<(String, String)>);

impl Form {
    /// Adds `key=value`.
    fn text(&mut self, key: &str, value: impl Into<String>) {
        self.0.push((key.to_owned(), value.into()));
    }

    /// Adds the list `key[]=a&key[]=b`, or `key[]=` (which clears it) when
    /// `items` is empty.
    fn list(&mut self, key: &str, items: &[String]) {
        let key = format!("{key}[]");
        if items.is_empty() {
            self.0.push((key.clone(), String::new()));
        }
        for item in items {
            self.0.push((key.clone(), item.clone()));
        }
    }

    /// Whether nothing was added.
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The body: `key=value` pairs joined by `&`, values percent-encoded.
    fn encoded(&self) -> String {
        self.0
            .iter()
            .map(|(key, value)| format!("{key}={}", encode(value)))
            .collect::<Vec<_>>()
            .join("&")
    }
}

/// The API and the transport, for one tool call.
pub(crate) struct Client<'a, T: Transport> {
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
        let response = self.send(Method::Get, path, query, None)?;
        answer(&response)
    }

    /// The answer to a `method` request of `path` with a form `body`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn write(&mut self, method: Method, path: &str, body: &Form) -> Result<Value, Failure> {
        let response = self.send(method, path, &Query::new(), Some(body))?;
        answer(&response)
    }

    /// The answer to a `method` request, or `StatusCake`'s refusal as text,
    /// so a tool that makes several changes can report each one.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    fn attempt(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Form>,
    ) -> Result<Result<Value, String>, Failure> {
        let response = self.send(method, path, &Query::new(), body)?;
        if success(&response) {
            decode(&response).map(Ok)
        } else {
            Ok(Err(refused(&response)))
        }
    }

    /// Every item of a paged list at `path` (`page` and `limit`), up to
    /// [`MAX_PAGES`] pages, and whether more were left unread.
    ///
    /// # Errors
    ///
    /// As [`Client::get`].
    fn pages(&mut self, path: &str, query: &Query) -> Result<(Vec<Value>, bool), Failure> {
        let mut items = Vec::new();
        let mut page = 1;
        loop {
            let mut paged = query.clone();
            paged.push(("page", page.to_string()));
            paged.push(("limit", PAGE_SIZE.to_string()));
            let answer = self.get(path, &paged)?;
            items.extend(list(&answer["data"]).iter().cloned());
            let last = answer["metadata"]["page_count"].as_u64().unwrap_or(1);
            if page >= last {
                return Ok((items, false));
            }
            if page >= MAX_PAGES {
                return Ok((items, true));
            }
            page += 1;
        }
    }

    /// Up to `limit` records at `path` (newest first) from `after` to
    /// `before` (Unix seconds), following each answer's `links.next`,
    /// whether more were left unread, and the first answer's `metadata`
    /// (a pagespeed check's aggregates over the period).
    ///
    /// # Errors
    ///
    /// As [`Client::get`].
    fn records(
        &mut self,
        path: &str,
        after: i64,
        mut before: i64,
        limit: usize,
    ) -> Result<(Vec<Value>, bool, Value), Failure> {
        let mut items = Vec::new();
        let mut metadata = None;
        loop {
            let want = (limit - items.len()).min(PAGE_SIZE);
            let query = vec![
                ("limit", want.to_string()),
                ("after", after.to_string()),
                ("before", before.to_string()),
            ];
            let answer = self.get(path, &query)?;
            metadata.get_or_insert_with(|| answer["metadata"].clone());
            let got = list(&answer["data"]);
            items.extend(got.iter().take(want).cloned());
            let next = answer["links"]["next"]
                .as_str()
                .and_then(before_of)
                .filter(|next| *next < before && !got.is_empty());
            match next {
                Some(next) if items.len() < limit => before = next,
                Some(_) => return Ok((items, true, metadata.unwrap_or_default())),
                None => return Ok((items, false, metadata.unwrap_or_default())),
            }
        }
    }

    /// Sends one request.
    fn send(
        &mut self,
        method: Method,
        path: &str,
        query: &Query,
        body: Option<&Form>,
    ) -> Result<Response, Failure> {
        let mut request = Request::new(method, url(&self.base, path, query))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request
                .header("content-type", "application/x-www-form-urlencoded")
                .body(body.encoded());
        }
        Ok(self.transport.send(request)?)
    }
}

/// Writes `form` to the resource at `path` (a PUT of `path/id` when `id`
/// is given, else a POST that makes one), then reads it back and answers
/// it under `key` as `show` shows it, or its id and why it could not be
/// read.
///
/// # Errors
///
/// [`Failure::Connector`] when an update changes nothing, and as
/// [`Client::write`].
fn save(
    client: &mut Client<'_, impl Transport>,
    path: &str,
    id: Option<&str>,
    form: &Form,
    key: &str,
    show: &dyn Fn(&Value) -> Value,
) -> Result<Map<String, Value>, Failure> {
    let id = if let Some(id) = id {
        if form.is_empty() {
            return Err(invalid("nothing to change: give at least one setting"));
        }
        client.write(Method::Put, &format!("{path}/{id}"), form)?;
        id.to_owned()
    } else {
        new_id(&client.write(Method::Post, path, form)?)?
    };
    let mut out = Map::new();
    match client.attempt(Method::Get, &format!("{path}/{id}"), None)? {
        Ok(answer) => {
            out.insert(key.into(), show(&answer["data"]));
        }
        Err(error) => {
            out.insert(key.into(), json!({ "id": id }));
            out.insert("readError".into(), json!(error));
        }
    }
    Ok(out)
}

/// The `before` of a `links.next` address.
fn before_of(link: &str) -> Option<i64> {
    let (_, query) = link.split_once('?')?;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("before="))
        .and_then(|value| value.parse().ok())
}

/// Whether `response` is a 2xx.
fn success(response: &Response) -> bool {
    (200..300).contains(&response.status)
}

/// What `StatusCake` answered: its JSON (null for an empty body), or the
/// refusal in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx, quoting `StatusCake`'s
/// message, and [`Failure::Connector`] when the body is not JSON.
fn answer(response: &Response) -> Result<Value, Failure> {
    if success(response) {
        decode(response)
    } else {
        Err(api_error(refused(response)))
    }
}

/// The JSON of a 2xx answer, null when it is empty (as a 204 is).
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

/// What a refusal says: `StatusCake answered <status>: <message> (<field>:
/// <reason>; …)`; for a 401 or 403 with no body (the edge refusing the
/// token), how to get a token; else as the kit reads other error bodies.
fn refused(response: &Response) -> String {
    let body = serde_json::from_slice::<Value>(&response.body).unwrap_or_default();
    let message = body["message"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let status = response.status;
    match message {
        Some(message) => {
            let mut text = format!("{PROVIDER} answered {status}: {message}");
            let reasons = reasons(&body["errors"]);
            if !reasons.is_empty() {
                let _ = write!(text, " ({reasons})");
            }
            cut(&text, MAX_ERROR_CHARS)
        }
        None if matches!(status, 401 | 403)
            && response.body.iter().all(u8::is_ascii_whitespace) =>
        {
            format!(
                "{PROVIDER} answered {status}: the API token was refused (missing, wrong or \
                 deleted). Make one at {KEY_PAGE} and sign in again with it"
            )
        }
        None if body["message"].is_string() => format!("{PROVIDER} answered {status}"),
        None => refusal(PROVIDER, response),
    }
}

/// `{"field": ["reason", …]}` as `field: reason, reason; field: …`.
fn reasons(errors: &Value) -> String {
    errors.as_object().map_or_else(String::new, |fields| {
        fields
            .iter()
            .map(|(field, why)| {
                let why = match why {
                    Value::Array(items) => items
                        .iter()
                        .map(|item| {
                            item.as_str()
                                .map_or_else(|| item.to_string(), str::to_owned)
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                    Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                format!("{field}: {why}")
            })
            .collect::<Vec<_>>()
            .join("; ")
    })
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
    /// The id's digits.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when it is not a positive whole number;
    /// `field` names it.
    fn digits(&self, field: &str) -> Result<String, Failure> {
        let text = match self {
            Self::Number(number) => number.to_string(),
            Self::Text(text) => text.trim().to_owned(),
        };
        if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) && text != "0" {
            Ok(text)
        } else {
            Err(invalid(format!(
                "{field} must be an id such as 123 (the list tools give them), not {text:?}"
            )))
        }
    }
}

/// Every id in `ids`, refusing an empty list.
///
/// # Errors
///
/// [`Failure::Connector`] when `ids` is empty or one is not an id; `field`
/// names them.
fn id_list(field: &str, ids: &[Id]) -> Result<Vec<String>, Failure> {
    if ids.is_empty() {
        return Err(invalid(format!("{field} is empty: give at least one id")));
    }
    ids.iter().map(|id| id.digits(field)).collect()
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

/// The list in `value`, or none.
fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// `snake_case` as `camelCase`.
fn camel(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    let mut upper = false;
    for character in key.chars() {
        if character == '_' {
            upper = true;
        } else if upper {
            out.extend(character.to_uppercase());
            upper = false;
        } else {
            out.push(character);
        }
    }
    out
}

/// `value` with every object key in `camelCase`, as the tools' inputs name
/// them.
fn camelize(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| (camel(key), camelize(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(camelize).collect()),
        other => other.clone(),
    }
}

/// The object `value` holds (camelized), or an empty one.
fn object(value: &Value) -> Map<String, Value> {
    match camelize(value) {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

/// `given`, else `default`, when it lies in `min..=max`.
///
/// # Errors
///
/// [`Failure::Connector`] when it does not; `field` names it.
fn bounded(
    field: &str,
    given: Option<usize>,
    default: usize,
    min: usize,
    max: usize,
) -> Result<usize, Failure> {
    let value = given.unwrap_or(default);
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} must be from {min} to {max}, not {value}"
        )))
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

/// The new id in a create's answer (`{"data": {"new_id": "123"}}`).
///
/// # Errors
///
/// [`Failure::Connector`] when the answer holds none.
fn new_id(answer: &Value) -> Result<String, Failure> {
    let id = &answer["data"]["new_id"];
    id.as_str()
        .map(str::to_owned)
        .or_else(|| id.as_u64().map(|id| id.to_string()))
        .ok_or_else(|| {
            upstream(format!(
                "no new_id in its answer ({})",
                cut(&answer.to_string(), 80)
            ))
        })
}

/// The result of one change among several: `done`, or `StatusCake`'s
/// refusal.
fn outcome(mut item: Map<String, Value>, result: Result<Value, String>) -> Value {
    match result {
        Ok(_) => item.insert("done".into(), json!(true)),
        Err(error) => item.insert("error".into(), json!(error)),
    };
    Value::Object(item)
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
