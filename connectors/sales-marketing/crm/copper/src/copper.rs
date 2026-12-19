// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Sending a request and reading Copper's answer.
//!
//! Copper answers a record as a JSON object and a search as a JSON array,
//! with `X-PW-TOTAL` (an upper bound of the matches) on a search. Its
//! refusals come in three shapes: `{"error": "authentication error"}`,
//! `{"errors": [{"status", "title", "detail"}]}` and `{"success": false,
//! "status", "message"}`; this reader quotes whichever it gets.

use std::fmt::Write as _;

use mesher_connectors_kit::{Failure, MAX_ERROR_CHARS, Transport, cut};
use mesher_sdk::http::{Request, Response};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::PROVIDER;

/// The most records Copper gives in one page of a search.
pub const MAX_PAGE_SIZE: u32 = 200;

/// The most records a Copper search reaches, whatever the page.
pub const MAX_SEARCH_WINDOW: u64 = 100_000;

/// Sends `request` and returns its 2xx answer.
///
/// # Errors
///
/// [`Failure::Api`] saying what Copper answered outside 2xx, and
/// [`Failure::Connector`] when the request cannot be sent.
pub fn answer(transport: &mut impl Transport, request: Request) -> Result<Response, Failure> {
    let response = transport.send(request)?;
    if (200..300).contains(&response.status) {
        Ok(response)
    } else {
        Err(Failure::Api(ToolResponse::error(refusal(&response))))
    }
}

/// Sends `request` and decodes its 2xx answer.
///
/// # Errors
///
/// As [`answer`], and [`Failure::Connector`] when the answer is not the
/// JSON expected.
pub fn fetch<T: DeserializeOwned>(
    transport: &mut impl Transport,
    request: Request,
) -> Result<T, Failure> {
    decode(&answer(transport, request)?)
}

/// Sends `request` and returns the one record (a JSON object) it answers.
///
/// # Errors
///
/// As [`fetch`].
pub fn one(transport: &mut impl Transport, request: Request) -> Result<Value, Failure> {
    let record: Map<String, Value> = fetch(transport, request)?;
    Ok(Value::Object(record))
}

/// One page of a search.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// The records, in the order Copper gave them.
    pub records: Vec<Value>,
    /// `X-PW-TOTAL`: at most this many records match, when Copper says.
    pub total: Option<u64>,
}

/// Sends the search `request` and returns the page it answers.
///
/// # Errors
///
/// As [`fetch`], when the answer is not a JSON array.
pub fn search(transport: &mut impl Transport, request: Request) -> Result<Page, Failure> {
    let response = answer(transport, request)?;
    let total = response
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-pw-total"))
        .and_then(|(_, value)| value.trim().parse().ok());
    Ok(Page {
        records: decode(&response)?,
        total,
    })
}

/// The JSON body of `response`.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not the JSON expected.
pub fn decode<T: DeserializeOwned>(response: &Response) -> Result<T, Failure> {
    serde_json::from_slice(&response.body).map_err(|err| {
        Failure::Connector(ConnectorError::Upstream(format!(
            "{PROVIDER} sent an answer that could not be read: {err}"
        )))
    })
}

/// What Copper's refusal says: its status, its message, and what to do
/// about a refused key or the rate limit.
pub fn refusal(response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let detail = match serde_json::from_str::<Value>(&body) {
        Ok(value) => describe(&value),
        // An HTML page from the edge says nothing the status does not.
        Err(_) if body.trim_start().starts_with('<') => String::new(),
        Err(_) => body.trim().to_owned(),
    };
    let mut text = format!("{PROVIDER} answered {}", response.status);
    if !detail.is_empty() {
        let _ = write!(text, ": {}", cut(&detail, MAX_ERROR_CHARS));
    }
    match response.status {
        401 => text.push_str(
            " (the API key or its owner's email is wrong: generate a key in Copper under \
             System settings > API Keys and log in again with the email of the user who made it)",
        ),
        429 => text.push_str(" (rate limited: Copper allows 180 requests a minute)"),
        _ => {}
    }
    text
}

