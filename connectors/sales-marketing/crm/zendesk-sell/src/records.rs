// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Leads, contacts and deals: finding them by Sell's filters, reading one
//! with its notes, open tasks, calls, deals, contact and stage, and saving
//! one (create, update by id, or find-or-create by a match).
//!
//! Filters and fields use Sell's own attribute names (`first_name`,
//! `owner_id`, `custom_fields`…), checked here against the ones Sell
//! documents for each kind, so a misspelt name is refused before anything
//! is sent rather than ignored by the API.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::Api;
use crate::account::{owner_id, stage};
use crate::deals::stage_ids;
use crate::sell::{Kind, Query, id_of, invalid, list, not_found, one, paging, scalar, str_of};

/// The attributes each kind's list filters on, besides `address` and
/// `custom_fields` (objects) and `ids`.
const fn filters(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Contact => &[
            "creator_id",
            "owner_id",
            "is_organization",
            "contact_id",
            "name",
            "first_name",
            "last_name",
            "email",
            "phone",
            "mobile",
            "customer_status",
            "prospect_status",
        ],
        Kind::Lead => &[
            "creator_id",
            "owner_id",
            "source_id",
            "first_name",
            "last_name",
            "organization_name",
            "status",
            "email",
            "phone",
            "mobile",
        ],
        Kind::Deal => &[
            "creator_id",
            "owner_id",
            "contact_id",
            "organization_id",
            "source_id",
            "stage_id",
            "hot",
            "name",
            "estimated_close_date",
            "value",
        ],
    }
}

/// The attributes of each kind a create or an update may set.
const fn writable(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Contact => &[
            "is_organization",
            "owner_id",
            "contact_id",
            "parent_organization_id",
            "name",
            "first_name",
            "last_name",
            "customer_status",
            "prospect_status",
            "title",
            "description",
            "industry",
            "website",
            "email",
            "phone",
            "mobile",
            "fax",
            "twitter",
            "facebook",
            "linkedin",
            "skype",
            "address",
            "billing_address",
            "shipping_address",
            "tags",
            "custom_fields",
        ],
        Kind::Lead => &[
            "owner_id",
            "first_name",
            "last_name",
            "organization_name",
            "status",
            "source_id",
            "unqualified_reason_id",
            "title",
            "description",
            "industry",
            "website",
            "email",
            "phone",
            "mobile",
            "fax",
            "twitter",
            "facebook",
            "linkedin",
            "skype",
            "address",
            "tags",
            "custom_fields",
        ],
        Kind::Deal => &[
            "owner_id",
            "name",
            "value",
            "currency",
            "hot",
            "stage_id",
            "last_stage_change_at",
            "source_id",
            "loss_reason_id",
            "unqualified_reason_id",
            "contact_id",
            "estimated_close_date",
            "customized_win_likelihood",
            "added_at",
            "tags",
            "custom_fields",
        ],
    }
}

/// The parts of an address Sell filters on.
const ADDRESS_FILTERS: [&str; 4] = ["city", "postal_code", "state", "country"];

/// `filters` as Sell's list query: plain attributes, `ids` (a list or a
/// comma-separated string), `address` and `custom_fields` as
/// `address[city]` and `custom_fields[name]`.
///
/// # Errors
///
/// [`Failure::Connector`] naming an attribute `kind` does not filter on, or
/// a value that is not a string, number or boolean.
fn filter_query(kind: Kind, filters_in: &Map<String, Value>, from: &str) -> Result<Query, Failure> {
    let mut query = Query::new();
    for (key, value) in filters_in {
        let at = format!("{from}.{key}");
        match key.as_str() {
            "ids" => query = query.with("ids", ids(value, &at)?),
            "address" | "custom_fields" => {
                let Value::Object(parts) = value else {
                    return Err(invalid(format!("{at} must be an object")));
                };
                for (part, value) in parts {
                    if key == "address" && !ADDRESS_FILTERS.contains(&part.as_str()) {
                        return Err(invalid(format!(
                            "{at}.{part}: an address filters on {}",
                            ADDRESS_FILTERS.join(", ")
                        )));
                    }
                    query = query.with(
                        &format!("{key}[{part}]"),
                        text(value, &format!("{at}.{part}"))?,
                    );
                }
            }
            name if filters(kind).contains(&name) => query = query.with(name, text(value, &at)?),
            other => {
                return Err(invalid(format!(
                    "{from}: a {} does not filter on {other:?}; it filters on ids, {}, address \
                     ({}) and custom_fields (those marked filterable in Sell)",
                    kind.name(),
                    filters(kind).join(", "),
                    ADDRESS_FILTERS.join(", ")
                )));
            }
        }
    }
    Ok(query)
}

