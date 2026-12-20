// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Assets (the CMDB): found by name, serial number or asset tag, filtered
//! by type, state, user, department or location, listed, or read with
//! their type's fields.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::people::user;
use crate::{
    Api, FILTER_PAGE, Failure, Query, Ref, filter_page, filter_query, invalid, list, next_page,
    paging, pick, quoted, text_of,
};

/// Asset filters answer at most 40 pages.
const ASSET_PAGES: u64 = 40;

/// findAssets' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Find {
    id: Option<u64>,
    name: Option<String>,
    serial_number: Option<String>,
    asset_tag: Option<String>,
    asset_type: Option<u64>,
    state: Option<String>,
    user: Option<Ref>,
    department: Option<u64>,
    location: Option<u64>,
    query: Option<String>,
    workspace: Option<u64>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// An asset as tools show it.
fn asset(record: &Value) -> Map<String, Value> {
    let mut out = pick(
        record,
        &[
            "display_id",
            "id",
            "name",
            "asset_tag",
            "asset_type_id",
            "impact",
            "usage_type",
            "user_id",
            "agent_id",
            "group_id",
            "department_id",
            "location_id",
            "assigned_on",
        ],
    );
    out.insert(
        "description".into(),
        record["description"]
            .as_str()
            .map_or(Value::Null, |text| text_of(text).into()),
    );
    out.extend(pick(record, &["workspace_id", "created_at", "updated_at"]));
    out
}

/// The search condition findAssets' input asks: by name, serial number
/// or asset tag, at most one.
fn search_term(input: &Find) -> Result<Option<String>, Failure> {
    let given: Vec<String> = [
        ("name", &input.name),
        ("serial_number", &input.serial_number),
        ("asset_tag", &input.asset_tag),
    ]
    .into_iter()
    .filter_map(|(field, value)| {
        value
            .as_ref()
            .map(|value| format!("{field}:{}", quoted(value)))
    })
    .collect();
    match given.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.clone())),
        _ => Err(invalid(
            "search by one of name, serialNumber or assetTag at a time",
        )),
    }
}

/// Finds assets: one by display id, by search and filter, or the list.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn find(api: &mut Api<'_>, input: &Find) -> Result<ToolResponse, Failure> {
    let search = search_term(input)?;
    let mut terms = Vec::new();
    for (field, value) in [
        ("asset_type_id", input.asset_type),
        ("department_id", input.department),
        ("location_id", input.location),
    ] {
        if let Some(value) = value {
            terms.push(format!("{field}:{value}"));
        }
    }
    if let Some(state) = &input.state {
        terms.push(format!("asset_state:{}", quoted(state)));
    }
    if let Some(id) = input.id {
        if search.is_some() || !terms.is_empty() || input.user.is_some() || input.query.is_some() {
            return Err(invalid(
                "id reads one asset: leave out the search and filter fields",
            ));
        }
        let answer = api.get(&format!("/assets/{id}?include=type_fields"))?;
        let record = &answer["asset"];
        let mut out = asset(record);
        out.insert("typeFields".into(), record["type_fields"].clone());
        return structured(&json!({ "assets": [out], "nextPage": null }));
    }
    if let Some(query) = &input.query {
        terms.push(format!("({})", query.trim()));
    }
    let filtered = !terms.is_empty() || input.user.is_some();
    let listed = !filtered && search.is_none();
    let (limit, page) = if listed {
        paging(input.limit, input.page, 30, 100)?
    } else {
        let pages = filtered.then_some(ASSET_PAGES);
        (
            FILTER_PAGE,
            filter_page("assets", input.limit, input.page, pages)?,
        )
    };
    if let Some(who) = &input.user {
        terms.insert(0, format!("user_id:{}", user(api, who)?));
    }
    if filtered && let Some(workspace) = input.workspace {
        terms.push(format!("workspace_id:{workspace}"));
    }
    let search = match &search {
        Some(term) => Some(filter_query("assets", std::slice::from_ref(term))?),
        None => None,
    };
    let filter = if terms.is_empty() {
        None
    } else {
        Some(filter_query("assets", &terms)?)
    };
    let path = Query::default()
        .raw("search", search)
        .raw("filter", filter.clone())
        .number("workspace_id", input.workspace.filter(|_| filter.is_none()))
        .number("per_page", listed.then_some(limit))
        .number("page", Some(page))
        .on("/assets");
    let (answer, next) = api.get_page(&path)?;
    let found = list(answer.get("assets"));
    let more = next || u64::try_from(found.len()).unwrap_or_default() >= limit;
    let assets: Vec<Value> = found
        .iter()
        .map(|record| Value::Object(asset(record)))
        .collect();
    structured(&json!({ "assets": assets, "nextPage": next_page(more, page) }))
}
