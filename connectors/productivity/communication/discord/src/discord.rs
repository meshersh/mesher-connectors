// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Sending a request and reading Discord's answer.
//!
//! Discord's errors are `{"code", "message", "errors"}`, where `errors`
//! nests the field that is wrong down to its `_errors` list, and a 429 adds
//! `retry_after`. The kit's refusal reader would keep only `message`
//! ("Invalid Form Body"), so this reader names each field and its error.

use std::fmt::Write as _;

use mesher_connectors_kit::{Failure, MAX_ERROR_CHARS, Transport, cut};
use mesher_sdk::http::{Request, Response};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::PROVIDER;

/// Sends `request` and returns its 2xx answer.
///
/// # Errors
///
/// [`Failure::Api`] saying what Discord answered outside 2xx, and
/// [`Failure::Connector`] when the request cannot be sent.
pub fn answer(transport: &mut impl Transport, request: Request) -> Result<Response, Failure> {
    let response = transport.send(request)?;
    if (200..300).contains(&response.status) {
        Ok(response)
    } else {
        Err(Failure::Api(ToolResponse::error(refusal(&response))))
    }
}

/// Sends `request` and decodes its 2xx JSON answer.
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

/// The JSON body of `response`.
///
/// # Errors
///
/// [`Failure::Connector`] when the body is not the JSON expected.
pub fn decode<T: DeserializeOwned>(response: &Response) -> Result<T, Failure> {
    serde_json::from_slice(&response.body).map_err(|err| unreadable(&err))
}

fn unreadable(err: &serde_json::Error) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!(
        "{PROVIDER} sent an answer that could not be read: {err}"
    )))
}

/// What Discord's refusal says: its status, message and code, the fields
/// it names with their errors, and when to retry after a rate limit.
pub fn refusal(response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let detail = match serde_json::from_str::<Value>(&body) {
        Ok(value @ Value::Object(_)) => describe(&value),
        _ => body.trim().to_owned(),
    };
    let mut text = format!("{PROVIDER} answered {}", response.status);
    if !detail.is_empty() {
        let _ = write!(text, ": {}", cut(&detail, MAX_ERROR_CHARS));
    }
    if response.status == 401 {
        text.push_str(
            " (the bot token is missing or wrong: copy it again from the Bot page of the \
             application and log in again)",
        );
    }
    text
}

/// `{"code", "message", "errors", "retry_after", "global"}` as one line.
fn describe(value: &Value) -> String {
    let mut text = value
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    if let Some(code) = value
        .get("code")
        .and_then(Value::as_u64)
        .filter(|c| *c != 0)
    {
        let _ = write!(text, " (code {code})");
    }
    let mut fields = Vec::new();
    field_errors(value.get("errors"), "", &mut fields);
    if !fields.is_empty() {
        let _ = write!(text, ": {}", fields.join("; "));
    }
    if let Some(after) = value.get("retry_after").and_then(Value::as_f64) {
        let scope = if value.get("global").and_then(Value::as_bool) == Some(true) {
            " (global rate limit)"
        } else {
            ""
        };
        let _ = write!(text, "; retry after {after} s{scope}");
    }
    text.trim().to_owned()
}

/// Every `_errors` message under `value`, as `path.to.field: message`.
fn field_errors(value: Option<&Value>, path: &str, out: &mut Vec<String>) {
    let Some(Value::Object(map)) = value else {
        return;
    };
    for (key, child) in map {
        if key == "_errors" {
            let messages = child
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|error| error.get("message").and_then(Value::as_str));
            for message in messages {
                out.push(if path.is_empty() {
                    message.to_owned()
                } else {
                    format!("{path}: {message}")
                });
            }
        } else if path.is_empty() {
            field_errors(Some(child), key, out);
        } else {
            field_errors(Some(child), &format!("{path}.{key}"), out);
        }
    }
}

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A lookup that found nothing, or too much: a tool error the model can
/// act on, such as by naming the server.
pub fn not_found(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// Whether `value` is a snowflake: a Discord id, 1 to 20 digits that fit
/// in 64 bits.
pub fn is_snowflake(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) && value.parse::<u64>().is_ok()
}

/// `value`, the id in the input `field`, else an error naming it.
pub fn snowflake<'a>(field: &str, value: &'a str) -> Result<&'a str, Failure> {
    if is_snowflake(value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} must be a Discord id (a snowflake of digits, such as 1234567890123456789), not {value:?}"
        )))
    }
}

/// The number in a snowflake, for ordering; 0 for one that is not.
pub fn id_number(id: &str) -> u64 {
    id.parse().unwrap_or_default()
}
