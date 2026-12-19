// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `TeamCity` (`TeamCity` Cloud or a self-hosted server) through its REST
//! API at `<server>/app/rest`: projects and build configurations with their
//! last build, builds (list, open with failed tests, problems, changes and
//! the log tail, trigger, cancel), what is failing now, and build agents.
//!
//! The host adds the user's access token as `Authorization: Bearer` after a
//! request leaves the component, so this code never sees it. `TeamCity`
//! answers XML unless asked for JSON, refuses with `{"errors": [{"message",
//! "additionalMessage", "statusText"}]}` (tool errors quote the message),
//! and refuses a token it does not take with a plain-text 401.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::media::encode_base64;
use mesher_connectors_kit::time::{DAY, parse_time, relative_day};
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode,
    finish, refusal, structured,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value, json};

mod agents;
mod builds;
mod projects;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the server is unless the `base_url` input says otherwise:
/// `{server}` stands for a `TeamCity` Cloud name in the `server` input.
pub const DEFAULT_BASE_URL: &str = "https://{server}.teamcity.com";

/// What `{server}` in the base URL stands for.
const SERVER_SLOT: &str = "{server}";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-teamcity/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "TeamCity";

/// Where users learn to make access tokens.
const KEY_PAGE: &str = "https://www.jetbrains.com/help/teamcity/configuring-your-user-profile.html#Managing+Access+Tokens";

/// The path segments of `TeamCity`'s web pages, where an address pasted
/// from a browser stops being the server's own.
const PAGES: [&str; 14] = [
    "app",
    "admin",
    "agents",
    "build",
    "buildConfiguration",
    "change",
    "favorite",
    "investigations",
    "login.html",
    "overview.html",
    "profile",
    "project",
    "project.html",
    "viewLog.html",
];

/// The connector.
#[derive(Debug)]
pub struct TeamCity;

impl Connector for TeamCity {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(TeamCity);

/// Seconds since the Unix epoch, for `since` filters.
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
    ListProjects,
    ListBuilds,
    GetBuild,
    TriggerBuild,
    CancelBuild,
    ListFailures,
    ListAgents,
    UpdateAgent,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listProjects" => Ok(Self::ListProjects),
            "listBuilds" => Ok(Self::ListBuilds),
            "getBuild" => Ok(Self::GetBuild),
            "triggerBuild" => Ok(Self::TriggerBuild),
            "cancelBuild" => Ok(Self::CancelBuild),
            "listFailures" => Ok(Self::ListFailures),
            "listAgents" => Ok(Self::ListAgents),
            "updateAgent" => Ok(Self::UpdateAgent),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `now` is the Unix time, for `since`.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut client = Client {
        base: server(settings)?,
        transport,
    };
    let answer = match tool {
        Tool::ListProjects => projects::list_projects(&mut client, &request.json()?),
        Tool::ListBuilds => builds::list_builds(&mut client, &request.json()?, now),
        Tool::GetBuild => builds::get_build(&mut client, &request.json()?),
        Tool::TriggerBuild => builds::trigger_build(&mut client, &request.json()?),
        Tool::CancelBuild => builds::cancel_build(&mut client, &request.json()?),
        Tool::ListFailures => projects::list_failures(&mut client, &request.json()?),
        Tool::ListAgents => agents::list_agents(&mut client, &request.json()?),
        Tool::UpdateAgent => agents::update_agent(&mut client, &request.json()?),
    }?;
    structured(&Value::Object(answer))
}

/// The server's address: the `base_url` input, else the `server` input
/// filled into it.
///
/// # Errors
///
/// [`Failure::Connector`] when no server is set or it is not an https
/// address.
fn server(settings: &impl Settings) -> Result<String, Failure> {
    let base = settings.base_url("base_url", DEFAULT_BASE_URL);
    if !base.contains(SERVER_SLOT) {
        return Ok(base);
    }
    let Some(server) = settings.value("server") else {
        return Err(invalid(
            "the server input is not set: run mesher teamcity auth login and give your TeamCity \
             address, such as https://acme.teamcity.com or https://ci.example.com",
        ));
    };
    server_base(&server, &base)
}

/// The server's address from `server`: a `TeamCity` Cloud name (`acme`,
/// filled into `template`), a host (`ci.example.com`) or an https URL, with
/// a page's path (`/buildConfiguration/...`), query and trailing slash left
/// out.
///
/// # Errors
///
/// [`Failure::Connector`] for a plain http address or one with characters a
/// host cannot have.
fn server_base(server: &str, template: &str) -> Result<String, Failure> {
    let lower = server.to_ascii_lowercase();
    if lower.starts_with("http://") {
        return Err(invalid(format!(
            "the server input {server:?} uses plain http: TeamCity must be reached over https"
        )));
    }
    let rest = if lower.starts_with("https://") {
        &server["https://".len()..]
    } else {
        server
    };
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let path = path
        .split('/')
        .take_while(|segment| !PAGES.contains(segment))
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    let valid = !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b':'));
    if !valid || path.contains(char::is_whitespace) {
        return Err(invalid(format!(
            "the server input {server:?} is not a TeamCity address: give one such as \
             https://acme.teamcity.com or https://ci.example.com/teamcity"
        )));
    }
    if host.contains('.') || host.contains(':') {
        let mut base = format!("https://{host}");
        if !path.is_empty() {
            let _ = write!(base, "/{path}");
        }
        Ok(base)
    } else {
        Ok(template.replace(SERVER_SLOT, &host))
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

/// The server and the transport, for one tool call.
pub(crate) struct Client<'a, T: Transport> {
    base: String,
    transport: &'a mut T,
}

