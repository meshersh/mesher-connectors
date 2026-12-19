// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Sending a request and reading Zendesk QA's answer, and what the tools
//! share: ids, date windows and following pages.
//!
//! The Export API is a gRPC-Gateway service: its `int64` fields (ids,
//! counts) come as JSON strings and its errors as `{"code", "message",
//! "details"}`. The Import API answers `null`, `{"data": …}` or `{"error":
//! "…"}`, and sometimes plain text. Lists page with `page` (from 1) and
//! `pageSize`, and say `pagination: {page, pageSize, total}`; the `AutoQA`
//! exports follow `nextCursor` instead.

use std::fmt;

use mesher_connectors_kit::{Failure, Transport, refusal, with_query};
use mesher_sdk::http::{Request, Response};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{Api, PROVIDER};

/// The records asked for in one page of a list.
pub const PAGE_SIZE: u64 = 100;

/// The most requests one call sends, so a call over a large account ends
/// in time; what is left is reported as `truncated`.
pub const MAX_REQUESTS: u32 = 60;

/// The longest date window the exports take, in days.
pub const MAX_WINDOW_DAYS: i64 = 366;

/// Sends `request` and returns its 2xx answer.
///
/// # Errors
///
/// [`Failure::Api`] quoting what Zendesk QA answered outside 2xx, and
/// [`Failure::Connector`] when the request cannot be sent.
pub fn answer(transport: &mut impl Transport, request: Request) -> Result<Response, Failure> {
    let response = transport.send(request)?;
    if (200..300).contains(&response.status) {
        Ok(response)
    } else {
        Err(Failure::Api(ToolResponse::error(refused(&response))))
    }
}

/// Sends `request` and returns its JSON answer (`null` for an empty one).
///
/// # Errors
///
/// As [`answer`], and [`Failure::Connector`] when the answer is not JSON.
pub fn fetch(transport: &mut impl Transport, request: Request) -> Result<Value, Failure> {
    let response = answer(transport, request)?;
    decode(&response)
}

/// The JSON body of `response`, `null` when it is empty.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not JSON.
pub fn decode(response: &Response) -> Result<Value, Failure> {
    if response.body.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&response.body).map_err(|err| unreadable(&err))
}

/// The error of an answer that is not what the API documents.
pub fn unreadable(why: &dyn fmt::Display) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!(
        "{PROVIDER} sent an answer that could not be read: {why}"
    )))
}

/// What Zendesk QA's refusal says, with what to do about a bad token or the
/// rate limit.
pub fn refused(response: &Response) -> String {
    let mut text = refusal(PROVIDER, response);
    match response.status {
        401 => text.push_str(
            " (the API token or the subdomain is wrong: in Zendesk QA open Settings > \
             Connections, copy the API token of your custom integration, and run mesher \
             zendesk-qa auth login again with the subdomain of acme.zendesk.com)",
        ),
        429 => text.push_str(" (rate limited: Zendesk QA allows 1,500 requests a minute per IP)"),
        _ => {}
    }
    text
}

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A lookup that found nothing: a tool error the model can act on.
pub fn not_found(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// An id Zendesk QA gives as a string of digits; taken as a string or a
/// number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Id(pub String);

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(IdVisitor)
    }
}

/// Reads an [`Id`].
struct IdVisitor;

impl Visitor<'_> for IdVisitor {
    type Value = Id;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("an id: digits, as a string or a number")
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Id, E> {
        Ok(Id(value.to_string()))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Id, E> {
        let value = value.trim();
        if !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit()) {
            Ok(Id(value.to_owned()))
        } else {
            Err(E::invalid_value(de::Unexpected::Str(value), &self))
        }
    }
}

/// A date window as the exports take it: RFC 3339 timestamps.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Window {
    /// The inclusive start.
    pub from: Option<String>,
    /// The inclusive end; the API takes now when it is unset.
    pub to: Option<String>,
}

impl Window {
    /// The window from `from` to `to`, each an RFC 3339 timestamp or a
    /// date (`2026-12-01`: from its start, to its end).
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when either is not a date or timestamp, the
    /// end is before the start, or the window is longer than
    /// [`MAX_WINDOW_DAYS`].
    pub fn new(from: Option<&str>, to: Option<&str>) -> Result<Self, Failure> {
        let from = from
            .map(|text| timestamp("fromDate", text, false))
            .transpose()?;
        let to = to.map(|text| timestamp("toDate", text, true)).transpose()?;
        if let (Some((_, start)), Some((_, end))) = (&from, &to) {
            if end < start {
                return Err(invalid("toDate is before fromDate"));
            }
            if end - start > MAX_WINDOW_DAYS {
                return Err(invalid(format!(
                    "the window from fromDate to toDate is longer than {MAX_WINDOW_DAYS} days, \
                     the most Zendesk QA exports at once: split it"
                )));
            }
        }
        Ok(Self {
            from: from.map(|(text, _)| text),
            to: to.map(|(text, _)| text),
        })
    }

