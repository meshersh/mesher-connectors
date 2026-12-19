// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What happens around a record: notes, tasks (to do, done, overdue) and
//! calls, added, updated and found.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::account::{list_all, named, owner_id};
use crate::sell::{Kind, Query, id_of, invalid, list, not_found, one, paging, str_of};

/// The record `kind` and `id` name together, refusing one without the
/// other and a deal where `deals` is false (calls).
fn record_of(
    kind: Option<Kind>,
    id: Option<u64>,
    deals: bool,
) -> Result<Option<(Kind, u64)>, Failure> {
    match (kind, id) {
        (Some(Kind::Deal), _) if !deals => Err(invalid(
            "a call belongs to a lead or a contact; pass the deal in dealIds instead",
        )),
        (Some(kind), Some(id)) => Ok(Some((kind, id))),
        (None, None) => Ok(None),
        _ => Err(invalid(
            "give type and id together: the lead, contact or deal it belongs to",
        )),
    }
}

/// `text` trimmed, refused when blank.
fn required(text: &str, field: &str) -> Result<String, Failure> {
    let text = text.trim();
    if text.is_empty() {
        Err(invalid(format!("{field} is empty")))
    } else {
        Ok(text.to_owned())
    }
}

/// `addNote`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct NoteInput {
    #[serde(rename = "type")]
    kind: Kind,
    id: u64,
    content: String,
    #[serde(default)]
    important: Option<bool>,
    #[serde(default)]
    restricted: bool,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

/// `addNote`: a note on a lead, contact or deal.
pub fn add_note(
    api: &Api,
    transport: &mut impl Transport,
    input: &NoteInput,
) -> Result<ToolResponse, Failure> {
    let mut data = json!({
        "resource_type": input.kind.name(),
        "resource_id": input.id,
        "content": required(&input.content, "content")?,
    });
    if let Some(important) = input.important {
        data["is_important"] = json!(important);
    }
    if input.restricted {
        data["type"] = json!("restricted");
    }
    if let Some(tags) = &input.tags {
        data["tags"] = json!(tags);
    }
    let note = one(transport, api.send(Method::Post, "/notes", "note", data))?;
    structured(&json!({ "note": note }))
}

/// `saveTask`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct TaskInput {
    #[serde(default)]
    task_id: Option<u64>,
    #[serde(default, rename = "type")]
    kind: Option<Kind>,
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    due_date: Option<String>,
    #[serde(default)]
    remind_at: Option<String>,
    #[serde(default)]
    completed: Option<bool>,
    #[serde(default)]
    owner: Option<String>,
}

/// `saveTask`: creates a task (on a record, or floating), or with `taskId`
/// changes one: its text, due date, reminder, owner, record, or completes
/// or reopens it.
pub fn save_task(
    api: &Api,
    transport: &mut impl Transport,
    input: &TaskInput,
) -> Result<ToolResponse, Failure> {
    let mut data = Map::new();
    if let Some((kind, id)) = record_of(input.kind, input.id, true)? {
        data.insert("resource_type".into(), json!(kind.name()));
        data.insert("resource_id".into(), json!(id));
    }
    match (&input.content, input.task_id) {
        (Some(content), _) => {
            data.insert("content".into(), json!(required(content, "content")?));
        }
        (None, None) => return Err(invalid("content is required to create a task")),
        (None, Some(_)) => {}
    }
    for (key, field, value) in [
        ("due_date", "dueDate", &input.due_date),
        ("remind_at", "remindAt", &input.remind_at),
    ] {
        if let Some(value) = value {
            data.insert(key.into(), json!(required(value, field)?));
        }
    }
    if let Some(completed) = input.completed {
        data.insert("completed".into(), json!(completed));
    }
    if data.is_empty() && input.owner.is_none() {
        return Err(invalid(
            "nothing to change: give content, dueDate, remindAt, completed, owner or a record",
        ));
    }
    if let Some(owner) = &input.owner {
        data.insert("owner_id".into(), json!(owner_id(api, transport, owner)?));
    }
    let (action, request) = match input.task_id {
        Some(id) => (
            "updated",
            api.send(
                Method::Put,
                &format!("/tasks/{id}"),
                "task",
                Value::Object(data),
            ),
        ),
        None => (
            "created",
            api.send(Method::Post, "/tasks", "task", Value::Object(data)),
        ),
    };
    let task = one(transport, request)?;
    structured(&json!({ "action": action, "task": task }))
}

/// `logCall`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CallInput {
    phone_number: String,
    #[serde(default, rename = "type")]
    kind: Option<Kind>,
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    made_at: Option<String>,
    #[serde(default)]
    duration: Option<u32>,
    #[serde(default)]
    incoming: Option<bool>,
    #[serde(default)]
    missed: Option<bool>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    outcome: Option<String>,
    #[serde(default)]
    deal_ids: Option<Vec<u64>>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    recording_url: Option<String>,
    #[serde(default)]
    external_id: Option<String>,
}

