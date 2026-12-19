// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Sending a request and reading Campaign Monitor's answer, and what
//! several tools share: the client a call is for, paging, and checks of
//! ids, emails and dates.
//!
//! Campaign Monitor refuses with `{"Code": <n>, "Message": "…"}`, and a
//! `ResultData` with the details of some refusals; this reader quotes the
//! message with its code.

use std::fmt::Write as _;

use mesher_connectors_kit::{Failure, MAX_ERROR_CHARS, Transport, cut};
use mesher_sdk::http::{Request, Response};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::{Api, PROVIDER};

/// The page size a listing asks for when the call names none.
pub const DEFAULT_PAGE_SIZE: u32 = 100;

/// The page sizes Campaign Monitor takes (its error 801).
const PAGE_SIZES: std::ops::RangeInclusive<u32> = 10..=1000;

/// Sends `request` and returns its 2xx answer.
///
/// # Errors
///
/// [`Failure::Api`] saying what Campaign Monitor answered outside 2xx, and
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
    decode(&answer(transport, request)?.body)
}

/// `body` as JSON of type `T`.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not the JSON expected.
pub fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(body)
        .map_err(|err| upstream(&format!("an answer that could not be read: {err}")))
}

/// An answer that is not what the API documents.
pub fn upstream(what: &str) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!("{PROVIDER} sent {what}")))
}

/// The `Code` of a refusal, if it has one.
pub fn code(response: &Response) -> Option<i64> {
    serde_json::from_slice::<Value>(&response.body)
        .ok()?
        .get("Code")?
        .as_i64()
}

/// What Campaign Monitor's refusal says: its status, its message with its
/// code and details, and what to do about a refused credential or the rate
/// limit.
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
            " (the sign-in expired or was revoked, or the API key is wrong: run mesher \
             campaign-monitor tools auth login)",
        ),
        403 => text.push_str(
            " (the sign-in lacks the permission this needs, or the account is not an agency \
             account: sign in again granting it)",
        ),
        429 => text.push_str(" (rate limited: try again in a few seconds)"),
        _ => {}
    }
    text
}

/// `Message (code N)`, with `ResultData` after it; else the body as it is.
fn describe(value: &Value) -> String {
    let Some(message) = value.get("Message").and_then(Value::as_str) else {
        return value.to_string();
    };
    let mut text = message.trim().to_owned();
    if let Some(code) = value.get("Code").and_then(Value::as_i64) {
        let _ = write!(text, " (code {code})");
    }
    match value.get("ResultData") {
        None | Some(Value::Null) => {}
        Some(data) => {
            let _ = write!(text, ": {data}");
        }
    }
    text
}

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A tool error the model can act on.
pub fn tool_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// The text of a tool error.
pub fn error_text(refused: &ToolResponse) -> String {
    serde_json::from_str::<Value>(&refused.content)
        .ok()
        .and_then(|blocks| blocks[0]["text"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// A failure of a later step, saying what the earlier steps already did.
pub fn after(done: &str, failure: Failure) -> Failure {
    match failure {
        Failure::Api(refused) => tool_error(format!("{done}, but {}", error_text(&refused))),
        connector @ Failure::Connector(_) => connector,
    }
}

/// The string `key` of a record, empty when it has none.
pub fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// `text` trimmed, refused when blank.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is blank.
pub fn required<'a>(text: &'a str, field: &str) -> Result<&'a str, Failure> {
    let text = text.trim();
    if text.is_empty() {
        Err(invalid(format!("{field} must not be empty")))
    } else {
        Ok(text)
    }
}

/// Text that is set and not blank, trimmed.
pub fn set(text: Option<&String>) -> Option<&str> {
    text.map(|t| t.trim()).filter(|t| !t.is_empty())
}

/// `text` if it looks like an email address (`local@domain`), trimmed.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it does not.
pub fn email<'a>(text: &'a str, field: &str) -> Result<&'a str, Failure> {
    let text = text.trim();
    // A recipient may be written `Name <email>`: check the address in it.
    let address = text
        .rsplit_once('<')
        .and_then(|(_, rest)| rest.strip_suffix('>'))
        .unwrap_or(text);
    match address.split_once('@') {
        Some((local, domain))
            if !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !address.contains(char::is_whitespace) =>
        {
            Ok(text)
        }
        _ => Err(invalid(format!(
            "{field}: {text:?} is not an email address"
        ))),
    }
}

/// Whether `text` is `YYYY-MM-DD`.
fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
}