    /// The window's query pairs.
    pub fn pairs(&self) -> [(&'static str, Option<String>); 2] {
        [("fromDate", self.from.clone()), ("toDate", self.to.clone())]
    }
}

/// `text` as an RFC 3339 timestamp, a date becoming its first (or with
/// `end`, last) second in UTC, with the day it falls on.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when `text` is neither.
pub fn timestamp(field: &str, text: &str, end: bool) -> Result<(String, i64), Failure> {
    let text = text.trim();
    let wrong = || {
        invalid(format!(
            "{field} {text:?} is not a date (2026-12-01) or an RFC 3339 timestamp \
             (2026-12-01T09:00:00Z)"
        ))
    };
    let day = text.get(..10).and_then(date).ok_or_else(wrong)?;
    match text.get(10..) {
        Some("") => {
            let time = if end { "T23:59:59Z" } else { "T00:00:00Z" };
            Ok((format!("{text}{time}"), day))
        }
        Some(rest) if time(rest) => Ok((text.to_owned(), day)),
        _ => Err(wrong()),
    }
}

/// The day number of `YYYY-MM-DD`, if it is a real date.
fn date(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if !text.is_ascii() || bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = digits(&text[..4])?;
    let month = digits(&text[5..7])?;
    let day = digits(&text[8..])?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return None,
    };
    if day == 0 || day > days_in_month {
        return None;
    }
    // Days from the civil date (Howard Hinnant's algorithm); the year is
    // at least 0, so plain division is floor division.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let shifted = (month + 9) % 12;
    let of_year = (153 * shifted + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    Some(era * 146_097 + of_cycle - 719_468)
}

/// Whether `rest` is `THH:MM:SS`, an optional fraction, and `Z` or an
/// offset `±HH:MM`.
fn time(rest: &str) -> bool {
    let Some(rest) = rest.strip_prefix('T').filter(|rest| rest.is_ascii()) else {
        return false;
    };
    let Some((clock, zone)) = rest.split_at_checked(8) else {
        return false;
    };
    let clock_ok = clock.as_bytes()[2] == b':'
        && clock.as_bytes()[5] == b':'
        && digits(&clock[..2]).is_some_and(|hour| hour < 24)
        && digits(&clock[3..5]).is_some_and(|minute| minute < 60)
        && digits(&clock[6..]).is_some_and(|second| second < 61);
    let zone = match zone.strip_prefix('.') {
        Some(fraction) => {
            let end = fraction
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(fraction.len());
            if end == 0 {
                return false;
            }
            &fraction[end..]
        }
        None => zone,
    };
    let zone_ok = zone == "Z"
        || (zone.len() == 6
            && matches!(zone.as_bytes()[0], b'+' | b'-')
            && zone.as_bytes()[3] == b':'
            && digits(&zone[1..3]).is_some_and(|hour| hour < 24)
            && digits(&zone[4..]).is_some_and(|minute| minute < 60));
    clock_ok && zone_ok
}

/// `text` as a number, if it is only ASCII digits.
fn digits(text: &str) -> Option<i64> {
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        text.parse().ok()
    } else {
        None
    }
}

/// How many more requests one call may send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Budget(u32);

impl Default for Budget {
    fn default() -> Self {
        Self(MAX_REQUESTS)
    }
}

impl Budget {
    /// Takes one request from the budget, if any is left.
    pub fn take(&mut self) -> bool {
        if self.0 == 0 {
            false
        } else {
            self.0 -= 1;
            true
        }
    }
}

/// The items of a paged list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Collected {
    /// The items, at most the limit asked for.
    pub items: Vec<Value>,
    /// Whether the list goes on past them.
    pub more: bool,
}

/// One paged list: its path, query and the key of its items.
#[derive(Debug, Clone)]
pub struct Listing<'a> {
    /// The path under the API path.
    pub path: String,
    /// The query, without the page.
    pub query: Vec<(&'a str, Option<String>)>,
    /// The key of the items in each page.
    pub key: &'a str,
}

