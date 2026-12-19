// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Sending a request and reading `SendGrid`'s answer, and the lookups
//! several tools share (lists, segments, senders, unsubscribe groups).
//!
//! `SendGrid` refuses with `{"errors": [{"field", "message", "help"?}]}`
//! (`field` often `null` or the text `"null"`); this reader quotes each
//! error as `field: message`.

use std::fmt::Write as _;

use mesher_connectors_kit::{Failure, MAX_ERROR_CHARS, Transport, cut, encode};
use mesher_sdk::http::{Request, Response};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Api, PROVIDER};

/// Sends `request` and returns its 2xx answer.
///
/// # Errors
///
/// [`Failure::Api`] saying what `SendGrid` answered outside 2xx, and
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

/// Sends `request` and returns the status of its answer when it is 404,
/// so a lookup of something absent is an answer, not an error.
///
/// # Errors
///
/// As [`answer`] for any other status outside 2xx.
pub fn found(
    transport: &mut impl Transport,
    request: Request,
) -> Result<Option<Response>, Failure> {
    let response = transport.send(request)?;
    match response.status {
        404 => Ok(None),
        200..300 => Ok(Some(response)),
        _ => Err(Failure::Api(ToolResponse::error(refusal(&response)))),
    }
}

/// `body` as JSON of type `T`; an empty body reads as `null`.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not the JSON expected.
pub fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T, Failure> {
    let body: &[u8] = if body.iter().all(u8::is_ascii_whitespace) {
        b"null"
    } else {
        body
    };
    serde_json::from_slice(body).map_err(|err| {
        Failure::Connector(ConnectorError::Upstream(format!(
            "{PROVIDER} sent an answer that could not be read: {err}"
        )))
    })
}

/// What `SendGrid`'s refusal says: its status, its errors, and what to do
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
            " (the API key is wrong or revoked: create one in SendGrid under Settings > API Keys \
             and log in again)",
        ),
        403 => text.push_str(
            " (the API key lacks the permission this needs, or is not a valid key: give it \
             access under Settings > API Keys; an EU regional subuser sets the region input \
             to eu)",
        ),
        429 => text.push_str(" (rate limited: SendGrid limits each endpoint; try again shortly)"),
        _ => {}
    }
    text
}

