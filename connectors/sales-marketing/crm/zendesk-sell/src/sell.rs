// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Sending a request and reading Sell's answer.
//!
//! Sell wraps one resource as `{"data": {…}, "meta": {"type"}}` and a list
//! as `{"items": [{"data", "meta"}], "meta": {"count", "links"}}`, where
//! `links.next_page` is there while more pages follow. Its errors are
//! `{"errors": [{"error": {"code", "message", "details", "field"}}],
//! "meta": {"http_status", "logref"}}`; the kit's refusal reader would
//! find no message there, so this reader names each error and its field.

use std::fmt::Write as _;

use mesher_connectors_kit::{Failure, MAX_ERROR_CHARS, Transport, cut, encode};
use mesher_sdk::http::{Request, Response};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::PROVIDER;

/// The most records Sell gives in one page of a list.
pub const MAX_PER_PAGE: u32 = 100;

/// Sends `request` and returns its 2xx answer.
///
/// # Errors
///
/// [`Failure::Api`] saying what Sell answered outside 2xx, and
/// [`Failure::Connector`] when the request cannot be sent.
pub fn answer(transport: &mut impl Transport, request: Request) -> Result<Response, Failure> {
    let response = transport.send(request)?;
    if (200..300).contains(&response.status) {
        Ok(response)
    } else {
        Err(Failure::Api(ToolResponse::error(refusal(&response))))
    }
}

/// Sends `request` and returns the `data` of the one resource it answers.
///
/// # Errors
///
/// As [`answer`], and [`Failure::Connector`] when the answer has no
/// `data` object.
pub fn one(transport: &mut impl Transport, request: Request) -> Result<Value, Failure> {
    #[derive(Deserialize)]
    struct One {
        data: Map<String, Value>,
    }
    let one: One = decode(&answer(transport, request)?)?;
    Ok(Value::Object(one.data))
}

/// One page of a list.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// The `data` of each item, in the order Sell gave them.
    pub items: Vec<Value>,
    /// Whether Sell links a next page.
    pub more: bool,
}

/// Sends `request` and returns the page of the list it answers.
///
/// # Errors
///
/// As [`answer`], and [`Failure::Connector`] when the answer is not a
/// list.
pub fn list(transport: &mut impl Transport, request: Request) -> Result<Page, Failure> {
    #[derive(Deserialize)]
    struct Item {
        data: Value,
    }
    #[derive(Deserialize)]
    struct List {
        items: Vec<Item>,
        #[serde(default)]
        meta: Value,
    }
    let list: List = decode(&answer(transport, request)?)?;
    Ok(Page {
        items: list.items.into_iter().map(|item| item.data).collect(),
        more: list
            .meta
            .pointer("/links/next_page")
            .is_some_and(|next| !next.is_null()),
    })
}

/// The JSON body of `response`.
fn decode<T: for<'de> Deserialize<'de>>(response: &Response) -> Result<T, Failure> {
    serde_json::from_slice(&response.body).map_err(|err| {
        Failure::Connector(ConnectorError::Upstream(format!(
            "{PROVIDER} sent an answer that could not be read: {err}"
        )))
    })
}

/// What Sell's refusal says: its status and each error with its field.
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
            " (the access token is missing, wrong or revoked: create a personal access token \
             in Sell under Settings > Integrations > OAuth > Access Tokens and log in again)",
        ),
        429 => text.push_str(" (rate limited: Sell allows 10 requests a second per token)"),
        _ => {}
    }
    text
}

/// Each `{"error": {"code", "message", "details", "field"}}` of an error
/// body, as `field: message — details (code)`, joined by `; `.
fn describe(value: &Value) -> String {
    let Some(errors) = value.get("errors").and_then(Value::as_array) else {
        return value.to_string();
    };
    let text = |error: &Value, key: &str| {
        error
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    errors
        .iter()
        .map(|item| {
            let error = item.get("error").unwrap_or(item);
            let mut line = text(error, "message");
            let details = text(error, "details");
            if !details.is_empty() && details != line {
                if line.is_empty() {
                    line = details;
                } else {
                    let _ = write!(line, " — {details}");
                }
            }
            let field = text(error, "field");
            let field = field.trim_start_matches("/data/").replace('/', ".");
            if !field.is_empty() {
                line = format!("{field}: {line}");
            }
            let code = text(error, "code");
            if !code.is_empty() {
                let _ = write!(line, " ({code})");
            }
            line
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

/// A query string built in order, keys and values percent-encoded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query(Vec<(String, String)>);

impl Query {
    /// An empty query.
    pub fn new() -> Self {
        Self::default()
    }

    /// The query with `key=value` added.
    #[must_use]
    #[expect(
        clippy::needless_pass_by_value,
        reason = "callers pass numbers, booleans and strings as they come"
    )]
    pub fn with(mut self, key: &str, value: impl ToString) -> Self {
        self.0.push((key.to_owned(), value.to_string()));
        self
    }

    /// The query with `key=value` added when `value` is set.
    #[must_use]
    pub fn maybe(self, key: &str, value: Option<impl ToString>) -> Self {
        match value {
            Some(value) => self.with(key, value),
            None => self,
        }
    }

    /// `path` with this query.
    pub fn on(&self, path: &str) -> String {
        let mut out = path.to_owned();
        for (n, (key, value)) in self.0.iter().enumerate() {
            let separator = if n == 0 { '?' } else { '&' };
            let _ = write!(out, "{separator}{}={}", encode(key), encode(value));
        }
        out
    }
}

/// A record kind the CRM keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A lead: someone not yet qualified.
    Lead,
    /// A contact: a person or an organization.
    Contact,
    /// A deal with a contact, in a pipeline stage.
    Deal,
}

impl Kind {
    /// The `resource_type` Sell names it by, and the `meta.type` of a body.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Lead => "lead",
            Self::Contact => "contact",
            Self::Deal => "deal",
        }
    }

    /// Its collection's path.
    pub const fn path(self) -> &'static str {
        match self {
            Self::Lead => "/leads",
            Self::Contact => "/contacts",
            Self::Deal => "/deals",
        }
    }
}

/// `value` as a query value: a string as it is, a number or a boolean as
/// JSON writes it; `None` for anything else.
pub fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        _ => None,
    }
}

/// The id of a Sell resource, `0` when it has none.
pub fn id_of(value: &Value) -> u64 {
    value.get("id").and_then(Value::as_u64).unwrap_or_default()
}

/// The string `key` of a resource, empty when it has none.
pub fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// A page number and size checked against Sell's limits: page from 1,
/// 1 to 100 per page (25 by default).
///
/// # Errors
///
/// [`Failure::Connector`] when either is out of range.
pub fn paging(page: Option<u32>, per_page: Option<u32>) -> Result<(u32, u32), Failure> {
    let page = page.unwrap_or(1);
    let per_page = per_page.unwrap_or(25);
    if page == 0 {
        return Err(invalid("page counts from 1"));
    }
    if per_page == 0 || per_page > MAX_PER_PAGE {
        return Err(invalid(format!("perPage must be 1 to {MAX_PER_PAGE}")));
    }
    Ok((page, per_page))
}
