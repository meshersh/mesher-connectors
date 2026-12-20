// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getAccount`: the company, its users with their live availability, its
//! numbers, teams and tags.

use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Api, list, pick};

/// A part of the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Part {
    Users,
    Numbers,
    Teams,
    Tags,
}

/// `getAccount` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Get {
    include: Option<Vec<Part>>,
}

/// `getAccount`: the company, then each part `include` names (all when
/// left out); a refused part is under `errors`, a list cut at 1,000 items
/// is named in `truncated`.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let parts = input
        .include
        .clone()
        .unwrap_or_else(|| vec![Part::Users, Part::Numbers, Part::Teams, Part::Tags]);
    let company = api.get("/v1/company")?;
    let mut out = Map::new();
    out.insert(
        "company".into(),
        Value::Object(pick(
            &company["company"],
            &["name", "users_count", "numbers_count"],
        )),
    );
    let mut errors = Map::new();
    let mut truncated = Vec::new();
    for part in parts {
        let (name, path, key, shape): (&str, &str, &str, fn(&Value) -> Value) = match part {
            Part::Users => ("users", "/v2/users", "users", user),
            Part::Numbers => ("numbers", "/v1/numbers", "numbers", number),
            Part::Teams => ("teams", "/v1/teams", "teams", team),
            Part::Tags => ("tags", "/v1/tags", "tags", tag),
        };
        let (mut items, more) = match api.all(path, key)? {
            Ok(found) => found,
            Err(refused) => {
                errors.insert(name.into(), Value::from(refused.text));
                continue;
            }
        };
        if more {
            truncated.push(Value::from(name));
        }
        if part == Part::Users {
            match api.all("/v1/users/availabilities", "users")? {
                Ok((availabilities, _)) => {
                    for item in &mut items {
                        let live = availabilities.iter().find(|live| live["id"] == item["id"]);
                        item["availability"] =
                            live.map_or(Value::Null, |live| live["availability"].clone());
                    }
                }
                Err(refused) => {
                    errors.insert("availability".into(), Value::from(refused.text));
                }
            }
        }
        out.insert(name.into(), Value::Array(items.iter().map(shape).collect()));
    }
    if !truncated.is_empty() {
        out.insert("truncated".into(), Value::Array(truncated));
    }
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&out)
}

/// A user: who they are and whether they can take calls now
/// (`availability`: `available`, `in_call`, `after_call_work`,
/// `do_not_disturb`, `offline`, or a custom status).
fn user(user: &Value) -> Value {
    Value::Object(pick(
        user,
        &[
            "id",
            "name",
            "email",
            "availability",
            "availability_status",
            "substatus",
            "extension",
            "time_zone",
            "language",
            "wrap_up_time",
            "created_at",
        ],
    ))
}

/// An Aircall number (a line).
fn number(number: &Value) -> Value {
    let mut out = pick(
        number,
        &[
            "id",
            "name",
            "digits",
            "country",
            "time_zone",
            "open",
            "availability_status",
            "is_ivr",
        ],
    );
    out.insert(
        "liveRecording".into(),
        number["live_recording_activated"].clone(),
    );
    out.insert("createdAt".into(), number["created_at"].clone());
    Value::Object(out)
}

/// A team and its members.
fn team(team: &Value) -> Value {
    let users: Vec<Value> = list(team.get("users"))
        .iter()
        .map(|user| json!({ "id": user["id"], "name": user["name"] }))
        .collect();
    json!({ "id": team["id"], "name": team["name"], "users": users })
}

/// A call tag.
fn tag(tag: &Value) -> Value {
    Value::Object(pick(tag, &["id", "name", "color", "description"]))
}