/// Whether `text` is `HH:MM`.
fn is_time(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 5
        && bytes.iter().enumerate().all(|(at, byte)| match at {
            2 => *byte == b':',
            _ => byte.is_ascii_digit(),
        })
}

/// `text` if it is a date, `YYYY-MM-DD`, trimmed.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is not.
pub fn date<'a>(text: &'a str, field: &str) -> Result<&'a str, Failure> {
    let text = text.trim();
    if is_date(text) {
        Ok(text)
    } else {
        Err(invalid(format!(
            "{field} must be a date, YYYY-MM-DD, not {text:?}"
        )))
    }
}

/// `text` if it is a date with a time, `YYYY-MM-DD HH:MM`, trimmed.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is not.
pub fn date_time<'a>(text: &'a str, field: &str) -> Result<&'a str, Failure> {
    let text = text.trim();
    match text.split_once(' ') {
        Some((day, time)) if is_date(day) && is_time(time) => Ok(text),
        _ => Err(invalid(format!(
            "{field} must be a date and time, YYYY-MM-DD HH:MM, not {text:?}"
        ))),
    }
}

/// `text` if it is a date, with or without a time, trimmed.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it is neither.
pub fn date_or_time<'a>(text: &'a str, field: &str) -> Result<&'a str, Failure> {
    if is_date(text.trim()) {
        Ok(text.trim())
    } else {
        date_time(text, field).map_err(|_| {
            invalid(format!(
                "{field} must be YYYY-MM-DD or YYYY-MM-DD HH:MM, not {:?}",
                text.trim()
            ))
        })
    }
}

/// The page and page size a listing asks for.
///
/// # Errors
///
/// [`Failure::Connector`] when the page is 0 or the size is outside
/// 10..=1000.
pub fn paging(page: Option<u32>, size: Option<u32>) -> Result<(u32, u32), Failure> {
    let page = page.unwrap_or(1);
    let size = size.unwrap_or(DEFAULT_PAGE_SIZE);
    if page == 0 {
        return Err(invalid("page starts at 1"));
    }
    if !PAGE_SIZES.contains(&size) {
        return Err(invalid(format!(
            "pageSize must be from {} to {}, not {size}",
            PAGE_SIZES.start(),
            PAGE_SIZES.end()
        )));
    }
    Ok((page, size))
}

/// The `Results` of a paged answer, and where the paging stands: `total`,
/// `page`, `pages` and `nextPage` (null on the last page).
///
/// # Errors
///
/// [`Failure::Connector`] when the answer has no `Results`.
pub fn paged(mut answer: Value) -> Result<(Vec<Value>, Map<String, Value>), Failure> {
    let Some(Value::Array(results)) = answer.get_mut("Results").map(Value::take) else {
        return Err(upstream("a page without Results"));
    };
    let number = |key: &str| answer.get(key).and_then(Value::as_u64).unwrap_or_default();
    let page = number("PageNumber");
    let pages = number("NumberOfPages");
    let next = if page < pages {
        json!(page + 1)
    } else {
        Value::Null
    };
    let mut info = Map::new();
    info.insert("total".into(), json!(number("TotalNumberOfRecords")));
    info.insert("page".into(), json!(page));
    info.insert("pages".into(), json!(pages));
    info.insert("nextPage".into(), next);
    Ok((results, info))
}

/// The account's clients, `{ClientID, Name}` each.
///
/// # Errors
///
/// As [`fetch`].
pub fn clients(api: &Api, transport: &mut impl Transport) -> Result<Vec<Value>, Failure> {
    fetch(transport, api.get("/clients.json"))
}

/// The client a call is for: the one it names, else the account's only
/// client.
///
/// # Errors
///
/// As [`clients`], and a tool error listing the clients when the account
/// has none or several.
pub fn client_id(
    api: &Api,
    transport: &mut impl Transport,
    given: Option<&String>,
) -> Result<String, Failure> {
    if let Some(id) = set(given) {
        return Ok(id.to_owned());
    }
    let clients = clients(api, transport)?;
    match clients.as_slice() {
        [only] => Ok(str_of(only, "ClientID").to_owned()),
        [] => Err(tool_error("the account has no clients")),
        many => Err(tool_error(format!(
            "this account has {} clients: pass clientId, one of {}",
            many.len(),
            named(many)
        ))),
    }
}

/// `Name (ClientID)` of each client, joined.
pub fn named(clients: &[Value]) -> String {
    clients
        .iter()
        .map(|client| {
            format!(
                "{} ({})",
                str_of(client, "Name"),
                str_of(client, "ClientID")
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}
