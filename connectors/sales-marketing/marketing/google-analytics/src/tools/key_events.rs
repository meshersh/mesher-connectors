// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `manageKeyEvents`: marks events as key events, changes how they count
//! and their default value, and unmarks them, by event name.

use mesher_connectors_kit::{Failure, Transport, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::invalid;
use super::properties::key_event;
use crate::wire::{self, text};
use crate::{Api, request, send_json};

/// How a key event counts within a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Counting {
    OncePerEvent,
    OncePerSession,
}

impl Counting {
    /// The API's name.
    fn as_str(self) -> &'static str {
        match self {
            Self::OncePerEvent => "ONCE_PER_EVENT",
            Self::OncePerSession => "ONCE_PER_SESSION",
        }
    }
}

/// A key event to add or change.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KeyEventSpec {
    event_name: String,
    counting_method: Option<Counting>,
    default_value: Option<f64>,
    currency_code: Option<String>,
}

/// `manageKeyEvents`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManageKeyEvents {
    property: Option<String>,
    #[serde(default)]
    add: Vec<KeyEventSpec>,
    #[serde(default)]
    update: Vec<KeyEventSpec>,
    #[serde(default)]
    remove: Vec<String>,
}

/// The fields of `spec` the API takes, with the `updateMask` paths they
/// set.
fn fields(spec: &KeyEventSpec) -> Result<(Map<String, Value>, Vec<&'static str>), Failure> {
    if spec.event_name.trim().is_empty() {
        return Err(invalid("eventName must not be empty"));
    }
    let mut body = Map::new();
    let mut mask = Vec::new();
    if let Some(counting) = spec.counting_method {
        body.insert("countingMethod".into(), json!(counting.as_str()));
        mask.push("counting_method");
    }
    match (spec.default_value, spec.currency_code.as_deref()) {
        (Some(value), Some(currency)) => {
            body.insert(
                "defaultValue".into(),
                json!({ "numericValue": value, "currencyCode": currency }),
            );
            mask.push("default_value");
        }
        (None, None) => {}
        _ => {
            return Err(invalid(format!(
                "{}: give defaultValue (a number) and currencyCode together",
                spec.event_name
            )));
        }
    }
    Ok((body, mask))
}

/// Each change, made one by one; a refused one is reported and the rest
/// go on.
pub fn manage(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageKeyEvents,
) -> Result<ToolResponse, Failure> {
    if input.add.is_empty() && input.update.is_empty() && input.remove.is_empty() {
        return Err(invalid("nothing to change: give add, update or remove"));
    }
    let adds = input
        .add
        .iter()
        .map(fields)
        .collect::<Result<Vec<_>, _>>()?;
    let updates = input
        .update
        .iter()
        .map(fields)
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(spec) = input
        .update
        .iter()
        .zip(&updates)
        .find(|(_, (_, mask))| mask.is_empty())
    {
        return Err(invalid(format!(
            "{}: an update needs countingMethod or defaultValue",
            spec.0.event_name
        )));
    }
    let id = wire::property_id(api, transport, input.property.as_deref())?;
    let base = api.admin(&format!("properties/{id}/keyEvents"));
    let existing = if input.update.is_empty() && input.remove.is_empty() {
        Vec::new()
    } else {
        wire::all(transport, &base, "keyEvents")?
    };
    let name_of = |event: &str| {
        existing
            .iter()
            .find(|known| text(known, "/eventName") == event)
            .map(|known| text(known, "/name").to_owned())
    };
    let mut results = Vec::new();
    for (spec, (mut body, _)) in input.add.iter().zip(adds) {
        body.insert("eventName".into(), json!(spec.event_name));
        body.entry("countingMethod")
            .or_insert_with(|| json!("ONCE_PER_EVENT"));
        let answer = wire::attempt(
            transport,
            send_json(Method::Post, base.clone(), &Value::Object(body)),
        )?;
        results.push(result("add", &spec.event_name, answer));
    }
    for (spec, (body, mask)) in input.update.iter().zip(updates) {
        let answer = match name_of(&spec.event_name) {
            Some(name) => {
                let url = with_query(&api.admin(&name), [("updateMask", Some(mask.join(",")))]);
                wire::attempt(
                    transport,
                    send_json(Method::Patch, url, &Value::Object(body)),
                )?
            }
            None => Err(format!("{} is not a key event", spec.event_name)),
        };
        results.push(result("update", &spec.event_name, answer));
    }
    for event in &input.remove {
        let answer = match name_of(event) {
            Some(name) => wire::attempt(transport, request(Method::Delete, api.admin(&name)))?,
            None => Err(format!("{event} is not a key event")),
        };
        results.push(result("remove", event, answer));
    }
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    structured(&json!({ "propertyId": id, "results": results, "failed": failed }))
}

/// One change's result: the key event it left, or why it failed.
fn result(action: &str, event: &str, answer: Result<Value, String>) -> Value {
    match answer {
        Ok(_) if action == "remove" => json!({ "action": action, "eventName": event }),
        Ok(found) => json!({ "action": action, "eventName": event, "keyEvent": key_event(&found) }),
        Err(error) => json!({ "action": action, "eventName": event, "error": error }),
    }
}
