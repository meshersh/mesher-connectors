// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! GoSquared through its REST API at `https://api.gosquared.com`: the sites
//! a key reaches, real-time visitors (Now), historical trends and ecommerce
//! sales, People CRM (search, profiles, smart groups, properties, deletion),
//! events and transactions (Tracking), and live chat conversations (Chat).
//!
//! The host adds the user's API key as the `api_key` query parameter after a
//! request leaves the component, so this code never sees it. Every call but
//! the account's names a site with `site_token`: the tool's `siteToken`,
//! else the `site_token` input, else the only site the key reaches.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::{format_day, parse_time, relative_day};
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, cut, encode, finish, refusal,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::{Map, Value};

mod analytics;
mod chat;
mod people;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.gosquared.com";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-gosquared/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "GoSquared";

/// The most sites an error lists when a call must name one.
const MAX_CHOICES: usize = 20;

/// Seconds in a day.
const DAY: i64 = 86_400;

/// The connector.
#[derive(Debug)]
pub struct GoSquared;

impl Connector for GoSquared {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GoSquared);

/// Seconds since the Unix epoch, for relative dates.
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
    ListSites,
    GetRealtime,
    GetTrends,
    GetEcommerce,
    SearchPeople,
    GetPerson,
    ListPeopleFields,
    UpdatePerson,
    DeletePerson,
    TrackEvent,
    TrackTransaction,
    ListChats,
    GetChat,
    ReplyToChat,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listSites" => Ok(Self::ListSites),
            "getRealtime" => Ok(Self::GetRealtime),
            "getTrends" => Ok(Self::GetTrends),
            "getEcommerce" => Ok(Self::GetEcommerce),
            "searchPeople" => Ok(Self::SearchPeople),
            "getPerson" => Ok(Self::GetPerson),
            "listPeopleFields" => Ok(Self::ListPeopleFields),
            "updatePerson" => Ok(Self::UpdatePerson),
            "deletePerson" => Ok(Self::DeletePerson),
            "trackEvent" => Ok(Self::TrackEvent),
            "trackTransaction" => Ok(Self::TrackTransaction),
            "listChats" => Ok(Self::ListChats),
            "getChat" => Ok(Self::GetChat),
            "replyToChat" => Ok(Self::ReplyToChat),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `now` is the Unix time, for relative
/// dates.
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
        default_site: settings.value("site_token"),
    };
    let today = now.div_euclid(DAY);
    match tool {
        Tool::ListSites => analytics::list_sites(&mut client, &request.json()?),
        Tool::GetRealtime => analytics::get_realtime(&mut client, &request.json()?),
        Tool::GetTrends => analytics::get_report(
            &mut client,
            &request.json()?,
            analytics::Kind::Trends,
            today,
        ),
        Tool::GetEcommerce => analytics::get_report(
            &mut client,
            &request.json()?,
            analytics::Kind::Ecommerce,
            today,
        ),
        Tool::SearchPeople => people::search_people(&mut client, &request.json()?),
        Tool::GetPerson => people::get_person(&mut client, &request.json()?, today),
        Tool::ListPeopleFields => people::list_people_fields(&mut client, &request.json()?),
        Tool::UpdatePerson => people::update_person(&mut client, &request.json()?),
        Tool::DeletePerson => people::delete_person(&mut client, &request.json()?),
        Tool::TrackEvent => people::track_event(&mut client, &request.json()?),
        Tool::TrackTransaction => people::track_transaction(&mut client, &request.json()?),
        Tool::ListChats => chat::list_chats(&mut client, &request.json()?, today),
        Tool::GetChat => chat::get_chat(&mut client, &request.json()?),
        Tool::ReplyToChat => chat::reply_to_chat(&mut client, &request.json()?),
    }
}

/// A request's query parameters, in order.
type Query = Vec<(String, String)>;

