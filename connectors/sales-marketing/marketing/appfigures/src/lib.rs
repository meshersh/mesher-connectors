// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Appfigures through its REST API at `https://api.appfigures.com/v2`: the
//! account and the apps it tracks, sales, revenue, subscription, ad,
//! payment, usage, estimate and rating reports, reviews and replies to
//! them, category and keyword ranks, top charts, featured placements, app
//! search and annotation events.
//!
//! The host adds the user's Personal Access Token as an
//! `Authorization: Bearer` header after a request leaves the component, so
//! this code never sees it. Appfigures asks every request to name the app in
//! its `User-Agent`.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::{DAY, format_day, relative_day};
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode,
    finish, refusal,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::{Map, Value};

mod account;
mod reports;
mod reviews;
mod store;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.appfigures.com/v2";

/// The `User-Agent` every request carries: Appfigures asks for the app's
/// name in it.
pub const USER_AGENT: &str = concat!(
    "mesher-appfigures/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Appfigures";

/// The most choices an error lists.
const MAX_CHOICES: usize = 20;

/// The connector.
#[derive(Debug)]
pub struct Appfigures;

impl Connector for Appfigures {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Appfigures);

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
    GetAccount,
    ListProducts,
    FindProducts,
    UpdateProduct,
    GetReport,
    ListReviews,
    ReplyToReview,
    GetRanks,
    GetTopCharts,
    GetKeywordRanks,
    GetFeatured,
    ManageEvents,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "getAccount" => Ok(Self::GetAccount),
            "listProducts" => Ok(Self::ListProducts),
            "findProducts" => Ok(Self::FindProducts),
            "updateProduct" => Ok(Self::UpdateProduct),
            "getReport" => Ok(Self::GetReport),
            "listReviews" => Ok(Self::ListReviews),
            "replyToReview" => Ok(Self::ReplyToReview),
            "getRanks" => Ok(Self::GetRanks),
            "getTopCharts" => Ok(Self::GetTopCharts),
            "getKeywordRanks" => Ok(Self::GetKeywordRanks),
            "getFeatured" => Ok(Self::GetFeatured),
            "manageEvents" => Ok(Self::ManageEvents),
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
    };
    let today = now.div_euclid(DAY);
    match tool {
        Tool::GetAccount => account::get_account(&mut client, &request.json()?),
        Tool::ListProducts => account::list_products(&mut client, &request.json()?),
        Tool::FindProducts => account::find_products(&mut client, &request.json()?),
        Tool::UpdateProduct => account::update_product(&mut client, &request.json()?),
        Tool::ManageEvents => account::manage_events(&mut client, &request.json()?, today),
        Tool::GetReport => reports::get_report(&mut client, &request.json()?, today),
        Tool::ListReviews => reviews::list_reviews(&mut client, &request.json()?, today),
        Tool::ReplyToReview => reviews::reply_to_review(&mut client, &request.json()?),
        Tool::GetRanks => store::get_ranks(&mut client, &request.json()?, today),
        Tool::GetTopCharts => store::get_top_charts(&mut client, &request.json()?),
        Tool::GetKeywordRanks => store::get_keyword_ranks(&mut client, &request.json()?, today),
        Tool::GetFeatured => store::get_featured(&mut client, &request.json()?, today),
    }
}

/// A request's query parameters, in order.
type Query = Vec<(String, String)>;

/// Adds `key=value` to `query`.
fn push(query: &mut Query, key: &str, value: impl Into<String>) {
    query.push((key.to_owned(), value.into()));
}