impl Listing<'_> {
    /// Follows the pages until the list ends, `limit` items are read or
    /// `budget` runs out.
    ///
    /// # Errors
    ///
    /// As [`fetch`], and [`Failure::Connector`] when a page has no list
    /// at `key`.
    pub fn collect(
        &self,
        api: &Api,
        transport: &mut impl Transport,
        limit: usize,
        budget: &mut Budget,
    ) -> Result<Collected, Failure> {
        let mut collected = Collected::default();
        let mut page = 1;
        loop {
            if !budget.take() {
                collected.more = true;
                break;
            }
            let mut query = self.query.clone();
            query.push(("page", Some(page.to_string())));
            query.push(("pageSize", Some(PAGE_SIZE.to_string())));
            let body = fetch(transport, api.get(&with_query(&self.path, query)))?;
            let items = list_at(&body, self.key)?;
            let read = items.len();
            collected.items.extend(items);
            if read == 0 || !more_pages(&body, page) {
                break;
            }
            if collected.items.len() >= limit {
                collected.more = true;
                break;
            }
            page += 1;
        }
        if collected.items.len() > limit {
            collected.items.truncate(limit);
            collected.more = true;
        }
        Ok(collected)
    }
}

/// The list at `key` of `body`, empty when the key is missing or null.
///
/// # Errors
///
/// [`Failure::Connector`] when the key holds something else.
pub fn list_at(body: &Value, key: &str) -> Result<Vec<Value>, Failure> {
    match body.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => Ok(items.clone()),
        Some(_) => Err(unreadable(&format_args!("{key} is not a list"))),
    }
}

/// Whether `body`'s `pagination` says pages follow `page`.
fn more_pages(body: &Value, page: u64) -> bool {
    let pagination = body.get("pagination");
    let field = |key: &str| pagination.and_then(|p| p.get(key)).and_then(number);
    let Some(total) = field("total") else {
        return false;
    };
    let size = field("pageSize").filter(|size| *size > 0.0);
    #[expect(
        clippy::cast_precision_loss,
        reason = "page numbers and sizes are far below 2^52"
    )]
    let seen = page as f64 * size.unwrap_or(PAGE_SIZE as f64);
    seen < total
}

/// A number the API gave as a JSON number or, as `int64`, a string.
pub fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// The list at `key` of `value`, empty when there is none.
pub fn items<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
}

/// The string at `key`, empty when there is none.
pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The object of `value` with only `keys` that it has, in that order.
pub fn pick(value: &Value, keys: &[&str]) -> Value {
    let mut out = Map::new();
    for key in keys {
        if let Some(found) = value.get(*key) {
            out.insert((*key).to_owned(), found.clone());
        }
    }
    Value::Object(out)
}

/// `value` rounded to two decimals.
pub fn round(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// How many items a list tool returns: `limit`, 1 to `max`, else `fallback`.
///
/// # Errors
///
/// [`Failure::Connector`] when `limit` is out of range.
pub fn limit_of(limit: Option<usize>, fallback: usize, max: usize) -> Result<usize, Failure> {
    match limit {
        None => Ok(fallback),
        Some(limit) if (1..=max).contains(&limit) => Ok(limit),
        Some(_) => Err(invalid(format!("limit must be 1 to {max}"))),
    }
}

/// A workspace a call works over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// Its id.
    pub id: String,
    /// Its name, when it was listed.
    pub name: Option<String>,
}

/// Every workspace of the account, as Zendesk QA lists them.
///
/// # Errors
///
/// As [`fetch`].
pub fn workspaces(api: &Api, transport: &mut impl Transport) -> Result<Vec<Workspace>, Failure> {
    let body = fetch(transport, api.get("/export/workspaces"))?;
    Ok(list_at(&body, "workspaces")?
        .iter()
        .map(|workspace| Workspace {
            id: id_text(workspace.get("id")),
            name: Some(text(workspace, "name").to_owned()),
        })
        .collect())
}

/// The workspace `id` names, or every workspace when it names none.
///
/// # Errors
///
/// As [`workspaces`].
pub fn scope(
    api: &Api,
    transport: &mut impl Transport,
    id: Option<&Id>,
    budget: &mut Budget,
) -> Result<Vec<Workspace>, Failure> {
    if let Some(Id(id)) = id {
        return Ok(vec![Workspace {
            id: id.clone(),
            name: None,
        }]);
    }
    budget.take();
    workspaces(api, transport)
}

/// An id as text, whether the API sent a string or a number.
pub fn id_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

/// The note of a list cut short.
pub fn cut_note(limit: usize) -> String {
    format!(
        "more matched than returned (limit {limit}, or {MAX_REQUESTS} requests per call): \
         narrow the dates, name a workspace or raise limit"
    )
}
