// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Requests and answers every tool shares: sending them while counting the
//! quota units they cost, and copying fields out of an answer.
//!
//! Both APIs refuse with Google's error body
//! (`{"error": {"code", "message", "errors": [{"reason"}], "status"}}`):
//! tool errors quote its message, as the kit does.

use mesher_connectors_kit::{Failure, Transport, fetch, refusal, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde_json::{Map, Value};

use crate::{Api, PROVIDER, request};

/// What a Data API read costs, in quota units.
pub const READ: u64 = 1;

/// What a Data API write (insert, update, delete, moderation) costs.
pub const WRITE: u64 = 50;

/// Sends the tools' requests and counts the Data API quota units they
/// spend.
pub struct Client<'a, T: Transport> {
    pub api: &'a Api,
    transport: &'a mut T,
    /// The Data API units spent so far.
    pub units: u64,
}

impl<'a, T: Transport> Client<'a, T> {
    pub fn new(api: &'a Api, transport: &'a mut T) -> Self {
        Self {
            api,
            transport,
            units: 0,
        }
    }

    /// A Data API read of `resource` with the `query` pairs that have a
    /// value (1 unit); a refusal stops the tool.
    pub fn read<'q>(
        &mut self,
        resource: &str,
        query: impl IntoIterator<Item = (&'q str, Option<String>)>,
    ) -> Result<Value, Failure> {
        self.units += READ;
        let url = with_query(&self.api.data(resource), query);
        fetch(self.transport, PROVIDER, request(Method::Get, url, None))
    }

    /// A Data API read, or what a refusal says, for a tool that reports
    /// each change on its own.
    pub fn try_read<'q>(
        &mut self,
        resource: &str,
        query: impl IntoIterator<Item = (&'q str, Option<String>)>,
    ) -> Result<Result<Value, String>, Failure> {
        match self.read(resource, query) {
            Ok(value) => Ok(Ok(value)),
            Err(Failure::Api(refusal)) => Ok(Err(text_of(&refusal))),
            Err(other) => Err(other),
        }
    }

    /// A Data API write (50 units): its answer (`null` when it has no
    /// body, as deletes and moderation answer), or what a refusal says.
    pub fn write<'q>(
        &mut self,
        method: Method,
        resource: &str,
        query: impl IntoIterator<Item = (&'q str, Option<String>)>,
        body: Option<&Value>,
    ) -> Result<Result<Value, String>, Failure> {
        self.units += WRITE;
        let url = with_query(&self.api.data(resource), query);
        let response = self.transport.send(request(method, url, body))?;
        if !(200..300).contains(&response.status) {
            return Ok(Err(refusal(PROVIDER, &response)));
        }
        Ok(Ok(
            serde_json::from_slice(&response.body).unwrap_or(Value::Null)
        ))
    }

    /// An Analytics API report for the `query` pairs (its own quota, so no
    /// Data API units); a refusal stops the tool.
    pub fn report<'q>(
        &mut self,
        query: impl IntoIterator<Item = (&'q str, Option<String>)>,
    ) -> Result<Value, Failure> {
        let url = with_query(&self.api.reports(), query);
        fetch(self.transport, PROVIDER, request(Method::Get, url, None))
    }
}

/// The text of a tool error.
pub fn text_of(response: &ToolResponse) -> String {
    let blocks: Value = serde_json::from_str(&response.content).unwrap_or_default();
    blocks
        .pointer("/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The `items` of a list answer.
pub fn items(value: &Value) -> &[Value] {
    value
        .get("items")
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
}

/// The string at `pointer`, or empty.
pub fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// An object of the fields of `value` at each `(name, pointer)` that it
/// has.
pub fn pick(value: &Value, fields: &[(&str, &str)]) -> Map<String, Value> {
    let mut out = Map::new();
    for (name, pointer) in fields {
        if let Some(found) = value.pointer(pointer) {
            out.insert((*name).to_owned(), found.clone());
        }
    }
    out
}

/// Each count at `(name, pointer)` that `value` has, as a number: the
/// Data API sends counts as int64 strings.
pub fn counts(out: &mut Map<String, Value>, value: &Value, fields: &[(&str, &str)]) {
    for (name, pointer) in fields {
        if let Some(found) = value.pointer(pointer) {
            let number = match found {
                Value::String(digits) => digits
                    .parse::<u64>()
                    .map_or_else(|_| found.clone(), Value::from),
                other => other.clone(),
            };
            out.insert((*name).to_owned(), number);
        }
    }
}

/// The URL of the largest thumbnail in `value.snippet.thumbnails`.
pub fn thumbnail(out: &mut Map<String, Value>, value: &Value) {
    let found = ["maxres", "standard", "high", "medium", "default"]
        .iter()
        .find_map(|size| {
            value
                .pointer(&format!("/snippet/thumbnails/{size}/url"))
                .and_then(Value::as_str)
        });
    if let Some(url) = found {
        out.insert("thumbnail".into(), Value::String(url.to_owned()));
    }
}

/// The page token of the next page, when there is one.
pub fn next_page(out: &mut Map<String, Value>, answer: &Value) {
    if let Some(token) = answer.get("nextPageToken").and_then(Value::as_str) {
        out.insert("nextPageToken".into(), Value::String(token.to_owned()));
    }
}
