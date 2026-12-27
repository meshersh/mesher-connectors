// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Okta through its management API at `https://<org>.okta.com/api/v1`:
//! users found, read, created, updated and moved through their lifecycle;
//! groups with their members, apps and rules; apps with who has them;
//! the System Log; and policies with their rules.
//!
//! The host signs every request with `Authorization: SSWS <API token>`
//! after it leaves the component, so this code never sees the token.
//! Okta refuses with `{"errorCode", "errorSummary", "errorCauses":
//! [{"errorSummary"}]}`. A wrong token and an org that does not exist
//! both get 401 `E0000011`.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode, finish,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::{Map, Value, json};

mod account;
mod apps;
mod groups;
mod lifecycle;
mod logs;
mod policies;
mod users;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Okta is unless the `base_url` input says otherwise: `{org}`
/// stands for the `org` input.
pub const DEFAULT_BASE_URL: &str = "https://{org}.okta.com";

/// The path every request goes under.
const API_PATH: &str = "/api/v1";

/// The domains Okta orgs live under.
const DOMAINS: [&str; 5] = [
    "okta.com",
    "oktapreview.com",
    "okta-emea.com",
    "okta-gov.com",
    "okta.mil",
];

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-okta/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Okta";

/// Where users learn how to create an API token.
const KEY_PAGE: &str = "https://developer.okta.com/docs/guides/create-an-api-token/main/";

/// The connector.
#[derive(Debug)]
pub struct Okta;

impl Connector for Okta {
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

mesher_sdk::export_connector!(Okta);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindUsers,
    GetUser,
    CreateUser,
    UpdateUser,
    ChangeUserStatus,
    FindGroups,
    GetGroup,
    SaveGroup,
    ChangeGroupMembers,
    FindApps,
    GetApp,
    ChangeAppAssignments,
    SearchSystemLog,
    ListPolicies,
    GetAccount,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "findUsers" => Ok(Self::FindUsers),
            "getUser" => Ok(Self::GetUser),
            "createUser" => Ok(Self::CreateUser),
            "updateUser" => Ok(Self::UpdateUser),
            "changeUserStatus" => Ok(Self::ChangeUserStatus),
            "findGroups" => Ok(Self::FindGroups),
            "getGroup" => Ok(Self::GetGroup),
            "saveGroup" => Ok(Self::SaveGroup),
            "changeGroupMembers" => Ok(Self::ChangeGroupMembers),
            "findApps" => Ok(Self::FindApps),
            "getApp" => Ok(Self::GetApp),
            "changeAppAssignments" => Ok(Self::ChangeAppAssignments),
            "searchSystemLog" => Ok(Self::SearchSystemLog),
            "listPolicies" => Ok(Self::ListPolicies),
            "getAccount" => Ok(Self::GetAccount),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `now` is the time in Unix seconds.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut api = Api {
        base: base(settings)?,
        transport,
    };
    match tool {
        Tool::FindUsers => users::find(&mut api, &request.json()?),
        Tool::GetUser => users::get(&mut api, &request.json()?),
        Tool::CreateUser => users::create(&mut api, &request.json()?),
        Tool::UpdateUser => users::update(&mut api, &request.json()?),
        Tool::ChangeUserStatus => lifecycle::change(&mut api, &request.json()?),
        Tool::FindGroups => groups::find(&mut api, &request.json()?),
        Tool::GetGroup => groups::get(&mut api, &request.json()?),
        Tool::SaveGroup => groups::save(&mut api, &request.json()?),
        Tool::ChangeGroupMembers => groups::change_members(&mut api, &request.json()?),
        Tool::FindApps => apps::find(&mut api, &request.json()?),
        Tool::GetApp => apps::get(&mut api, &request.json()?),
        Tool::ChangeAppAssignments => apps::change_assignments(&mut api, &request.json()?),
        Tool::SearchSystemLog => logs::search(&mut api, &request.json()?, now),
        Tool::ListPolicies => policies::list(&mut api, &request.json()?),
        Tool::GetAccount => account::get(&mut api, &request.json()?),
    }
}