/// `value` as a query value.
fn text(value: &Value, at: &str) -> Result<String, Failure> {
    scalar(value).ok_or_else(|| invalid(format!("{at} must be a string, number or boolean")))
}

/// Ids as Sell's comma-separated list.
fn ids(value: &Value, at: &str) -> Result<String, Failure> {
    match value {
        Value::Array(items) if !items.is_empty() => items
            .iter()
            .map(|item| item.as_u64().map(|id| id.to_string()))
            .collect::<Option<Vec<_>>>()
            .map(|ids| ids.join(","))
            .ok_or_else(|| invalid(format!("{at} must list numeric ids"))),
        Value::String(text) if !text.trim().is_empty() => Ok(text.trim().to_owned()),
        Value::Number(number) if number.is_u64() => Ok(number.to_string()),
        _ => Err(invalid(format!(
            "{at} must be ids: a list such as [1, 2] or \"1,2\""
        ))),
    }
}

/// `findRecords`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FindInput {
    #[serde(rename = "type")]
    kind: Kind,
    #[serde(default)]
    filters: Map<String, Value>,
    #[serde(default)]
    owner: Option<String>,
    #[serde(default)]
    stage: Option<String>,
    #[serde(default)]
    pipeline: Option<String>,
    #[serde(default)]
    any: bool,
    #[serde(default)]
    sort_by: Option<String>,
    #[serde(default)]
    page: Option<u32>,
    #[serde(default)]
    per_page: Option<u32>,
}

/// `findRecords`: a page of leads, contacts or deals matching the filters.
pub fn find_records(
    api: &Api,
    transport: &mut impl Transport,
    input: &FindInput,
) -> Result<ToolResponse, Failure> {
    let (page, per_page) = paging(input.page, input.per_page)?;
    let mut query = filter_query(input.kind, &input.filters, "filters")?;
    if input.kind != Kind::Deal && (input.stage.is_some() || input.pipeline.is_some()) {
        return Err(invalid("stage and pipeline filter deals only"));
    }
    if input.pipeline.is_some() && input.stage.is_none() {
        return Err(invalid(
            "pipeline only picks the pipeline of stage: give stage too",
        ));
    }
    if input.owner.is_some() && input.filters.contains_key("owner_id") {
        return Err(invalid("give owner or filters.owner_id, not both"));
    }
    if input.stage.is_some() && input.filters.contains_key("stage_id") {
        return Err(invalid("give stage or filters.stage_id, not both"));
    }
    if let Some(owner) = &input.owner {
        query = query.with("owner_id", owner_id(api, transport, owner)?);
    }
    if let Some(stage) = &input.stage {
        let ids = stage_ids(api, transport, stage, input.pipeline.as_deref())?;
        if let [id] = ids.as_slice() {
            query = query.with("stage_id", id);
        } else {
            return Err(not_found(format!(
                "{} pipelines have a stage {stage:?}: name the pipeline too",
                ids.len()
            )));
        }
    }
    if input.any {
        query = query.with("inclusive", false);
    }
    let query = query
        .maybe("sort_by", input.sort_by.as_deref())
        .with("page", page)
        .with("per_page", per_page);
    let found = list(transport, api.get(&query.on(input.kind.path())))?;
    structured(&json!({
        "type": input.kind,
        "records": found.items,
        "page": page,
        "more": found.more,
    }))
}

/// `getRecord`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct GetInput {
    #[serde(rename = "type")]
    kind: Kind,
    id: u64,
    #[serde(default = "yes")]
    related: bool,
    #[serde(default)]
    limit: Option<u32>,
}

const fn yes() -> bool {
    true
}