/// The message of an error body: `message`, a string `error`, or each of
/// `errors` as `title — detail`; else the body as it is.
fn describe(value: &Value) -> String {
    let text = |item: &Value, key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    if let Some(message) = value.get("message").and_then(Value::as_str) {
        return message.trim().to_owned();
    }
    if let Some(error) = value.get("error").and_then(Value::as_str) {
        return error.trim().to_owned();
    }
    let Some(errors) = value.get("errors").and_then(Value::as_array) else {
        return value.to_string();
    };
    errors
        .iter()
        .map(|error| {
            let title = text(error, "title");
            let detail = text(error, "detail");
            match (title.is_empty(), detail.is_empty()) {
                (_, true) => title,
                (true, false) => detail,
                (false, false) => format!("{title} — {detail}"),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A lookup that found nothing, or too much: a tool error the model can
/// act on, such as by naming the record by id.
pub fn not_found(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// A record kind Copper keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A contact person.
    Person,
    /// A company (an organization).
    Company,
    /// A lead: someone not yet qualified.
    Lead,
    /// An opportunity (a deal) in a pipeline stage.
    Opportunity,
    /// A to-do.
    Task,
    /// A project.
    Project,
}

impl Kind {
    /// Every kind, in the order the answers list them.
    pub const ALL: [Self; 6] = [
        Self::Person,
        Self::Company,
        Self::Lead,
        Self::Opportunity,
        Self::Task,
        Self::Project,
    ];

    /// The type Copper names it by, as in a `parent` or a related item.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Company => "company",
            Self::Lead => "lead",
            Self::Opportunity => "opportunity",
            Self::Task => "task",
            Self::Project => "project",
        }
    }

    /// Its collection's path.
    pub const fn path(self) -> &'static str {
        match self {
            Self::Person => "/people",
            Self::Company => "/companies",
            Self::Lead => "/leads",
            Self::Opportunity => "/opportunities",
            Self::Task => "/tasks",
            Self::Project => "/projects",
        }
    }

    /// The kind Copper names `name`, if any.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

/// A record Copper names by type and id, as an activity's parent or a
/// task's related resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Parent {
    /// The record's kind.
    #[serde(rename = "type")]
    pub kind: Kind,
    /// The record's id.
    pub id: u64,
}

/// The id of a Copper record, `0` when it has none.
pub fn id_of(value: &Value) -> u64 {
    value.get("id").and_then(Value::as_u64).unwrap_or_default()
}

/// The string `key` of a record, empty when it has none.
pub fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A page number and size checked against Copper's limits: page from 1,
/// 1 to 200 per page (20 by default), within the first 100,000 records.
///
/// # Errors
///
/// [`Failure::Connector`] when either is out of range.
pub fn paging(page: Option<u32>, page_size: Option<u32>) -> Result<(u32, u32), Failure> {
    let page = page.unwrap_or(1);
    let page_size = page_size.unwrap_or(20);
    if page == 0 {
        return Err(invalid("page counts from 1"));
    }
    if page_size == 0 || page_size > MAX_PAGE_SIZE {
        return Err(invalid(format!("pageSize must be 1 to {MAX_PAGE_SIZE}")));
    }
    if u64::from(page - 1) * u64::from(page_size) >= MAX_SEARCH_WINDOW {
        return Err(invalid(format!(
            "Copper searches reach only the first {MAX_SEARCH_WINDOW} records: narrow the filters"
        )));
    }
    Ok((page, page_size))
}

/// Whether a page of `count` records, page `page` of `page_size`, has
/// more after it: a full page, short of Copper's `total` when it gave one.
pub fn more_after(page: u32, page_size: u32, count: usize, total: Option<u64>) -> bool {
    let seen = u64::from(page) * u64::from(page_size);
    count >= page_size as usize && seen < MAX_SEARCH_WINDOW && total.is_none_or(|t| seen < t)
}

/// A name or an id given for a lookup: `"Sales"`, `213214` or `"213214"`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum NameOrId {
    /// An id.
    Id(u64),
    /// A name, or an id written as a string.
    Name(String),
}

impl NameOrId {
    /// Whether `item` (with `id` and `name`) is the one this names: the
    /// same id, or the same name ignoring case.
    pub fn matches(&self, item: &Value) -> bool {
        match self {
            Self::Id(id) => id_of(item) == *id,
            Self::Name(name) => {
                let name = name.trim();
                name.parse::<u64>().is_ok_and(|id| id_of(item) == id)
                    || str_of(item, "name").eq_ignore_ascii_case(name)
            }
        }
    }

    /// The id it is when it is one, else `None`.
    pub fn id(&self) -> Option<u64> {
        match self {
            Self::Id(id) => Some(*id),
            Self::Name(name) => name.trim().parse().ok(),
        }
    }

    /// As given, for an error message.
    pub fn shown(&self) -> String {
        match self {
            Self::Id(id) => id.to_string(),
            Self::Name(name) => name.clone(),
        }
    }
}

/// The one of `items` that `wanted` names, or a tool error listing what
/// there is, by `what` (such as `stage`).
///
/// # Errors
///
/// [`Failure::Api`] when none matches.
pub fn pick<'a>(items: &'a [Value], wanted: &NameOrId, what: &str) -> Result<&'a Value, Failure> {
    items
        .iter()
        .find(|item| wanted.matches(item))
        .ok_or_else(|| missing(items, wanted, what))
}

/// A tool error saying no `what` is named `wanted`, listing `items`.
pub fn missing(items: &[Value], wanted: &NameOrId, what: &str) -> Failure {
    let names = items
        .iter()
        .map(|item| format!("{} ({})", str_of(item, "name"), id_of(item)))
        .collect::<Vec<_>>()
        .join(", ");
    not_found(format!("no {what} {:?}; there is: {names}", wanted.shown()))
}
