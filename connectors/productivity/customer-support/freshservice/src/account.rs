// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The account (who the key signs in as, the agents, groups, departments,
//! statuses, categories and custom fields behind the ids, the workspaces)
//! and solution articles.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Api, Failure, Query, invalid, list, named, paging, pick, plain, tool_error};

/// What marks the signed-in agent among the agent field's choices.
const ME: &str = " (Me)";

/// What marks a deactivated agent among the agent field's choices.
const DEACTIVATED: &str = " (Deactivated)";

/// Article statuses.
const ARTICLE_STATUSES: [(u64, &str); 2] = [(1, "draft"), (2, "published")];

/// getAccount's input: nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Nothing {}

/// Reads the ticket fields (the agents, groups, departments, statuses,
/// sources, categories and custom fields they offer) and the workspaces;
/// a section Freshservice refuses is answered under `errors`.
///
/// # Errors
///
/// [`Failure`] when both sections are refused or a step fails.
pub(crate) fn get(api: &mut Api<'_>, _input: &Nothing) -> Result<ToolResponse, Failure> {
    let fields = api.try_get("/ticket_form_fields")?;
    let workspaces = api.try_get("/workspaces")?;
    let (fields, workspaces) = match (fields, workspaces) {
        (Err(fields), Err(workspaces)) => {
            return Err(tool_error(format!(
                "ticket fields: {fields}; workspaces: {workspaces}"
            )));
        }
        other => other,
    };
    let mut errors = Map::new();
    let mut out = match fields {
        Ok(answer) => ticket_fields(list(answer.get("ticket_fields"))),
        Err(refusal) => {
            errors.insert("ticketFields".into(), refusal.into());
            Map::new()
        }
    };
    let workspaces = match workspaces {
        Ok(answer) => list(answer.get("workspaces"))
            .iter()
            .map(|workspace| Value::Object(pick(workspace, &["id", "name", "primary", "state"])))
            .collect(),
        Err(refusal) => {
            errors.insert("workspaces".into(), refusal.into());
            Vec::new()
        }
    };
    out.insert("workspaces".into(), Value::Array(workspaces));
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&Value::Object(out))
}

/// The choices of the field named `name` among `fields`.
fn choices<'a>(fields: &'a [Value], name: &str) -> &'a [Value] {
    fields
        .iter()
        .find(|field| field["name"] == name)
        .map_or(&[], |field| list(field.get("choices")))
}

/// `{id, name}` for each choice of the field named `name`.
fn id_names(fields: &[Value], name: &str) -> Value {
    choices(fields, name)
        .iter()
        .map(|choice| json!({ "id": choice["id"], "name": choice["value"] }))
        .collect()
}

/// Every category path (`Hardware > Computer > Mac`) under `options`.
fn category_paths(options: &[Value], prefix: &str, out: &mut Vec<Value>) {
    for option in options {
        let name = option["value"].as_str().unwrap_or_default();
        let path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix} > {name}")
        };
        out.push(path.clone().into());
        category_paths(list(option.get("nested_options")), &path, out);
    }
}

/// What the ticket fields say about the account.
fn ticket_fields(fields: &[Value]) -> Map<String, Value> {
    let mut me = Value::Null;
    let agents: Vec<Value> = choices(fields, "agent")
        .iter()
        .map(|choice| {
            let shown = choice["value"].as_str().unwrap_or_default();
            let name = shown.trim_end_matches(ME).trim_end_matches(DEACTIVATED);
            if shown.ends_with(ME) {
                me = json!({ "id": choice["id"], "name": name });
            }
            json!({
                "id": choice["id"],
                "name": name,
                "active": !shown.ends_with(DEACTIVATED),
            })
        })
        .collect();
    let statuses: Vec<Value> = choices(fields, "status")
        .iter()
        .map(|choice| {
            json!({
                "id": choice["id"],
                "name": choice["value"],
                "customerName": choice["requester_display_value"],
            })
        })
        .collect();
    let mut categories = Vec::new();
    category_paths(choices(fields, "category"), "", &mut categories);
    let custom: Vec<Value> = fields
        .iter()
        .filter(|field| field["default_field"] == false)
        .map(|field| {
            let options: Vec<Value> = list(field.get("choices"))
                .iter()
                .map(|choice| choice["value"].clone())
                .collect();
            json!({
                "name": field["name"],
                "label": field["label"],
                "type": field["field_type"],
                "required": field["required_for_agents"],
                "requiredForClosure": field["required_for_closure"],
                "choices": options,
            })
        })
        .collect();
    let mut out = Map::new();
    out.insert("me".into(), me);
    out.insert("agents".into(), Value::Array(agents));
    out.insert("groups".into(), id_names(fields, "group"));
    out.insert("departments".into(), id_names(fields, "department"));
    out.insert("statuses".into(), Value::Array(statuses));
    out.insert("sources".into(), id_names(fields, "source"));
    out.insert("categories".into(), Value::Array(categories));
    out.insert("customFields".into(), Value::Array(custom));
    out
}

/// searchSolutions' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Solutions {
    term: Option<String>,
    id: Option<u64>,
    limit: Option<u64>,
}

/// Finds published solution articles by words, or reads one by id.
///
/// # Errors
///
/// [`Failure`] when the input is refused or a step fails.
pub(crate) fn search_solutions(
    api: &mut Api<'_>,
    input: &Solutions,
) -> Result<ToolResponse, Failure> {
    match (&input.term, input.id) {
        (Some(_), Some(_)) | (None, None) => Err(invalid(
            "give term (words to search for) or id (one article to read)",
        )),
        (None, Some(id)) => {
            if input.limit.is_some() {
                return Err(invalid("limit goes with term"));
            }
            let answer = api.get(&format!("/solutions/articles/{id}"))?;
            structured(&json!({ "total": 1, "articles": [article(api, &answer["article"])] }))
        }
        (Some(term), None) => {
            let (limit, _) = paging(input.limit, None, 10, 30)?;
            let path = Query::default()
                .text("search_term", Some(term.trim()))
                .number("per_page", Some(limit))
                .on("/solutions/articles/search");
            let answer = api.get(&path)?;
            let articles: Vec<Value> = list(answer.get("articles"))
                .iter()
                .map(|record| article(api, record))
                .collect();
            structured(&json!({
                "total": answer["meta"]["total_items"],
                "articles": articles,
            }))
        }
    }
}

/// An article as tools show it: its text, where it is filed, and its
/// address in the self-service portal.
fn article(api: &Api<'_>, record: &Value) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), record["id"].clone());
    out.insert("title".into(), record["title"].clone());
    out.insert(
        "text".into(),
        plain(record, "description_text", "description"),
    );
    out.insert("status".into(), named(&ARTICLE_STATUSES, &record["status"]));
    out.extend(pick(
        record,
        &[
            "folder_id",
            "folder_name",
            "category_id",
            "category_name",
            "tags",
            "keywords",
            "views",
            "thumbs_up",
            "thumbs_down",
            "updated_at",
        ],
    ));
    out.insert(
        "url".into(),
        api.web_url("support/solutions/articles", &record["id"]),
    );
    Value::Object(out)
}