/// The address of `path` under `base`, with `query`, each value
/// percent-encoded.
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
            .map(|(_, value)| value)
    }

    /// The answer to a GET of `path`, or Appfigures' refusal of it as text:
    /// a part of an answer that may be refused while the rest is not.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    fn try_get(&mut self, path: &str) -> Result<Result<Value, String>, Failure> {
        let response = self
            .transport
            .send(self.request(Method::Get, path, &Query::new()))?;
        if (200..300).contains(&response.status) {
            answer(&response).map(Ok)
        } else {
            Ok(Err(refused(&response)))
        }
    }

    /// A `method` request of `path` with `query`, naming the app.
    fn request(&self, method: Method, path: &str, query: &Query) -> Request {
        Request::new(method, url(&self.base, path, query))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT)
    }

    /// The status of a `method` request of `path` with `query` and a JSON
    /// `body`, and its answer.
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
    ) -> Result<(u16, Value), Failure> {
        let mut request = self.request(method, path, query);
        if let Some(body) = body {
            request = request
                .header("content-type", "application/json")
                .body(body.to_string());
        }
        let response = self.transport.send(request)?;
        answer(&response).map(|value| (response.status, value))
    }
}

/// What Appfigures answered: its JSON (null for an empty body), or the
/// refusal in it.
///
/// # Errors
///
/// [`Failure::Api`] for a status outside 2xx, quoting Appfigures, and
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
            "an answer that is not JSON ({})",
            cut(start.trim(), 80)
        ))
    })
}

/// What a refusal says: Appfigures' `message` and its `additional` text
/// (`{"status": 403, "message": "No API Access", "additional": "The
/// authenticated account is locked…"}`); its `error` field is only a code
/// (`oauth_error`), so the kit's reading of it would hide the message.
fn refused(response: &Response) -> String {
    let body: Value = serde_json::from_slice(&response.body).unwrap_or_default();
    let Some(message) = body["message"].as_str().filter(|text| !text.is_empty()) else {
        return refusal(PROVIDER, response);
    };
    let mut text = message.to_owned();
    if let Some(more) = body["additional"].as_str().filter(|more| !more.is_empty()) {
        let _ = write!(text, ": {more}");
    }
    format!(
        "{PROVIDER} answered {}: {}",
        response.status,
        cut(&text, MAX_ERROR_CHARS)
    )
}

/// The items of an answer: a list as it is, the `results` of a paged
/// answer, else the values of an object keyed by id.
fn entries(value: &Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items.clone(),
        Value::Object(map) => match map.get("results") {
            Some(Value::Array(items)) => items.clone(),
            _ => map
                .values()
                .filter(|item| item.is_object())
                .cloned()
                .collect(),
        },
        _ => Vec::new(),
    }
}

/// The list `value` is, else none.
fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The fields of `value` that `fields` names, renamed: `(theirs, ours)`,
/// leaving out nulls.
fn pick(value: &Value, fields: &[(&str, &str)]) -> Map<String, Value> {
    fields
        .iter()
        .filter_map(|(theirs, ours)| {
            value
                .get(*theirs)
                .filter(|field| !field.is_null())
                .map(|field| ((*ours).to_owned(), field.clone()))
        })
        .collect()
}

/// A number Appfigures may send as text (`"5.00"`) as a JSON number, and
/// anything else as it is.
fn number(value: &Value) -> Value {
    value
        .as_str()
        .and_then(|text| text.parse::<f64>().ok())
        .and_then(serde_json::Number::from_f64)
        .map_or_else(|| value.clone(), Value::Number)
}

/// The fields agents read about a product (an app or an in-app purchase).
const PRODUCT_FIELDS: [(&str, &str); 14] = [
    ("id", "productId"),
    ("name", "name"),
    ("developer", "developer"),
    ("store", "store"),
    ("type", "type"),
    ("vendor_identifier", "storeId"),
    ("version", "version"),
    ("release_date", "releaseDate"),
    ("updated_date", "updatedDate"),
    ("devices", "devices"),
    ("price", "price"),
    ("icon", "icon"),
    ("parent_id", "parentId"),
    ("features", "features"),
];

