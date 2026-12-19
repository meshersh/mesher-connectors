// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! People, companies, leads, opportunities, tasks and projects: searching
//! them by Copper's own filters, reading one with its custom fields by
//! name, its related records and its activity, and saving one (create,
//! update by id, find-or-create a person by email, upsert a lead).
//!
//! Filters and fields use Copper's own `snake_case` names (`assignee_ids`,
//! `pipeline_stage_id`, `custom_fields`…), as its docs list them; dates
//! may be given as ISO 8601 and are sent as Unix seconds.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::account::{activity_types, custom_fields, type_name};
use crate::copper::{
    Kind, MAX_PAGE_SIZE, decode, fetch, id_of, invalid, more_after, one, paging, refusal, search,
    str_of,
};
use crate::time::dates;

/// Paging and sorting keys, which `findRecords` takes on its own.
const PAGING_KEYS: [&str; 4] = ["page_number", "page_size", "sort_by", "sort_direction"];

/// A sort direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Asc,
    Desc,
}

/// `findRecords`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FindRecords {
    #[serde(rename = "type")]
    kind: Kind,
    #[serde(default)]
    filters: Map<String, Value>,
    page: Option<u32>,
    page_size: Option<u32>,
    sort_by: Option<String>,
    sort_direction: Option<Direction>,
}

/// One page of the records of a kind that match Copper's filters.
///
/// # Errors
///
/// [`Failure`] when the input is refused, or Copper refuses or answers
/// unreadably.
pub fn find_records(
    api: &Api,
    transport: &mut impl Transport,
    input: FindRecords,
) -> Result<ToolResponse, Failure> {
    let (page, page_size) = paging(input.page, input.page_size)?;
    let mut body = input.filters;
    if let Some(key) = PAGING_KEYS.iter().find(|key| body.contains_key(**key)) {
        return Err(invalid(format!(
            "filters.{key}: give page, pageSize, sortBy and sortDirection on their own"
        )));
    }
    dates(&mut body)?;
    body.insert("page_number".into(), page.into());
    body.insert("page_size".into(), page_size.into());
    if let Some(sort_by) = input.sort_by {
        body.insert("sort_by".into(), sort_by.into());
    }
    if let Some(direction) = input.sort_direction {
        let direction = match direction {
            Direction::Asc => "asc",
            Direction::Desc => "desc",
        };
        body.insert("sort_direction".into(), direction.into());
    }
    let path = format!("{}/search", input.kind.path());
    let found = search(
        transport,
        api.send(Method::Post, &path, &Value::Object(body)),
    )?;
    let more = more_after(page, page_size, found.records.len(), found.total);
    let mut out = json!({
        "type": input.kind,
        "page": page,
        "pageSize": page_size,
        "more": more,
        "records": found.records,
    });
    if let Some(total) = found.total {
        out["total"] = total.into();
    }
    structured(&out)
}

/// `getRecord`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetRecord {
    #[serde(rename = "type")]
    kind: Kind,
    id: Option<u64>,
    email: Option<String>,
    #[serde(default = "yes")]
    related: bool,
    activities: Option<u32>,
}

/// `true`, a serde default.
const fn yes() -> bool {
    true
}

/// One record by id (or a person by email), with its custom fields by
/// name, its related records and its newest activities.
///
/// # Errors
///
/// [`Failure`] when the input is refused, or Copper refuses or answers
/// unreadably.
pub fn get_record(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetRecord,
) -> Result<ToolResponse, Failure> {
    let kind = input.kind;
    let activities = input.activities.unwrap_or(10);
    if activities > MAX_PAGE_SIZE {
        return Err(invalid(format!("activities must be 0 to {MAX_PAGE_SIZE}")));
    }
    let record = match (input.id, input.email.as_deref()) {
        (Some(id), None) => one(transport, api.get(&format!("{}/{id}", kind.path())))?,
        (None, Some(email)) if kind == Kind::Person => {
            let body = json!({ "email": email.trim() });
            one(
                transport,
                api.send(Method::Post, "/people/fetch_by_email", &body),
            )?
        }
        (None, Some(_)) => return Err(invalid("email finds people only: give the id")),
        _ => return Err(invalid("give the record's id, or a person's email")),
    };
    let id = id_of(&record);
    let mut out = Map::new();
    out.insert("type".into(), json!(kind));
    if has_custom_values(&record) {
        let definitions = custom_fields(api, transport)?;
        out.insert("customFields".into(), named_fields(&record, &definitions));
    }
    if input.related && kind != Kind::Lead {
        out.insert("related".into(), related(api, transport, kind, id)?);
    }
    if activities > 0 {
        let types = activity_types(api, transport)?;
        let body = json!({
            "parent": { "type": kind, "id": id },
            "page_size": activities,
            "page_number": 1,
        });
        let page = search(
            transport,
            api.send(Method::Post, "/activities/search", &body),
        )?;
        let named: Vec<Value> = page
            .records
            .into_iter()
            .map(|activity| with_type_name(activity, &types))
            .collect();
        out.insert("activities".into(), Value::Array(named));
    }
    out.insert("record".into(), record);
    structured(&out)
}