/// `getRecord`: one lead, contact or deal, with (unless `related` is
/// false) its newest notes, open tasks, calls (leads and contacts), deals
/// (contacts), and contact and stage (deals).
pub fn get_record(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetInput,
) -> Result<ToolResponse, Failure> {
    let (_, limit) = paging(None, Some(input.limit.unwrap_or(10)))
        .map_err(|_| invalid("limit must be 1 to 100"))?;
    let kind = input.kind;
    let record = one(transport, api.get(&format!("{}/{}", kind.path(), input.id)))?;
    let mut out = json!({ "type": kind, "record": record });
    if !input.related {
        return structured(&out);
    }
    let about = || {
        Query::new()
            .with("resource_type", kind.name())
            .with("resource_id", input.id)
    };
    out["notes"] = json!(
        list(
            transport,
            api.get(
                &about()
                    .with("sort_by", "created_at:desc")
                    .with("per_page", limit)
                    .on("/notes")
            )
        )?
        .items
    );
    out["openTasks"] = json!(
        list(
            transport,
            api.get(
                &about()
                    .with("completed", false)
                    .with("sort_by", "due_date")
                    .with("per_page", limit)
                    .on("/tasks")
            )
        )?
        .items
    );
    match kind {
        Kind::Lead | Kind::Contact => {
            out["calls"] = json!(
                list(
                    transport,
                    api.get(&about().with("per_page", limit).on("/calls"))
                )?
                .items
            );
            if kind == Kind::Contact {
                let deals = Query::new()
                    .with("contact_id", input.id)
                    .with("sort_by", "updated_at:desc")
                    .with("per_page", limit);
                out["deals"] = json!(list(transport, api.get(&deals.on("/deals")))?.items);
            }
        }
        Kind::Deal => {
            if let Some(stage_id) = out["record"]["stage_id"].as_u64() {
                let stages = list(
                    transport,
                    api.get(&Query::new().with("ids", stage_id).on("/stages")),
                )?;
                if let Some(found) = stages.items.first() {
                    out["stage"] = stage(found);
                }
            }
            if let Some(contact_id) = out["record"]["contact_id"].as_u64() {
                out["contact"] = one(transport, api.get(&format!("/contacts/{contact_id}")))?;
            }
        }
    }
    structured(&out)
}

/// `saveRecord`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SaveInput {
    #[serde(rename = "type")]
    kind: Kind,
    #[serde(default)]
    id: Option<u64>,
    #[serde(default, rename = "match")]
    matching: Option<Map<String, Value>>,
    #[serde(default)]
    fields: Map<String, Value>,
    #[serde(default = "yes")]
    update_existing: bool,
}

/// `saveRecord`: updates the record `id` names; or finds the one `match`
/// names, updating it with `fields` (unless `updateExisting` is false) or
/// creating it from `match` and `fields` when there is none; or creates
/// one.
pub fn save_record(
    api: &Api,
    transport: &mut impl Transport,
    input: SaveInput,
) -> Result<ToolResponse, Failure> {
    let kind = input.kind;
    check_fields(kind, &input.fields)?;
    match (input.id, &input.matching) {
        (Some(_), Some(_)) => Err(invalid("give id or match, not both")),
        (Some(id), None) => {
            if input.fields.is_empty() {
                return Err(invalid("fields is empty: nothing to update"));
            }
            update(api, transport, kind, id, input.fields)
        }
        (None, None) => create(api, transport, kind, input.fields),
        (None, Some(matching)) => {
            if matching.is_empty() {
                return Err(invalid(
                    "match is empty: name at least one attribute to find the record by",
                ));
            }
            let query = filter_query(kind, matching, "match")?.with("per_page", 5);
            let found = list(transport, api.get(&query.on(kind.path())))?;
            match found.items.as_slice() {
                [] => {
                    let mut fields = input.fields;
                    merge_match(kind, matching, &mut fields);
                    create(api, transport, kind, fields)
                }
                [record] if input.fields.is_empty() || !input.update_existing => {
                    saved("found", kind, record)
                }
                [record] => update(api, transport, kind, id_of(record), input.fields),
                several => Err(not_found(format!(
                    "{}{} {}s match: {}; save one by its id",
                    several.len(),
                    if found.more { " or more" } else { "" },
                    kind.name(),
                    several
                        .iter()
                        .map(|record| format!("{} ({})", id_of(record), label(record)))
                        .collect::<Vec<_>>()
                        .join(", ")
                ))),
            }
        }
    }
}

