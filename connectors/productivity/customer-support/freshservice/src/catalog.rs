// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The service catalog: items found by words or category, read with the
//! fields their request form asks, and requested (a service request) for
//! oneself or someone else.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::tickets::summary;
use crate::{Api, Failure, Query, Ref, choose, invalid, list, next_page, paging, pick, text_of};

/// The most items a catalog page holds.
const CATALOG_PAGE: u64 = 30;

/// A catalog item as lists show it.
fn item(record: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("displayId".into(), record["display_id"].clone());
    out.extend(pick(record, &["name", "short_description", "category_id"]));
    out.insert("cost".into(), record["cost"].clone());
    out.insert("deliveryTimeHours".into(), record["delivery_time"].clone());
    out.extend(pick(record, &["allow_quantity", "workspace_id"]));
    out.insert(
        "published".into(),
        Value::Bool(record["visibility"].as_u64() == Some(2)),
    );
    out
}

/// A field of an item's request form as tools show it.
fn form_field(field: &Value) -> Value {
    let choices: Vec<Value> = list(field.get("choices"))
        .iter()
        .map(|choice| choice["value"].clone())
        .collect();
    json!({
        "name": field["name"],
        "label": field["label"],
        "type": field["field_type"],
        "required": field["required"],
        "choices": choices,
    })
}

/// findCatalogItems' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    id: Option<u64>,
    term: Option<String>,
    category: Option<Ref>,
    workspace: Option<u64>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds catalog items by words or category, lists them, or reads one
/// with its request form.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn find(api: &mut Api<'_>, input: &Find) -> Result<ToolResponse, Failure> {
    if let Some(id) = input.id {
        if input.term.is_some() || input.category.is_some() {
            return Err(invalid("id reads one item: leave out term and category"));
        }
        let answer = api.get(&format!("/service_catalog/items/{id}"))?;
        return structured(
            &json!({ "items": [detail(&answer["service_item"])], "nextPage": null }),
        );
    }
    if input.term.is_some() && input.category.is_some() {
        return Err(invalid(
            "give term (words) or category, not both: the catalog search takes words only",
        ));
    }
    let (limit, page) = paging(input.limit, input.page, CATALOG_PAGE, CATALOG_PAGE)?;
    let path = match (&input.term, &input.category) {
        (Some(term), _) => Query::default()
            .text("search_term", Some(term.trim()))
            .number("workspace_id", input.workspace)
            .number("per_page", Some(limit))
            .number("page", Some(page))
            .on("/service_catalog/items/search"),
        (None, category) => {
            let category = match category {
                Some(which) => Some(category_id(api, which, input.workspace)?),
                None => None,
            };
            Query::default()
                .number("category_id", category)
                .number("workspace_id", input.workspace)
                .number("per_page", Some(limit))
                .number("page", Some(page))
                .on("/service_catalog/items")
        }
    };
    let (answer, next) = api.get_page(&path)?;
    let found = list(answer.get("service_items"));
    let more = next || u64::try_from(found.len()).unwrap_or_default() >= limit;
    let items: Vec<Value> = found
        .iter()
        .map(|record| Value::Object(item(record)))
        .collect();
    structured(&json!({ "items": items, "nextPage": next_page(more, page) }))
}

/// An item with its description, request form and bundled items.
fn detail(record: &Value) -> Value {
    let mut out = item(record);
    out.insert(
        "description".into(),
        record["description"]
            .as_str()
            .map_or(Value::Null, |html| text_of(html).into()),
    );
    out.extend(pick(record, &["allow_attachments", "is_bundle"]));
    let fields: Vec<Value> = list(record.get("custom_fields"))
        .iter()
        .map(form_field)
        .collect();
    out.insert("fields".into(), Value::Array(fields));
    let children: Vec<Value> = list(record.get("child_items"))
        .iter()
        .map(|child| json!({ "displayId": child["display_id"], "name": child["name"] }))
        .collect();
    out.insert("childItems".into(), Value::Array(children));
    Value::Object(out)
}

/// The catalog category `which` names: an id, or a name.
fn category_id(api: &mut Api<'_>, which: &Ref, workspace: Option<u64>) -> Result<u64, Failure> {
    let name = match which.resolve() {
        Ok(id) => return Ok(id),
        Err(name) => name,
    };
    let answer = api.get(
        &Query::default()
            .number("workspace_id", workspace)
            .on("/service_catalog/categories"),
    )?;
    let matching: Vec<Value> = list(answer.get("service_categories"))
        .iter()
        .filter(|category| {
            category["name"]
                .as_str()
                .unwrap_or_default()
                .to_ascii_lowercase()
                .contains(&name.to_ascii_lowercase())
        })
        .cloned()
        .collect();
    let found = choose("catalog category", &name, &matching, "name", "id")?;
    Ok(found["id"].as_u64().unwrap_or_default())
}

/// requestCatalogItem's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Request {
    item: Ref,
    email: Option<String>,
    requested_for: Option<String>,
    quantity: Option<u64>,
    custom_fields: Option<Map<String, Value>>,
    workspace: Option<u64>,
}

/// Places a request for a catalog item named by display id or name: a
/// service request.
///
/// # Errors
///
/// [`Failure`] when the input is refused, the name matches no item or
/// several, or a step fails.
pub(crate) fn request(api: &mut Api<'_>, input: &Request) -> Result<ToolResponse, Failure> {
    if input.quantity == Some(0) {
        return Err(invalid("quantity counts from 1"));
    }
    for (field, email) in [
        ("email", &input.email),
        ("requestedFor", &input.requested_for),
    ] {
        if email.as_ref().is_some_and(|email| !email.contains('@')) {
            return Err(invalid(format!("{field} takes an email address")));
        }
    }
    let (display_id, name) = match input.item.resolve() {
        Ok(id) => (id, Value::Null),
        Err(name) => {
            let answer = api.get(
                &Query::default()
                    .text("search_term", Some(&name))
                    .number("workspace_id", input.workspace)
                    .on("/service_catalog/items/search"),
            )?;
            let found = choose(
                "catalog item",
                &name,
                list(answer.get("service_items")),
                "name",
                "display_id",
            )?;
            (
                found["display_id"].as_u64().unwrap_or_default(),
                found["name"].clone(),
            )
        }
    };
    let mut body = Map::new();
    let given = [
        ("email", input.email.clone().map(Value::from)),
        (
            "requested_for",
            input.requested_for.clone().map(Value::from),
        ),
        ("quantity", input.quantity.map(Value::from)),
        (
            "custom_fields",
            input.custom_fields.clone().map(Value::Object),
        ),
        ("workspace_id", input.workspace.map(Value::from)),
    ];
    body.extend(
        given
            .into_iter()
            .filter_map(|(key, value)| Some((key.to_owned(), value?))),
    );
    let answer = api.write(
        Method::Post,
        &format!("/service_catalog/items/{display_id}/place_request"),
        &Value::Object(body),
    )?;
    let request = &answer["service_request"];
    let mut out = summary(api, request);
    out.insert(
        "approvalStatus".into(),
        request["approval_status_name"].clone(),
    );
    out.insert(
        "item".into(),
        json!({ "displayId": display_id, "name": name }),
    );
    structured(&Value::Object(out))
}