/// `activity` with its type's `name` in its `type` object.
pub fn with_type_name(mut activity: Value, types: &[Value]) -> Value {
    let name = type_name(types, &activity["type"]).to_owned();
    if let Some(kind) = activity.get_mut("type").and_then(Value::as_object_mut) {
        kind.insert("name".into(), name.into());
    }
    activity
}

/// Whether `record` has a custom field with a value.
fn has_custom_values(record: &Value) -> bool {
    record
        .get("custom_fields")
        .and_then(Value::as_array)
        .is_some_and(|fields| fields.iter().any(|field| is_set(&field["value"])))
}

/// Whether a custom field's value is set: not null, not an empty list.
fn is_set(value: &Value) -> bool {
    !(value.is_null() || value.as_array().is_some_and(Vec::is_empty))
}

/// `record`'s set custom fields by name: `{id, name, type, value}`, and
/// for dropdowns and multi-selects `label` with the options' names.
fn named_fields(record: &Value, definitions: &[Value]) -> Value {
    let fields = record["custom_fields"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    let named = fields
        .iter()
        .filter(|field| is_set(&field["value"]))
        .map(|field| {
            let id = &field["custom_field_definition_id"];
            let value = &field["value"];
            let definition = definitions
                .iter()
                .find(|d| d.get("id") == Some(id))
                .unwrap_or(&Value::Null);
            let mut out = json!({
                "id": id,
                "name": str_of(definition, "name"),
                "type": str_of(definition, "data_type"),
                "value": value,
            });
            let options = definition["options"]
                .as_array()
                .map_or(&[][..], Vec::as_slice);
            let label = |option: &Value| {
                options
                    .iter()
                    .find(|o| o.get("id") == Some(option))
                    .map(|o| o["name"].clone())
            };
            let labelled = match value {
                Value::Array(chosen) => {
                    let names: Option<Vec<Value>> = chosen.iter().map(label).collect();
                    names.map(Value::Array)
                }
                other => label(other),
            };
            if let Some(labelled) = labelled {
                out["label"] = labelled;
            }
            out
        })
        .collect();
    Value::Array(named)
}

/// The records related to a record, by type: the related items, then one
/// search per kind for their full records (at most 200 of each).
fn related(
    api: &Api,
    transport: &mut impl Transport,
    kind: Kind,
    id: u64,
) -> Result<Value, Failure> {
    let path = format!("{}/{id}/related", kind.path());
    let items: Vec<Value> = fetch(transport, api.get(&path))?;
    let mut out = Map::new();
    for related in Kind::ALL {
        let ids: Vec<u64> = items
            .iter()
            .filter(|item| str_of(item, "type") == related.name())
            .map(id_of)
            .take(MAX_PAGE_SIZE as usize)
            .collect();
        if ids.is_empty() {
            continue;
        }
        let body = json!({ "ids": ids, "page_size": ids.len(), "page_number": 1 });
        let path = format!("{}/search", related.path());
        let page = search(transport, api.send(Method::Post, &path, &body))?;
        out.insert(related.name().into(), Value::Array(page.records));
    }
    let other: Vec<&Value> = items
        .iter()
        .filter(|item| Kind::named(str_of(item, "type")).is_none())
        .collect();
    if !other.is_empty() {
        out.insert("other".into(), json!(other));
    }
    Ok(Value::Object(out))
}

/// How `saveRecord` finds the record it saves.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Match {
    /// `email` (people and leads), `name` or `custom` (leads).
    field: String,
    /// The value to match: an email, a name, or for `custom`
    /// `{custom_field_definition_id, value}`.
    value: Value,
}