/// A record's name for a list of candidates.
fn label(record: &Value) -> String {
    let name = str_of(record, "name");
    if !name.is_empty() {
        return name.to_owned();
    }
    let full = format!(
        "{} {}",
        str_of(record, "first_name"),
        str_of(record, "last_name")
    );
    let full = full.trim();
    if full.is_empty() {
        str_of(record, "organization_name").to_owned()
    } else {
        full.to_owned()
    }
}

/// Refuses an attribute `kind` cannot set, and a `fields` value of the wrong
/// shape for `tags`, `address` and `custom_fields`.
fn check_fields(kind: Kind, fields: &Map<String, Value>) -> Result<(), Failure> {
    for (key, value) in fields {
        if !writable(kind).contains(&key.as_str()) {
            return Err(invalid(format!(
                "fields: a {} has no attribute {key:?} to set; it takes {}",
                kind.name(),
                writable(kind).join(", ")
            )));
        }
        let shape_ok = match key.as_str() {
            "tags" => value
                .as_array()
                .is_some_and(|tags| tags.iter().all(Value::is_string)),
            "address" | "billing_address" | "shipping_address" | "custom_fields" => {
                value.is_object() || value.is_null()
            }
            _ => true,
        };
        if !shape_ok {
            let shape = if key == "tags" {
                "a list of strings"
            } else {
                "an object"
            };
            return Err(invalid(format!("fields.{key} must be {shape}")));
        }
    }
    Ok(())
}

/// Adds the plain attributes and custom fields of `matching` that `fields`
/// does not set, so a record created from a match is found by it next time.
fn merge_match(kind: Kind, matching: &Map<String, Value>, fields: &mut Map<String, Value>) {
    for (key, value) in matching {
        if key == "custom_fields" {
            let custom = fields
                .entry("custom_fields")
                .or_insert_with(|| Value::Object(Map::new()));
            if let (Some(custom), Value::Object(parts)) = (custom.as_object_mut(), value) {
                for (name, value) in parts {
                    custom.entry(name.clone()).or_insert_with(|| value.clone());
                }
            }
        } else if writable(kind).contains(&key.as_str()) && key != "address" {
            fields.entry(key.clone()).or_insert_with(|| value.clone());
        }
    }
}

/// Creates a record of `kind` from `fields`, refusing one that lacks what
/// Sell requires.
fn create(
    api: &Api,
    transport: &mut impl Transport,
    kind: Kind,
    fields: Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let has = |key: &str| {
        fields.get(key).is_some_and(|value| {
            value
                .as_str()
                .map_or(!value.is_null(), |text| !text.trim().is_empty())
        })
    };
    let missing = match kind {
        Kind::Contact if fields.get("is_organization") == Some(&Value::Bool(true)) => {
            (!has("name")).then_some("an organization needs name")
        }
        Kind::Contact => (!has("last_name"))
            .then_some("a person needs last_name (or set is_organization: true and name)"),
        Kind::Lead => (!has("last_name") && !has("organization_name"))
            .then_some("a lead needs last_name or organization_name"),
        Kind::Deal if !has("name") => Some("a deal needs name"),
        Kind::Deal => (!has("contact_id"))
            .then_some("a deal needs contact_id, its primary contact (saveRecord a contact first)"),
    };
    if let Some(missing) = missing {
        return Err(invalid(format!("fields: {missing}")));
    }
    let record = one(
        transport,
        api.send(
            Method::Post,
            kind.path(),
            kind.name(),
            Value::Object(fields),
        ),
    )?;
    saved("created", kind, &record)
}

/// Updates the record `id` of `kind` with `fields`.
fn update(
    api: &Api,
    transport: &mut impl Transport,
    kind: Kind,
    id: u64,
    fields: Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    if fields.contains_key("is_organization") {
        return Err(invalid(
            "fields.is_organization is set when a contact is created and cannot change",
        ));
    }
    let path = format!("{}/{id}", kind.path());
    let record = one(
        transport,
        api.send(Method::Put, &path, kind.name(), Value::Object(fields)),
    )?;
    saved("updated", kind, &record)
}

/// `saveRecord`'s answer.
fn saved(action: &str, kind: Kind, record: &Value) -> Result<ToolResponse, Failure> {
    structured(&json!({ "action": action, "type": kind, "record": record }))
}