/// A product as agents read it: its identity, and for one of the account's
/// own whether it is tracked (`active`), hidden and owned or shared.
fn product(value: &Value) -> Map<String, Value> {
    let mut out = pick(value, &PRODUCT_FIELDS);
    if let Some(children) = value["children"].as_array() {
        out.insert("inAppCount".to_owned(), children.len().into());
    }
    out.extend(pick(
        &value["source"],
        &[
            ("active", "active"),
            ("hidden", "hidden"),
            ("type", "ownership"),
            ("external_account_id", "storeAccountId"),
        ],
    ));
    out
}

/// The fields agents read about a store category.
const CATEGORY_FIELDS: [(&str, &str); 6] = [
    ("id", "categoryId"),
    ("name", "name"),
    ("store", "store"),
    ("device", "device"),
    ("subtype", "subtype"),
    ("parent_id", "parentId"),
];

/// A day as Appfigures takes it in a path: `YYYY-MM-DD`, `today`,
/// `yesterday`, `NdaysAgo` or `-N` (days counted in UTC from `today`).
///
/// # Errors
///
/// [`Failure::Connector`] for anything else; `field` names the input.
fn day(field: &str, given: &str, today: i64) -> Result<String, Failure> {
    day_number(field, given, today).map(format_day)
}

/// The day `given` names, in days since the epoch.
///
/// # Errors
///
/// As [`day`].
fn day_number(field: &str, given: &str, today: i64) -> Result<i64, Failure> {
    let given = given.trim();
    if let Some(day) = relative_day(given, today) {
        return Ok(day);
    }
    if let Some(back) = given.strip_prefix('-')
        && !back.is_empty()
        && back.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(back) = back.parse::<i64>()
    {
        return Ok(today - back);
    }
    Err(invalid(format!(
        "{field} {given:?} is not a day: give YYYY-MM-DD, today, yesterday, NdaysAgo or -N \
         (N days ago)"
    )))
}

/// A date as Appfigures' query parameters take it: a day as [`day`] reads
/// it, or Appfigures' own offset in weeks, months or years (`w` last week,
/// `-2w`, `-1m`, `-1y`), kept for Appfigures to count.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else; `field` names the input.
fn report_day(field: &str, given: &str, today: i64) -> Result<String, Failure> {
    let trimmed = given.trim();
    let digits = trimmed.strip_prefix('-').unwrap_or(trimmed);
    let unit = digits.trim_end_matches(['w', 'm', 'y']);
    if digits.len() == unit.len() + 1 && unit.bytes().all(|byte| byte.is_ascii_digit()) {
        return Ok(trimmed.to_owned());
    }
    day(field, given, today).map_err(|_| {
        invalid(format!(
            "{field} {trimmed:?} is not a date: give YYYY-MM-DD, today, yesterday, NdaysAgo, \
             -N (N days ago) or an offset such as -2w, -1m or -1y"
        ))
    })
}

/// `codes` as upper-case two-letter country codes, joined by `separator`.
///
/// # Errors
///
/// [`Failure::Connector`] for a code that is not two letters.
fn countries(codes: &[String], separator: &str) -> Result<String, Failure> {
    codes
        .iter()
        .map(|code| country(code))
        .collect::<Result<Vec<_>, _>>()
        .map(|codes| codes.join(separator))
}

/// `code` as an upper-case two-letter country code.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not two letters.
fn country(code: &str) -> Result<String, Failure> {
    let code = code.trim();
    if code.len() == 2 && code.bytes().all(|byte| byte.is_ascii_alphabetic()) {
        Ok(code.to_ascii_uppercase())
    } else {
        Err(invalid(format!(
            "country {code:?} is not a two-letter ISO code such as US or GB"
        )))
    }
}

/// `ids` joined by `separator`.
fn joined(ids: &[u64], separator: &str) -> String {
    ids.iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(separator)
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

/// `items`, at most [`MAX_CHOICES`] of them, joined, with an ellipsis when
/// there are more.
fn choices(items: &[String]) -> String {
    let mut out = items
        .iter()
        .take(MAX_CHOICES)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > MAX_CHOICES {
        out.push_str(", …");
    }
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