/// The org's address: the `base_url` input with `{org}` filled in from the
/// `org` input.
///
/// # Errors
///
/// [`Failure::Connector`] when the base URL needs an org and none that
/// Okta could have is set.
fn base(settings: &impl Settings) -> Result<String, Failure> {
    let base = settings.base_url("base_url", DEFAULT_BASE_URL);
    if !base.contains("{org}") {
        return Ok(base);
    }
    let (label, domain) = org(settings.value("org").as_deref())?;
    Ok(base
        .replace("{org}.okta.com", &format!("{label}.{domain}"))
        .replace("{org}", &label))
}

/// The org's subdomain and domain, from `acme`, `acme.okta.com`,
/// `acme.oktapreview.com` or an admin console URL
/// (`https://acme-admin.okta.com/…`), lowercased.
///
/// # Errors
///
/// [`Failure::Connector`] when it is missing or not an Okta org.
fn org(value: Option<&str>) -> Result<(String, &'static str), Failure> {
    let Some(value) = value else {
        return Err(invalid(
            "the org input is not set: run mesher okta tools auth login and give your Okta org, \
             the acme of acme.okta.com",
        ));
    };
    let lower = value.to_ascii_lowercase();
    let host = lower
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let host = host.split('/').next().unwrap_or_default();
    let (label, domain) = DOMAINS
        .into_iter()
        .find_map(|domain| Some((host.strip_suffix(domain)?.strip_suffix('.')?, domain)))
        .unwrap_or((host, DOMAINS[0]));
    let label = label.strip_suffix("-admin").unwrap_or(label);
    let valid = !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if valid {
        Ok((label.to_owned(), domain))
    } else {
        Err(invalid(format!(
            "the org input {value:?} is not an Okta org: give the acme of acme.okta.com, or a full \
             address such as acme.oktapreview.com (for a custom domain, give the okta.com address \
             behind it)"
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

/// A decoded 2xx answer.
#[derive(Debug)]
pub(crate) struct Page {
    /// The answer, null when it had no body.
    pub(crate) value: Value,
    /// The cursor of the next page, from the `Link` header.
    pub(crate) next: Option<String>,
}

/// What Okta answered: the page, or the text of its refusal.
pub(crate) type Exchange = Result<Page, String>;

/// The org's API and the transport that reaches it.
pub(crate) struct Api<'a> {
    /// The org's address, such as `https://acme.okta.com`.
    base: String,
    transport: &'a mut dyn Transport,
}

impl Api<'_> {
    /// Sends a request of `path` (with its query) under the API path, with
    /// `body` as JSON when there is one: the page, or the refusal's text.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or a 2xx answer is not
    /// JSON.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    pub(crate) fn exchange(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Exchange, Failure> {
        let mut request = Request::new(method, format!("{}{API_PATH}{path}", self.base))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request.json(body).expect("a JSON value always encodes");
        }
        let response = self.transport.send(request)?;
        if !(200..300).contains(&response.status) {
            return Ok(Err(refusal(&self.base, &response)));
        }
        let next = next_cursor(&response);
        // Lifecycle calls, memberships and removals answer with no body.
        if response.body.trim_ascii().is_empty() {
            let value = Value::Null;
            return Ok(Ok(Page { value, next }));
        }
        let value = serde_json::from_slice(&response.body).map_err(|err| {
            Failure::Connector(ConnectorError::Upstream(format!(
                "{PROVIDER} sent an answer that could not be read: {err}"
            )))
        })?;
        Ok(Ok(Page { value, next }))
    }

    /// GETs `path`, answering a refusal as its text instead of failing.
    ///
    /// # Errors
    ///
    /// As [`Api::exchange`].
    pub(crate) fn try_get(&mut self, path: &str) -> Result<Exchange, Failure> {
        self.exchange(Method::Get, path, None)
    }

    /// GETs `path`.
    ///
    /// # Errors
    ///
    /// [`Failure::Api`] quoting Okta's refusal, else as [`Api::exchange`].
    pub(crate) fn get(&mut self, path: &str) -> Result<Page, Failure> {
        self.try_get(path)?.map_err(tool_error)
    }

    /// Sends `body` to `path` and answers the decoded answer.
    ///
    /// # Errors
    ///
    /// [`Failure::Api`] quoting Okta's refusal, else as [`Api::exchange`].
    pub(crate) fn write(
        &mut self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<Value, Failure> {
        let page = self.exchange(method, path, Some(body))?;
        page.map(|page| page.value).map_err(tool_error)
    }
}

/// The `after` cursor of the `Link` header's `rel="next"` URL, decoded.
fn next_cursor(response: &Response) -> Option<String> {
    response
        .headers
        .iter()
        .filter(|(name, _)| name == "link")
        .flat_map(|(_, value)| value.split(", <"))
        .filter(|link| link.contains("rel=\"next\""))
        .find_map(|link| {
            let (url, _) = link.split_once('>')?;
            let (_, query) = url.split_once('?')?;
            query
                .split('&')
                .find_map(|pair| pair.strip_prefix("after="))
                .map(decode)
        })
}

/// `text` with its percent-encoding undone; an escape that is not one
/// stays as it is.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        out.push(escaped.unwrap_or(bytes[at]));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// What a refusal says: `Okta answered <status>: <summary> (<code>)`, its
/// causes, and a hint for a refused token, a role that may not, and a
/// rate limit.
fn refusal(base: &str, response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let parsed: Value = serde_json::from_str(&body).unwrap_or_default();
    let mut text = format!("{PROVIDER} answered {}", response.status);
    let message = match parsed["errorSummary"].as_str() {
        Some(summary) => {
            let mut message = summary.trim().trim_end_matches('.').to_owned();
            if let Some(code) = parsed["errorCode"].as_str() {
                let _ = write!(message, " ({code})");
            }
            let causes: Vec<&str> = list(&parsed["errorCauses"])
                .iter()
                .filter_map(|cause| cause["errorSummary"].as_str())
                .collect();
            if !causes.is_empty() {
                let _ = write!(message, ": {}", causes.join("; "));
            }
            message
        }
        None => body.trim().to_owned(),
    };
    if !message.is_empty() {
        let _ = write!(text, ": {}", cut(&message, MAX_ERROR_CHARS));
    }
    match response.status {
        401 => {
            let _ = write!(
                text,
                ". The API token was refused, or {base} is not your Okta org (Okta answers both \
                 alike). Tokens expire after 30 days without use, and stop working when the admin \
                 who made them is deactivated: make one ({KEY_PAGE}), then run mesher okta tools \
                 auth logout and auth login again"
            );
        }
        403 => text.push_str(
            ". The token acts as the admin who made it: that admin's role may not allow this",
        ),
        429 => {
            text.push_str(". Too many requests for the org's rate limit: wait a minute and retry");
        }
        _ => {}
    }
    text
}

/// The items of a JSON list, none for anything else.
pub(crate) fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Whether `text` is an Okta id of the kind `prefix` marks: `00u` a user,
/// `00g` a group, `0oa` an app.
pub(crate) fn is_id(text: &str, prefix: &str) -> bool {
    text.len() == 20
        && text.starts_with(prefix)
        && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// `value` trimmed.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is blank.
pub(crate) fn filled<'a>(field: &str, value: &'a str) -> Result<&'a str, Failure> {
    let value = value.trim();
    if value.is_empty() {
        return Err(invalid(format!("{field} is empty")));
    }
    Ok(value)
}

/// `limit`, else `default`.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not 1 to `max`.
pub(crate) fn limit(limit: Option<u64>, default: u64, max: u64) -> Result<u64, Failure> {
    let limit = limit.unwrap_or(default);
    if (1..=max).contains(&limit) {
        Ok(limit)
    } else {
        Err(invalid(format!("limit must be 1 to {max}")))
    }
}

/// `value` as a quoted string of a filter expression.
pub(crate) fn quoted(value: &str) -> String {
    format!(
        "\"{}\"",
        value.trim().replace('\\', "\\\\").replace('"', "\\\"")
    )
}

/// `terms` joined by `or`, in parentheses when there are several.
pub(crate) fn any_of(terms: &[String]) -> String {
    if terms.len() == 1 {
        terms.concat()
    } else {
        format!("({})", terms.join(" or "))
    }
}

/// `terms` joined by `and`, `None` when there are none.
pub(crate) fn all_of(terms: &[String]) -> Option<String> {
    (!terms.is_empty()).then(|| terms.join(" and "))
}

/// The one of `found` whose name (by `name_of`) is `name`, case ignored.
///
/// # Errors
///
/// The text of a tool error, listing the ids to choose from, when none or
/// several match.
pub(crate) fn choose(
    kind: &str,
    name: &str,
    found: &[Value],
    name_of: fn(&Value) -> &Value,
) -> Result<Value, String> {
    let named = |item: &Value| name_of(item).as_str().unwrap_or_default().to_owned();
    let exact: Vec<&Value> = found
        .iter()
        .filter(|item| named(item).eq_ignore_ascii_case(name))
        .collect();
    if let [only] = exact[..] {
        return Ok(only.clone());
    }
    if found.is_empty() {
        return Err(format!(
            "no {kind} is named {name:?}: check the name, or give its id"
        ));
    }
    let (problem, choices) = if exact.is_empty() {
        ("no", found.iter().collect())
    } else {
        ("more than one", exact)
    };
    let choices: Vec<String> = choices
        .iter()
        .take(10)
        .map(|item| format!("{} ({})", text(&item["id"]), named(item)))
        .collect();
    Err(format!(
        "{problem} {kind} is named exactly {name:?}: give the full name or the id of one of {}",
        choices.join(", ")
    ))
}

/// The text `value` holds, empty for anything else.
pub(crate) fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// `fields` of `object`, null for those it lacks.
pub(crate) fn pick(object: &Value, fields: &[&str]) -> Map<String, Value> {
    fields
        .iter()
        .map(|field| ((*field).to_owned(), object[*field].clone()))
        .collect()
}

/// One entry of a batch: what was asked, and the refusal if there was one.
pub(crate) fn outcome(action: &str, kind: &str, who: &str, done: Result<(), String>) -> Value {
    let mut entry = json!({ "action": action, kind: who, "ok": done.is_ok() });
    if let Err(error) = done {
        entry["error"] = error.into();
    }
    entry
}

/// The answer of a batch: how many changes went through, how many did not,
/// and each one's outcome after `head`.
///
/// # Errors
///
/// None in practice: the answer is an object.
pub(crate) fn batch(
    mut head: Map<String, Value>,
    results: Vec<Value>,
) -> Result<ToolResponse, Failure> {
    let failed = results.iter().filter(|entry| entry["ok"] == false).count();
    head.insert("changed".into(), (results.len() - failed).into());
    head.insert("failed".into(), failed.into());
    head.insert("results".into(), results.into());
    mesher_connectors_kit::structured(&head)
}

/// The most changes one batch call makes.
const MAX_CHANGES: usize = 50;

/// Checks the size of a batch of `count` changes.
///
/// # Errors
///
/// [`Failure::Connector`] when there is nothing to change or too much.
pub(crate) fn check_batch(count: usize, fields: &str) -> Result<(), Failure> {
    if count == 0 {
        return Err(invalid(format!("nothing to change: give {fields}")));
    }
    if count > MAX_CHANGES {
        return Err(invalid(format!(
            "{count} changes are too many for one call: give at most {MAX_CHANGES}"
        )));
    }
    Ok(())
}

/// A query string built from parts, each left out when `None`.
#[derive(Debug, Default)]
pub(crate) struct Query(String);

impl Query {
    /// A part whose value is encoded.
    pub(crate) fn text(mut self, key: &str, value: Option<&str>) -> Self {
        if let Some(value) = value {
            let separator = if self.0.is_empty() { '?' } else { '&' };
            let _ = write!(self.0, "{separator}{key}={}", encode(value));
        }
        self
    }

    /// The page: its size and the cursor it starts after.
    pub(crate) fn page(self, limit: u64, cursor: Option<&str>) -> Self {
        self.text("limit", Some(&limit.to_string()))
            .text("after", cursor)
    }

    /// `path` followed by the query.
    pub(crate) fn on(self, path: &str) -> String {
        format!("{path}{}", self.0)
    }
}

#[cfg(test)]
mod tests;
