// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Activities: logging a note, a call, a meeting or any user activity type
//! (named by its name) on a record, and searching activities by record,
//! type and date, each with its type's name.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::account::activity_types;
use crate::copper::{NameOrId, Parent, id_of, invalid, missing, more_after, one, paging, search};
use crate::records::with_type_name;
use crate::time::seconds;

/// The id of the Note activity type, the same in every account.
const NOTE: u64 = 0;

/// `logActivity`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LogActivity {
    parent: Parent,
    #[serde(rename = "type")]
    kind: Option<NameOrId>,
    details: String,
    activity_date: Option<Value>,
}

/// Logs an activity of a user type (a note unless `type` names another)
/// on a record.
///
/// # Errors
///
/// [`Failure`] when the input is refused, the type matches no enabled
/// user type, or Copper refuses or answers unreadably.
pub fn log_activity(
    api: &Api,
    transport: &mut impl Transport,
    input: &LogActivity,
) -> Result<ToolResponse, Failure> {
    if input.details.trim().is_empty() {
        return Err(invalid("details: say what happened"));
    }
    let date = match &input.activity_date {
        Some(date) => Some(seconds("activityDate", date)?),
        None => None,
    };
    let (id, name) = match &input.kind {
        None => (NOTE, "Note".to_owned()),
        Some(wanted) if wanted.id() == Some(NOTE) || wanted.matches(&json!({ "name": "Note" })) => {
            (NOTE, "Note".to_owned())
        }
        Some(wanted) => {
            let user: Vec<Value> = activity_types(api, transport)?
                .into_iter()
                .filter(|t| t["category"] == "user")
                .collect();
            let enabled: Vec<Value> = user
                .iter()
                .filter(|t| t["is_disabled"] != true)
                .cloned()
                .collect();
            let chosen = enabled
                .iter()
                .find(|t| wanted.matches(t))
                .ok_or_else(|| missing(&enabled, wanted, "enabled user activity type"))?;
            (
                id_of(chosen),
                chosen["name"].as_str().unwrap_or_default().to_owned(),
            )
        }
    };
    let mut body = json!({
        "parent": input.parent,
        "type": { "category": "user", "id": id },
        "details": input.details,
    });
    if let Some(date) = date {
        body["activity_date"] = date.into();
    }
    let mut activity = one(transport, api.send(Method::Post, "/activities", &body))?;
    if let Some(kind) = activity.get_mut("type").and_then(Value::as_object_mut) {
        kind.insert("name".into(), name.into());
    }
    structured(&json!({ "activity": activity }))
}

/// `findActivities`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindActivities {
    parent: Option<Parent>,
    #[serde(default)]
    types: Vec<NameOrId>,
    from: Option<Value>,
    to: Option<Value>,
    page: Option<u32>,
    page_size: Option<u32>,
}

/// One page of activities, of a record or the whole account, by type and
/// date, each with its type's name.
///
/// # Errors
///
/// [`Failure`] when the input is refused, a type matches nothing, or
/// Copper refuses or answers unreadably.
pub fn find_activities(
    api: &Api,
    transport: &mut impl Transport,
    input: &FindActivities,
) -> Result<ToolResponse, Failure> {
    let (page, page_size) = paging(input.page, input.page_size)?;
    let mut body = Map::new();
    if let Some(parent) = input.parent {
        body.insert("parent".into(), json!(parent));
    }
    if let Some(from) = &input.from {
        body.insert(
            "minimum_activity_date".into(),
            seconds("from", from)?.into(),
        );
    }
    if let Some(to) = &input.to {
        body.insert("maximum_activity_date".into(), seconds("to", to)?.into());
    }
    let types = activity_types(api, transport)?;
    if !input.types.is_empty() {
        let mut chosen = Vec::new();
        for wanted in &input.types {
            let found = types
                .iter()
                .find(|t| wanted.matches(t))
                .ok_or_else(|| missing(&types, wanted, "activity type"))?;
            chosen.push(json!({ "id": found["id"], "category": found["category"] }));
        }
        body.insert("activity_types".into(), Value::Array(chosen));
    }
    body.insert("page_number".into(), page.into());
    body.insert("page_size".into(), page_size.into());
    let body = Value::Object(body);
    let found = search(
        transport,
        api.send(Method::Post, "/activities/search", &body),
    )?;
    let more = more_after(page, page_size, found.records.len(), found.total);
    let activities: Vec<Value> = found
        .records
        .into_iter()
        .map(|activity| with_type_name(activity, &types))
        .collect();
    structured(&json!({
        "page": page,
        "pageSize": page_size,
        "more": more,
        "activities": activities,
    }))
}