impl<T: Transport> Client<'_, T> {
    /// The answer to a GET of `path` (under the server) with `query`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn get(&mut self, path: &str, query: &Query) -> Result<Value, Failure> {
        let response = self.send(Method::Get, path, query, None)?;
        answer(&response)
    }

    /// The answer to a `method` request of `path` with a JSON `body`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn write(&mut self, method: Method, path: &str, body: &Value) -> Result<Value, Failure> {
        let response = self.send(method, path, &Query::new(), Some(body))?;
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

/// What `TeamCity` answered: its JSON (null for an empty body), or the
/// refusal in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx, quoting `TeamCity`, and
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
            "an answer that is not JSON ({}): is the server input the address of your TeamCity?",
            cut(start.trim(), 80)
        ))
    })
}

/// What a refusal says: `TeamCity answered <status>: <message>`, from its
/// `errors` list or its plain-text lines; a web page instead of the API
/// says to check the server's address, and a 401 how to get a token.
fn refused(response: &Response) -> String {
    let status = response.status;
    let body = String::from_utf8_lossy(&response.body);
    let body = body.trim();
    let mut text = if let Ok(json) = serde_json::from_str::<Value>(body) {
        match json["errors"][0]["message"].as_str().map(str::trim) {
            Some(message) if !message.is_empty() => {
                format!(
                    "{PROVIDER} answered {status}: {}",
                    cut(message, MAX_ERROR_CHARS)
                )
            }
            _ => refusal(PROVIDER, response),
        }
    } else if body.starts_with('<') {
        format!(
            "{PROVIDER} answered {status} with a web page, not its REST API: is the server input \
             the address of your TeamCity?"
        )
    } else if body.is_empty() {
        format!("{PROVIDER} answered {status}")
    } else {
        let lines: Vec<&str> = body
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        format!(
            "{PROVIDER} answered {status}: {}",
            cut(&lines.join("; "), MAX_ERROR_CHARS)
        )
    };
    if status == 401 {
        let _ = write!(
            text,
            ". The access token was refused (wrong, expired or revoked): make one in TeamCity \
             under your profile > Access Tokens ({KEY_PAGE}) and sign in again with it"
        );
    }
    text
}

/// A locator value: as given, in parentheses when it holds `:` or `,`, or
/// as `($base64:…)` when it holds `(`, `)` or `$`, as `TeamCity` reads them.
fn value(text: &str) -> String {
    if text.contains(['(', ')', '$']) {
        format!("($base64:{})", base64url(text))
    } else if text.contains([':', ',']) {
        format!("({text})")
    } else {
        text.to_owned()
    }
}

/// A branch dimension's value: the name as given, or by `name:(value:…)`
/// when it holds locator syntax, which `TeamCity` reads even once decoded.
fn branch(name: &str) -> String {
    if name.contains([':', ',', '(', ')', '$']) {
        format!("(name:(value:($base64:{})))", base64url(name))
    } else {
        name.to_owned()
    }
}

/// `text` as unpadded base64url.
fn base64url(text: &str) -> String {
    encode_base64(text.as_bytes())
        .trim_end_matches('=')
        .replace('+', "-")
        .replace('/', "_")
}

/// `TeamCity`'s time (`20261219T045745+0000`) as ISO 8601
/// (`2026-12-19T04:57:45+00:00`); anything else as given.
fn iso_time(text: &str) -> String {
    let bytes = text.as_bytes();
    if text.len() == 20 && text.is_ascii() && bytes[8] == b'T' {
        format!(
            "{}-{}-{}T{}:{}:{}{}:{}",
            &text[0..4],
            &text[4..6],
            &text[6..8],
            &text[9..11],
            &text[11..13],
            &text[13..15],
            &text[15..18],
            &text[18..20]
        )
    } else {
        text.to_owned()
    }
}

/// The ISO 8601 time in `value`, or null.
fn time_of(value: &Value) -> Value {
    value
        .as_str()
        .map_or(Value::Null, |text| json!(iso_time(text)))
}

/// Unix seconds as `TeamCity` writes a time in a locator
/// (`20261219T000000+0000`).
fn tc_time(seconds: i64) -> String {
    let (year, month, day) = mesher_connectors_kit::time::civil_from_days(seconds.div_euclid(DAY));
    let rest = seconds.rem_euclid(DAY);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}+0000",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// A moment as agents write it: Unix seconds, an ISO 8601 date or
/// date-time, `today`, `yesterday`, `NdaysAgo` (midnight UTC) or
/// `NhoursAgo`, in Unix seconds.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else; `field` names the input.
fn moment(field: &str, given: &str, now: i64) -> Result<i64, Failure> {
    let given = given.trim();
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
        "{field} {given:?} is not a time: give Unix seconds, an ISO 8601 date or date-time \
         (2026-12-01T09:00:00Z), today, yesterday, NdaysAgo or NhoursAgo"
    )))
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
                "{field} must be a number such as 4102 (the id listBuilds gives, not the build \
                 number), not {text:?}"
            )))
        }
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

/// `given`, else `default`, when it lies in `1..=max`.
///
/// # Errors
///
/// [`Failure::Connector`] when it does not; `field` names it.
fn bounded(
    field: &str,
    given: Option<usize>,
    default: usize,
    max: usize,
) -> Result<usize, Failure> {
    let value = given.unwrap_or(default);
    if (1..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} must be from 1 to {max}, not {value}"
        )))
    }
}

/// The list in `value`, or none.
fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Sets `key` to `value` unless it is null or `false`.
fn put(map: &mut Map<String, Value>, key: &str, value: Value) {
    if !value.is_null() && value != Value::Bool(false) {
        map.insert(key.into(), value);
    }
}

/// Whether `TeamCity` left more items than it gave (`nextHref`).
fn more(answer: &Value) -> bool {
    answer["nextHref"].is_string()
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