/// The errors of a refusal, each `field: message`; else `message`, else
/// the body as it is.
fn describe(value: &Value) -> String {
    let Some(errors) = value.get("errors").and_then(Value::as_array) else {
        return match value.get("message").and_then(Value::as_str) {
            Some(message) => message.trim().to_owned(),
            None => value.to_string(),
        };
    };
    errors
        .iter()
        .map(|error| {
            let message = str_of(error, "message").trim();
            match error.get("field").and_then(Value::as_str) {
                Some(field) if !field.is_empty() && field != "null" => {
                    format!("{field}: {message}")
                }
                _ => message.to_owned(),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The text of a tool error.
pub fn error_text(refused: &ToolResponse) -> String {
    serde_json::from_str::<Value>(&refused.content)
        .ok()
        .and_then(|blocks| blocks[0]["text"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A lookup that found nothing: a tool error the model can act on.
pub fn not_found(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// The string `key` of a record, empty when it has none.
pub fn str_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The `id` of a record as text, a number or a string.
pub fn id_text(value: &Value) -> String {
    match value.get("id") {
        Some(Value::String(id)) => id.clone(),
        Some(Value::Number(id)) => id.to_string(),
        _ => String::new(),
    }
}

/// `record` without `SendGrid`'s `_metadata` links.
pub fn plain(record: Value) -> Value {
    match record {
        Value::Object(mut fields) => {
            fields.remove("_metadata");
            Value::Object(fields)
        }
        other => other,
    }
}

/// The `page_token` of the `_metadata.next` link in a page, if it has one.
pub fn next_token(page: &Value) -> Option<String> {
    let next = page.get("_metadata")?.get("next")?.as_str()?;
    let query = next.split_once('?')?.1;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix("page_token="))
        .map(decode_percent)
        .filter(|token| !token.is_empty())
}

/// `text` with `%XX` escapes (and `+`) decoded.
fn decode_percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                at += 1;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The array under `key` of `page`, as `SendGrid` lists things.
///
/// # Errors
///
/// [`Failure::Connector`] when `key` is not an array.
pub fn items(mut page: Value, key: &str) -> Result<Vec<Value>, Failure> {
    match page.get_mut(key).map(Value::take) {
        Some(Value::Array(items)) => Ok(items.into_iter().map(plain).collect()),
        _ => Err(Failure::Connector(ConnectorError::Upstream(format!(
            "{PROVIDER} sent a page without {key}"
        )))),
    }
}

/// A name or an id given for a lookup: `"Newsletter"`, a list's UUID, a
/// sender's id `1234` or `"1234"`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum NameOrId {
    /// A numeric id.
    Id(u64),
    /// A name, or an id written as a string.
    Name(String),
}

impl NameOrId {
    /// As given, trimmed.
    pub fn shown(&self) -> String {
        match self {
            Self::Id(id) => id.to_string(),
            Self::Name(name) => name.trim().to_owned(),
        }
    }

    /// Whether it is a `SendGrid` UUID (a list's or a segment's id).
    pub fn is_uuid(&self) -> bool {
        let text = self.shown();
        text.len() == 36
            && text.char_indices().all(|(at, c)| {
                if matches!(at, 8 | 13 | 18 | 23) {
                    c == '-'
                } else {
                    c.is_ascii_hexdigit()
                }
            })
    }

    /// Whether `item` is the one this names: the same id, or one of the
    /// `names` keys equal to it, ignoring case.
    pub fn matches(&self, item: &Value, names: &[&str]) -> bool {
        let wanted = self.shown();
        id_text(item).eq_ignore_ascii_case(&wanted)
            || names
                .iter()
                .any(|key| str_of(item, key).eq_ignore_ascii_case(&wanted))
    }
}

/// Things a tool may look up by name, each with its listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup {
    /// Marketing contact lists.
    Lists,
    /// Segments 2.0.
    Segments,
    /// Verified sender identities.
    Senders,
    /// Unsubscribe (suppression) groups.
    Groups,
}

impl Lookup {
    /// What one is called in an error.
    const fn what(self) -> &'static str {
        match self {
            Self::Lists => "list",
            Self::Segments => "segment",
            Self::Senders => "sender",
            Self::Groups => "unsubscribe group",
        }
    }

    /// The keys that name one besides its id.
    const fn names(self) -> &'static [&'static str] {
        match self {
            Self::Senders => &["from_email", "nickname"],
            Self::Lists | Self::Segments | Self::Groups => &["name"],
        }
    }

    /// Every one there is (lists: the first 1000).
    ///
    /// # Errors
    ///
    /// As [`fetch`], and [`Failure::Connector`] when the answer has no list.
    pub fn all(self, api: &Api, transport: &mut impl Transport) -> Result<Vec<Value>, Failure> {
        match self {
            Self::Lists => items(
                fetch(transport, api.get("/v3/marketing/lists?page_size=1000"))?,
                "result",
            ),
            Self::Segments => items(
                fetch(transport, api.get("/v3/marketing/segments/2.0"))?,
                "results",
            ),
            Self::Senders => items(
                fetch(transport, api.get("/v3/verified_senders"))?,
                "results",
            ),
            Self::Groups => {
                let groups: Vec<Value> = fetch(transport, api.get("/v3/asm/groups"))?;
                Ok(groups)
            }
        }
    }

    /// The ones `wanted` names, in its order: ids pass as they are when
    /// `ids_pass` says so (UUIDs of lists and segments, numbers of senders
    /// and groups); names are looked up, with one listing for them all.
    ///
    /// # Errors
    ///
    /// As [`Lookup::all`], and a tool error naming what there is when one
    /// is not found.
    pub fn resolve(
        self,
        api: &Api,
        transport: &mut impl Transport,
        wanted: &[NameOrId],
    ) -> Result<Vec<Value>, Failure> {
        let passes = |item: &NameOrId| match self {
            Self::Lists | Self::Segments => item.is_uuid(),
            Self::Senders | Self::Groups => item.shown().parse::<u64>().is_ok(),
        };
        let listing = if wanted.iter().all(passes) {
            Vec::new()
        } else {
            self.all(api, transport)?
        };
        wanted
            .iter()
            .map(|item| {
                if let Some(found) = listing.iter().find(|one| item.matches(one, self.names())) {
                    return Ok(found.clone());
                }
                if passes(item) {
                    let id = item.shown();
                    return Ok(match self {
                        Self::Lists | Self::Segments => json!({ "id": id }),
                        Self::Senders | Self::Groups => {
                            json!({ "id": id.parse::<u64>().unwrap_or_default() })
                        }
                    });
                }
                Err(self.missing(&listing, item))
            })
            .collect()
    }

    /// A tool error saying no such one exists, listing what there is.
    fn missing(self, listing: &[Value], wanted: &NameOrId) -> Failure {
        let key = self.names()[0];
        let there = listing
            .iter()
            .map(|item| format!("{} ({})", str_of(item, key), id_text(item)))
            .collect::<Vec<_>>()
            .join(", ");
        let there = if there.is_empty() {
            "none".to_owned()
        } else {
            there
        };
        not_found(format!(
            "no {} {:?}; there is: {there}",
            self.what(),
            wanted.shown()
        ))
    }
}

/// `ids` joined with commas, each encoded, for a query value.
pub fn joined(ids: &[String]) -> String {
    ids.iter()
        .map(|id| encode(id))
        .collect::<Vec<_>>()
        .join(",")
}