/// `pairs` as a [`Query`].
fn query<'a>(pairs: impl IntoIterator<Item = (&'a str, String)>) -> Query {
    pairs
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect()
}

/// The address of `path` under `base`, with the site token first, then
/// `query`, each value percent-encoded.
fn url(base: &str, path: &str, site: Option<&str>, query: &Query) -> String {
    let mut out = format!("{base}/{path}");
    let site = site.map(|token| ("site_token", token));
    let pairs = site.into_iter().chain(
        query
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str())),
    );
    for (at, (key, value)) in pairs.enumerate() {
        let separator = if at == 0 { '?' } else { '&' };
        let _ = write!(out, "{separator}{key}={}", encode(value));
    }
    out
}

/// The API, the transport and the default site, for one tool call.
struct Client<'a, T: Transport> {
    base: String,
    transport: &'a mut T,
    default_site: Option<String>,
}

impl<T: Transport> Client<'_, T> {
    /// The answer to a GET of `path` for `site` with `query`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn get(&mut self, path: &str, site: Option<&str>, query: &Query) -> Result<Value, Failure> {
        self.call(Method::Get, path, site, query, None)
    }

    /// The answer to a `method` request of `path` for `site`, with `query`
    /// and a JSON `body`.
    ///
    /// # Errors
    ///
    /// As [`answer`], and [`Failure::Connector`] when the request fails.
    fn call(
        &mut self,
        method: Method,
        path: &str,
        site: Option<&str>,
        query: &Query,
        body: Option<&Value>,
    ) -> Result<Value, Failure> {
        let mut request = Request::new(method, url(&self.base, path, site, query))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        let response = self.transport.send(request)?;
        answer(&response)
    }

    /// The site token `given` names, else the `site_token` input, else the
    /// only site the key reaches.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] for a token that cannot be one, and
    /// [`Failure::Api`] when the key reaches no site or several (listing
    /// them).
    fn site(&mut self, given: Option<&str>) -> Result<String, Failure> {
        if let Some(token) = given {
            return site_token(token, "siteToken");
        }
        if let Some(token) = self.default_site.clone() {
            return site_token(&token, "the site_token input");
        }
        let sites = self.get(
            "account/v1/sites",
            None,
            &query([("presenter", "flat".to_owned())]),
        )?;
        only_site(&sites)
    }
}

/// What GoSquared answered: its JSON (null for an empty body), or the
/// refusal in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx, quoting GoSquared's message,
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

/// `token` as a site token: letters, digits and hyphens (`GSN-106863-S`).
///
/// # Errors
///
/// [`Failure::Connector`] for anything else; `field` names where it came
/// from.
fn site_token(token: &str, field: &str) -> Result<String, Failure> {
    let token = token.trim();
    if token.is_empty()
        || !token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(invalid(format!(
            "{field} {token:?} is not a GoSquared site token such as GSN-106863-S \
             (listSites lists them)"
        )));
    }
    Ok(token.to_owned())
}

/// The token of the one site in `sites` (`account/v1/sites`, flat).
///
/// # Errors
///
/// [`Failure::Api`] when there is none or several (listing them), and
/// [`Failure::Connector`] when the one site has no token.
fn only_site(sites: &Value) -> Result<String, Failure> {
    let sites = items(sites);
    match sites.as_slice() {
        [site] => site["site_token"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| upstream("a site without a site_token")),
        [] => Err(api_error(
            "this API key reaches no GoSquared project: add one, or ask its owner to share it",
        )),
        several => {
            let choices = several
                .iter()
                .take(MAX_CHOICES)
                .map(|site| format!("{} ({})", text(&site["site_token"]), text(&site["name"])))
                .collect::<Vec<_>>()
                .join(", ");
            let more = if several.len() > MAX_CHOICES {
                ", …"
            } else {
                ""
            };
            Err(api_error(format!(
                "name the project with siteToken (or set the site_token input): \
                 {choices}{more} (listSites lists them)"
            )))
        }
    }
}

