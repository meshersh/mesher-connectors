// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The account behind the ids (the signed-in agent, agents, groups,
//! statuses, ticket types and custom fields) and the solution articles.

use mesher_connectors_kit::{encode, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::tickets::plain;
use crate::{Api, Failure, invalid, list, named, paging};

/// Solution article statuses.
const ARTICLE_STATUSES: [(u64, &str); 2] = [(1, "draft"), (2, "published")];

/// getAccount's input: nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Nothing {}

/// Reads who the key signs in as, the agents and groups, and the ticket
/// fields (statuses, types, sources, custom fields); a section Freshdesk
/// refuses is answered under `errors`.
///
/// # Errors
///
/// [`Failure`] when the signed-in agent cannot be read or a step fails.
pub(crate) fn get(api: &mut Api<'_>, _input: &Nothing) -> Result<ToolResponse, Failure> {
    let me = api.get("/agents/me")?;
    let mut errors = Map::new();
    let mut section = |name: &str, answer: Result<Value, String>| match answer {
        Ok(value) => value,
        Err(refusal) => {
            errors.insert(name.into(), refusal.into());
            Value::Array(Vec::new())
        }
    };
    let agents = section("agents", api.try_get("/agents?per_page=100")?);
    let groups = section("groups", api.try_get("/groups?per_page=100")?);
    let fields = section("ticketFields", api.try_get("/ticket_fields")?);
    let mut out = Map::new();
    out.insert(
        "me".into(),
        json!({
            "id": me["id"],
            "name": me["contact"]["name"],
            "email": me["contact"]["email"],
            "groupIds": me["group_ids"],
        }),
    );
    let agents: Vec<Value> = list(Some(&agents))
        .iter()
        .map(|agent| {
            json!({
                "id": agent["id"],
                "name": agent["contact"]["name"],
                "email": agent["contact"]["email"],
                "available": agent["available"],
                "occasional": agent["occasional"],
            })
        })
        .collect();
    out.insert("agents".into(), Value::Array(agents));
    let groups: Vec<Value> = list(Some(&groups))
        .iter()
        .map(|group| json!({ "id": group["id"], "name": group["name"], "description": group["description"] }))
        .collect();
    out.insert("groups".into(), Value::Array(groups));
    out.extend(ticket_fields(list(Some(&fields))));
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&Value::Object(out))
}

/// The statuses, ticket types, sources and custom fields of the ticket
/// fields.
fn ticket_fields(fields: &[Value]) -> Map<String, Value> {
    let mut statuses = Vec::new();
    let mut types = Value::Array(Vec::new());
    let mut sources = Vec::new();
    let mut custom = Vec::new();
    for field in fields {
        let choices = field["choices"].as_object().into_iter().flatten();
        match field["name"].as_str().unwrap_or_default() {
            "status" => statuses.extend(choices.map(|(id, labels)| {
                json!({
                    "id": id.parse::<u64>().unwrap_or_default(),
                    "name": labels[0],
                    "customerLabel": labels[1],
                })
            })),
            "ticket_type" => types = field["choices"].clone(),
            "source" => {
                sources.extend(choices.map(|(name, id)| json!({ "id": id, "name": name })));
            }
            _ if field["default"] == false => custom.push(json!({
                "name": field["name"],
                "label": field["label"],
                "type": field["type"],
                "choices": field["choices"],
                "requiredForClosure": field["required_for_closure"],
            })),
            _ => {}
        }
    }
    let mut out = Map::new();
    out.insert("statuses".into(), Value::Array(statuses));
    out.insert("ticketTypes".into(), types);
    out.insert("sources".into(), Value::Array(sources));
    out.insert("customFields".into(), Value::Array(custom));
    out
}

/// searchSolutions' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SearchSolutions {
    term: Option<String>,
    id: Option<u64>,
    limit: Option<u64>,
}

/// Finds solution articles by words, or reads one by id.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn search_solutions(
    api: &mut Api<'_>,
    input: &SearchSolutions,
) -> Result<ToolResponse, Failure> {
    let (count, found) = match (&input.term, input.id) {
        (Some(term), None) if !term.trim().is_empty() => {
            let (limit, _) = paging(input.limit, None, 10, 30)?;
            let answer = api.get(&format!("/search/solutions?term={}", encode(term.trim())))?;
            let matches = list(Some(&answer));
            let shown = matches
                .iter()
                .take(usize::try_from(limit).unwrap_or(usize::MAX))
                .cloned()
                .collect();
            (matches.len(), shown)
        }
        (None, Some(id)) if input.limit.is_none() => {
            (1, vec![api.get(&format!("/solutions/articles/{id}"))?])
        }
        _ => {
            return Err(invalid(
                "give a term (words to find) or an article's id, not both; limit goes with a term",
            ));
        }
    };
    let articles: Vec<Value> = found.iter().map(|record| article(api, record)).collect();
    structured(&json!({ "count": count, "articles": articles }))
}

/// The name of the last `kind` (`category`, `folder`) in an article's
/// `hierarchy`.
fn ancestor(record: &Value, kind: &str) -> Value {
    list(record.get("hierarchy"))
        .iter()
        .rev()
        .find(|level| level["type"] == kind)
        .map_or(Value::Null, |level| level["data"]["name"].clone())
}

/// A solution article as tools show it.
fn article(api: &Api<'_>, record: &Value) -> Value {
    let name = |key: &str, kind: &str| match &record[key] {
        Value::String(name) => Value::from(name.clone()),
        _ => ancestor(record, kind),
    };
    let id = &record["id"];
    json!({
        "id": id,
        "title": record["title"],
        "status": named(&ARTICLE_STATUSES, &record["status"]),
        "category": { "id": record["category_id"], "name": name("category_name", "category") },
        "folder": { "id": record["folder_id"], "name": name("folder_name", "folder") },
        "text": plain(record, "description_text", "description"),
        "tags": record["tags"],
        "updatedAt": record["updated_at"],
        "url": format!("{}/support/solutions/articles/{id}", api.base),
        "agentUrl": format!("{}/a/solutions/articles/{id}", api.base),
    })
}
