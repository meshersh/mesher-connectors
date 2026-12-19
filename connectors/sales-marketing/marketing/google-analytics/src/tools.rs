// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::Failure;
use mesher_sdk::ConnectorError;
use serde_json::{Map, Value};

use crate::wire::{last, pick, text};

pub mod definitions;
pub mod fields;
pub mod key_events;
pub mod properties;
pub mod reports;
pub mod setup;

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// `value` when it holds 1 to `max` characters.
pub fn sized<'a>(value: &'a str, field: &str, max: usize) -> Result<&'a str, Failure> {
    let count = value.chars().count();
    if count == 0 || count > max {
        return Err(invalid(format!("{field} must hold 1 to {max} characters")));
    }
    Ok(value)
}

/// `value` when it is an http or https URL.
pub fn web_url<'a>(value: &'a str, field: &str) -> Result<&'a str, Failure> {
    let rest = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
        .unwrap_or_default();
    if rest.is_empty() || rest.contains(char::is_whitespace) {
        return Err(invalid(format!(
            "{field} {value:?} is not a website address: give one such as https://www.example.com"
        )));
    }
    Ok(value)
}

/// The host of an http or https URL, for a stream's default name.
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// A data stream as the tools give it.
pub fn stream(stream: &Value) -> Value {
    let mut out = Map::new();
    out.insert(
        "streamId".into(),
        Value::String(last(text(stream, "/name"))),
    );
    out.extend(pick(
        stream,
        &[
            ("type", "/type"),
            ("displayName", "/displayName"),
            ("measurementId", "/webStreamData/measurementId"),
            ("defaultUri", "/webStreamData/defaultUri"),
            ("packageName", "/androidAppStreamData/packageName"),
            ("bundleId", "/iosAppStreamData/bundleId"),
            ("firebaseAppId", "/webStreamData/firebaseAppId"),
            ("firebaseAppId", "/androidAppStreamData/firebaseAppId"),
            ("firebaseAppId", "/iosAppStreamData/firebaseAppId"),
            ("createTime", "/createTime"),
        ],
    ));
    Value::Object(out)
}

/// A web data stream's request body.
pub fn web_stream_body(url: &str, name: Option<&str>) -> Value {
    serde_json::json!({
        "type": "WEB_DATA_STREAM",
        "displayName": name.map_or_else(|| host_of(url), str::to_owned),
        "webStreamData": { "defaultUri": url },
    })
}

/// A property as the tools give it.
pub fn property(property: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert(
        "propertyId".into(),
        Value::String(last(text(property, "/name"))),
    );
    out.extend(pick(
        property,
        &[
            ("displayName", "/displayName"),
            ("timeZone", "/timeZone"),
            ("currencyCode", "/currencyCode"),
            ("industryCategory", "/industryCategory"),
            ("serviceLevel", "/serviceLevel"),
            ("propertyType", "/propertyType"),
            ("parent", "/parent"),
            ("createTime", "/createTime"),
            ("updateTime", "/updateTime"),
            ("deleteTime", "/deleteTime"),
        ],
    ));
    if let Some(account) = property.get("account").and_then(Value::as_str) {
        out.insert("accountId".into(), Value::String(last(account)));
    }
    out
}