/// The list in an answer: the answer itself when it is a list, else its
/// first list under `list`, `people`, `chats`, `messages` or `results`.
fn items(value: &Value) -> Vec<Value> {
    if let Value::Array(items) = value {
        return items.clone();
    }
    ["list", "people", "chats", "messages", "results"]
        .iter()
        .find_map(|key| value.get(key).and_then(Value::as_array))
        .cloned()
        .unwrap_or_default()
}

/// The list in an answer as [`items`] finds it, else the answer itself.
fn listish(value: &Value) -> Value {
    let list = items(value);
    if list.is_empty() && !value.is_array() && value.get("list").is_none() {
        compact(value.clone())
    } else {
        Value::Array(list.into_iter().map(compact).collect())
    }
}

/// How many items an answer says there are (`cardinality`, `total` or
/// `count`).
fn total(value: &Value) -> Option<u64> {
    ["cardinality", "total", "count"]
        .iter()
        .find_map(|key| value.get(key).and_then(Value::as_u64))
}

/// The offset of the next page, when there may be one.
fn next_offset(offset: u32, limit: u32, got: usize, total: Option<u64>) -> Option<u64> {
    let next = u64::from(offset) + u64::try_from(got).unwrap_or(u64::MAX);
    match total {
        Some(total) => (next < total).then_some(next),
        None => (got >= usize::try_from(limit).unwrap_or(usize::MAX)).then_some(next),
    }
}

/// The answers of a combined request (`now/v3/a,b`), by function: a
/// request of one function answers unwrapped.
fn sections(body: Value, names: &[&str]) -> Map<String, Value> {
    if let [name] = names {
        return Map::from_iter([((*name).to_owned(), body)]);
    }
    names
        .iter()
        .map(|name| {
            (
                (*name).to_owned(),
                body.get(*name).cloned().unwrap_or_default(),
            )
        })
        .collect()
}

/// The URL parts GoSquared spells out beside a page's `href`.
const URL_PARTS: [&str; 10] = [
    "protocol", "slashes", "auth", "host", "port", "hostname", "hash", "search", "query",
    "pathname",
];

/// `value` without nulls, and with a page's URL parts left to its `href`.
fn compact(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let page = map.contains_key("href") && map.contains_key("slashes");
            Value::Object(
                map.into_iter()
                    .filter(|(key, value)| {
                        !value.is_null() && (!page || !URL_PARTS.contains(&key.as_str()))
                    })
                    .map(|(key, value)| (key, compact(value)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.into_iter().map(compact).collect()),
        other => other,
    }
}

/// `value` as text: a string as it is, anything else as JSON.
fn text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// A date as GoSquared takes it: `YYYY-MM-DD`, `today`, `yesterday` or
/// `NdaysAgo` (days counted in UTC from `today`), or an ISO 8601 date-time
/// kept as given.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else: GoSquared would answer an
/// empty report; `field` names the input.
fn day(field: &str, given: &str, today: i64) -> Result<String, Failure> {
    let given = given.trim();
    if let Some(day) = relative_day(given, today) {
        return Ok(format_day(day));
    }
    if given.contains('T') && parse_time(given).is_some() {
        return Ok(given.to_owned());
    }
    Err(invalid(format!(
        "{field} {given:?} is not a date: give YYYY-MM-DD, today, yesterday, NdaysAgo or an \
         ISO 8601 date-time such as 2026-12-01T09:00:00Z"
    )))
}

/// The `from` and `to` query parameters that are given.
///
/// # Errors
///
/// As [`day`].
fn range(from: Option<&str>, to: Option<&str>, today: i64) -> Result<Query, Failure> {
    let mut out = Query::new();
    if let Some(from) = from {
        out.push(("from".to_owned(), day("from", from, today)?));
    }
    if let Some(to) = to {
        out.push(("to".to_owned(), day("to", to, today)?));
    }
    Ok(out)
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
