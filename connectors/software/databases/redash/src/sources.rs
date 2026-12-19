// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Data sources, and one source's tables and columns for writing SQL.

use super::jobs::{DEFAULT_WAIT, End, MAX_WAIT, wait_for};
use super::{
    Client, Failure, Id, Map, Query, Transport, Value, bounded, flag, json, list, optional, put,
};
use serde::Deserialize;

/// The most tables a schema answer lists.
const MAX_TABLES: u64 = 1000;

/// What `listDataSources` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListDataSources {
    data_source_id: Option<Id>,
    search: Option<String>,
    refresh: Option<bool>,
    max_tables: Option<u64>,
    wait_seconds: Option<u64>,
}

/// Lists the data sources and, with `dataSourceId`, that source's tables
/// and columns.
pub(crate) fn list_data_sources<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListDataSources,
) -> Result<Map<String, Value>, Failure> {
    let max_tables = bounded("maxTables", input.max_tables, 100, 1, MAX_TABLES)?;
    let wait = bounded("waitSeconds", input.wait_seconds, DEFAULT_WAIT, 0, MAX_WAIT)?;
    let id = input
        .data_source_id
        .as_ref()
        .map(|id| id.number("dataSourceId"))
        .transpose()?;
    let answer = client.get("data_sources", &Query::new())?;
    let sources: Vec<Value> = list(&answer).iter().map(source_of).collect();
    let mut out = Map::new();
    out.insert("dataSources".into(), Value::Array(sources));
    let Some(id) = id else {
        return Ok(out);
    };
    let mut query = Query::new();
    if input.refresh == Some(true) {
        query.push(("refresh", "true".to_owned()));
    }
    let answer = client.get(&format!("data_sources/{id}/schema"), &query)?;
    let mut schema = Map::new();
    schema.insert("dataSourceId".into(), json!(id));
    if let Some(tables) = answer["schema"].as_array() {
        schema.extend(tables_of(tables, input.search.as_ref(), max_tables));
    } else if answer["job"].is_object() {
        match wait_for(client, &answer["job"], wait)? {
            End::Done(job) => {
                schema.extend(tables_of(
                    list(&job["result"]),
                    input.search.as_ref(),
                    max_tables,
                ));
            }
            End::Failed(error) => {
                schema.insert("error".into(), json!(error));
            }
            End::Pending(pending) => schema.extend(pending),
        }
    } else {
        let error = &answer["error"];
        let text = error["message"]
            .as_str()
            .map_or_else(|| error.to_string(), str::to_owned);
        schema.insert("error".into(), json!(text));
    }
    out.insert("schema".into(), Value::Object(schema));
    Ok(out)
}

/// A data source: what it is and whether queries may run on it.
fn source_of(source: &Value) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), source["id"].clone());
    put(&mut out, "name", &source["name"]);
    put(&mut out, "type", &source["type"]);
    put(&mut out, "syntax", &source["syntax"]);
    out.insert("paused".into(), json!(flag(&source["paused"])));
    put(&mut out, "pauseReason", &source["pause_reason"]);
    out.insert("viewOnly".into(), json!(flag(&source["view_only"])));
    Value::Object(out)
}

/// The tables of a schema whose name, or a column's, holds `search` (case
/// ignored), the first `max` of them, each column as `name (type)`.
fn tables_of(tables: &[Value], search: Option<&String>, max: u64) -> Map<String, Value> {
    let search = optional(search).map(|text| text.to_lowercase());
    let matches = |name: &Value| {
        name.as_str().is_some_and(|name| {
            search
                .as_ref()
                .is_none_or(|search| name.to_lowercase().contains(search.as_str()))
        })
    };
    let found: Vec<&Value> = tables
        .iter()
        .filter(|table| {
            matches(&table["name"])
                || list(&table["columns"])
                    .iter()
                    .any(|column| matches(&column["name"]) || matches(column))
        })
        .collect();
    let shown = usize::try_from(max).unwrap_or(usize::MAX).min(found.len());
    let listed: Vec<Value> = found[..shown]
        .iter()
        .map(|table| {
            let columns: Vec<String> = list(&table["columns"])
                .iter()
                .map(|column| match column {
                    Value::String(name) => name.clone(),
                    column => {
                        let name = column["name"].as_str().unwrap_or_default();
                        match column["type"].as_str() {
                            Some(kind) => format!("{name} ({kind})"),
                            None => name.to_owned(),
                        }
                    }
                })
                .collect();
            json!({ "name": table["name"], "columns": columns })
        })
        .collect();
    let mut out = Map::new();
    out.insert("tableCount".into(), json!(tables.len()));
    out.insert("matched".into(), json!(found.len()));
    out.insert("truncated".into(), json!(shown < found.len()));
    out.insert("tables".into(), Value::Array(listed));
    out
}