/// `logCall`: records a call made outside Sell, with a lead or contact,
/// its outcome (by name or id) and the deals it was about.
pub fn log_call(
    api: &Api,
    transport: &mut impl Transport,
    input: &CallInput,
) -> Result<ToolResponse, Failure> {
    let mut data = json!({ "phone_number": required(&input.phone_number, "phoneNumber")? });
    if let Some((kind, id)) = record_of(input.kind, input.id, false)? {
        data["resource_type"] = json!(kind.name());
        data["resource_id"] = json!(id);
    }
    for (key, value) in [
        ("made_at", &input.made_at),
        ("summary", &input.summary),
        ("recording_url", &input.recording_url),
        ("external_id", &input.external_id),
    ] {
        if let Some(value) = value {
            data[key] = json!(value);
        }
    }
    if let Some(duration) = input.duration {
        data["duration"] = json!(duration);
    }
    for (key, value) in [("incoming", input.incoming), ("missed", input.missed)] {
        if let Some(value) = value {
            data[key] = json!(value);
        }
    }
    if let Some(deals) = &input.deal_ids {
        data["associated_deal_ids"] = json!(deals);
    }
    let outcome = match &input.outcome {
        Some(outcome) => Some(call_outcome(
            api,
            transport,
            &required(outcome, "outcome")?,
        )?),
        None => None,
    };
    if let Some(outcome) = &outcome {
        data["outcome_id"] = json!(id_of(outcome));
    }
    if let Some(owner) = &input.owner {
        data["user_id"] = json!(owner_id(api, transport, owner)?);
    }
    let call = one(transport, api.send(Method::Post, "/calls", "call", data))?;
    let mut out = json!({ "call": call });
    if let Some(outcome) = outcome {
        out["outcome"] = outcome;
    }
    structured(&out)
}

/// The call outcome `wanted` names, by id or name.
fn call_outcome(api: &Api, transport: &mut impl Transport, wanted: &str) -> Result<Value, Failure> {
    let (outcomes, _) = list_all(api, transport, "/call_outcomes", &Query::new())?;
    outcomes
        .iter()
        .find(|outcome| {
            str_of(outcome, "name").eq_ignore_ascii_case(wanted)
                || id_of(outcome).to_string() == wanted
        })
        .map(named)
        .ok_or_else(|| {
            not_found(format!(
                "no call outcome is named {wanted:?}; there are {}",
                outcomes
                    .iter()
                    .map(|outcome| format!("{:?}", str_of(outcome, "name")))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })
}

/// What `findActivity` finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Activity {
    Notes,
    Tasks,
    Calls,
}

/// `findActivity`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FindInput {
    kind: Activity,
    #[serde(default, rename = "type")]
    record_kind: Option<Kind>,
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    q: Option<String>,
    #[serde(default)]
    completed: Option<bool>,
    #[serde(default)]
    overdue: Option<bool>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    sort_by: Option<String>,
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    per_page: Option<u32>,
}

/// `findActivity`: a page of notes, tasks or calls, of one record or kind
/// of record or of the whole account, with text search (notes, tasks) and
/// task filters.
pub fn find_activity(
    api: &Api,
    transport: &mut impl Transport,
    input: &FindInput,
) -> Result<ToolResponse, Failure> {
    let (page, per_page) = paging(input.page, input.per_page)?;
    let (path, sort) = match input.kind {
        Activity::Notes => ("/notes", Some("created_at:desc")),
        Activity::Tasks => ("/tasks", Some("due_date")),
        Activity::Calls => ("/calls", None),
    };
    let unsupported: &[(&str, bool)] = match input.kind {
        Activity::Notes => &[
            ("completed", input.completed.is_some()),
            ("overdue", input.overdue.is_some()),
            ("owner", input.owner.is_some()),
        ],
        Activity::Tasks => &[],
        Activity::Calls => &[
            ("q", input.q.is_some()),
            ("completed", input.completed.is_some()),
            ("overdue", input.overdue.is_some()),
            ("owner", input.owner.is_some()),
            ("sortBy", input.sort_by.is_some()),
        ],
    };
    if let Some((field, _)) = unsupported.iter().find(|(_, set)| *set) {
        return Err(invalid(format!(
            "{field} does not filter {}",
            path.trim_start_matches('/')
        )));
    }
    let mut query = Query::new();
    match (input.record_kind, input.id) {
        (None, Some(_)) => return Err(invalid("id needs type: lead, contact or deal")),
        (Some(Kind::Deal), _) if input.kind == Activity::Calls => {
            return Err(invalid("calls belong to leads and contacts, not deals"));
        }
        (kind, id) => {
            query = query
                .maybe("resource_type", kind.map(Kind::name))
                .maybe("resource_id", id);
        }
    }
    query = query
        .maybe(
            "q",
            input.q.as_deref().map(str::trim).filter(|q| !q.is_empty()),
        )
        .maybe("completed", input.completed)
        .maybe("overdue", input.overdue);
    if let Some(owner) = &input.owner {
        query = query.with("owner_id", owner_id(api, transport, owner)?);
    }
    let query = query
        .maybe("sort_by", input.sort_by.as_deref().or(sort))
        .with("page", page)
        .with("per_page", per_page);
    let found = list(transport, api.get(&query.on(path)))?;
    structured(&json!({
        "kind": path.trim_start_matches('/'),
        "items": found.items,
        "page": page,
        "more": found.more,
    }))
}