/// `saveRecord`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SaveRecord {
    #[serde(rename = "type")]
    kind: Kind,
    id: Option<u64>,
    #[serde(rename = "match")]
    matching: Option<Match>,
    #[serde(default)]
    fields: Map<String, Value>,
}

/// Creates a record, updates one by id, finds-or-creates a person by
/// email, or upserts a lead.
///
/// # Errors
///
/// [`Failure`] when the input is refused, or Copper refuses or answers
/// unreadably.
pub fn save_record(
    api: &Api,
    transport: &mut impl Transport,
    input: SaveRecord,
) -> Result<ToolResponse, Failure> {
    let kind = input.kind;
    let mut fields = input.fields;
    dates(&mut fields)?;
    let (action, record) = match (input.id, input.matching) {
        (Some(_), Some(_)) => return Err(invalid("give id or match, not both")),
        (Some(id), None) => {
            if fields.is_empty() {
                return Err(invalid("fields: nothing to change"));
            }
            let path = format!("{}/{id}", kind.path());
            let record = one(
                transport,
                api.send(Method::Put, &path, &Value::Object(fields)),
            )?;
            ("updated", record)
        }
        (None, Some(matching)) => match kind {
            Kind::Lead => ("upserted", upsert_lead(api, transport, &matching, &fields)?),
            Kind::Person => person_by_email(api, transport, &matching, fields)?,
            _ => {
                return Err(invalid(
                    "match finds a person by email or upserts a lead; save other records by id",
                ));
            }
        },
        (None, None) => {
            if fields.is_empty() {
                return Err(invalid("fields: nothing to create"));
            }
            let body = Value::Object(fields);
            (
                "created",
                one(transport, api.send(Method::Post, kind.path(), &body))?,
            )
        }
    };
    structured(&json!({ "type": kind, "action": action, "record": record }))
}

/// Copper's lead upsert: one lead matching `matching` is updated, none
/// creates one, several is Copper's 422 with their ids.
fn upsert_lead(
    api: &Api,
    transport: &mut impl Transport,
    matching: &Match,
    fields: &Map<String, Value>,
) -> Result<Value, Failure> {
    if !matches!(matching.field.as_str(), "email" | "name" | "custom") {
        return Err(invalid("match.field for a lead is email, name or custom"));
    }
    let body = json!({
        "properties": fields,
        "match": { "field_name": matching.field, "field_value": matching.value },
    });
    one(transport, api.send(Method::Put, "/leads/upsert", &body))
}

/// The person with the email `matching` names, updated with `fields` when
/// there are any; created from `fields` (with that email) when there is
/// none.
fn person_by_email(
    api: &Api,
    transport: &mut impl Transport,
    matching: &Match,
    mut fields: Map<String, Value>,
) -> Result<(&'static str, Value), Failure> {
    let email = match (matching.field.as_str(), &matching.value) {
        ("email", Value::String(email)) if !email.trim().is_empty() => email.trim(),
        _ => {
            return Err(invalid(
                "match for a person is {field: \"email\", value: \"…\"}",
            ));
        }
    };
    let lookup = api.send(
        Method::Post,
        "/people/fetch_by_email",
        &json!({ "email": email }),
    );
    let found = transport.send(lookup)?;
    if found.status == 404 {
        fields
            .entry("emails")
            .or_insert_with(|| json!([{ "email": email, "category": "work" }]));
        let body = Value::Object(fields);
        return Ok((
            "created",
            one(transport, api.send(Method::Post, "/people", &body))?,
        ));
    }
    if !(200..300).contains(&found.status) {
        return Err(Failure::Api(ToolResponse::error(refusal(&found))));
    }
    let person = Value::Object(decode(&found)?);
    if fields.is_empty() {
        return Ok(("found", person));
    }
    let path = format!("/people/{}", id_of(&person));
    let body = Value::Object(fields);
    Ok((
        "updated",
        one(transport, api.send(Method::Put, &path, &body))?,
    ))
}
