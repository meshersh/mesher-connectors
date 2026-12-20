// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: pushRows, defineDataset, deleteDataset and checkKey.

use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::schema::{Schema, dataset_id, describe, schema};
use crate::{Api, Refusal, invalid, tool_error};

/// The most rows one request takes.
pub(crate) const ROWS_PER_REQUEST: usize = 500;

/// The most rows a dataset keeps, and so one call takes.
pub(crate) const MAX_ROWS: usize = 5000;

/// How rows reach the dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Mode {
    /// Added to the rows there (merged into rows with the same unique key).
    Append,
    /// In place of every row there.
    Replace,
}

/// pushRows' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Push {
    dataset: String,
    mode: Mode,
    rows: Vec<Map<String, Value>>,
    fields: Option<Map<String, Value>>,
    #[serde(default)]
    unique_by: Vec<String>,
    delete_by: Option<String>,
}

/// defineDataset's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Define {
    dataset: String,
    fields: Map<String, Value>,
    #[serde(default)]
    unique_by: Vec<String>,
    #[serde(default)]
    recreate: bool,
}

/// deleteDataset's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Delete {
    dataset: String,
}

/// checkKey's input: nothing.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Check {}

/// What a 409 to a definition means, and what to do.
const CONFLICT: &str = "The dataset exists with other fields: call defineDataset with recreate \
                        true to delete it (with its rows) and create it with these fields, or \
                        give the fields it has";

/// Adds rows to a dataset or replaces them, defining it first when
/// `fields` are given; more than 500 rows go in several requests.
///
/// # Errors
///
/// [`Failure::Connector`] for input Geckoboard would refuse, before
/// anything is sent; a tool error quoting Geckoboard, with the rows already
/// sent, when it refuses.
pub(crate) fn push_rows(api: &mut Api<'_>, input: &Push) -> Result<ToolResponse, Failure> {
    let id = dataset_id(&input.dataset)?;
    let schema = checked(input)?;
    let mut requests = 0;
    if let Some(schema) = &schema {
        api.send(
            Method::Put,
            &format!("/datasets/{id}"),
            Some(&schema.body()),
        )?
        .map_err(definition_refused)?;
        requests += 1;
    }
    let path = format!("/datasets/{id}/data");
    let total = input.rows.len();
    let mut chunks: Vec<&[Map<String, Value>]> = input.rows.chunks(ROWS_PER_REQUEST).collect();
    if chunks.is_empty() {
        chunks.push(&[]);
    }
    let mut sent = 0;
    for (n, chunk) in chunks.into_iter().enumerate() {
        let method = if input.mode == Mode::Replace && n == 0 {
            Method::Put
        } else {
            Method::Post
        };
        let mut body = Map::new();
        body.insert("data".into(), json!(chunk));
        if let Some(delete_by) = &input.delete_by {
            body.insert("delete_by".into(), Value::from(delete_by.trim()));
        }
        if let Err((_, text)) = api.send(method, &path, Some(&Value::Object(body)))? {
            return Err(tool_error(progress(input.mode, sent, total, &text)));
        }
        requests += 1;
        sent += chunk.len();
    }
    structured(&json!({
        "dataset": id,
        "mode": input.mode,
        "rowsSent": sent,
        "requests": requests,
        "defined": schema.is_some(),
    }))
}

/// pushRows' input checked: the definition its `fields` make (none when
/// left out) and its rows against them.
fn checked(input: &Push) -> Result<Option<Schema>, Failure> {
    let total = input.rows.len();
    if total > MAX_ROWS {
        return Err(invalid(format!(
            "rows has {total} rows, and a dataset keeps at most {MAX_ROWS}: send fewer"
        )));
    }
    if total == 0 && input.mode == Mode::Append {
        return Err(invalid(
            "rows is empty, so there is nothing to append (mode replace with no rows clears the \
             dataset)",
        ));
    }
    if input.delete_by.is_some() && input.mode == Mode::Replace {
        return Err(invalid("deleteBy goes with mode append only"));
    }
    let Some(fields) = &input.fields else {
        if !input.unique_by.is_empty() {
            return Err(invalid(
                "uniqueBy is part of the dataset's definition: give it with fields",
            ));
        }
        return Ok(None);
    };
    let schema = schema(fields, &input.unique_by)?;
    if let Some(delete_by) = &input.delete_by {
        schema.check_delete_by(delete_by.trim())?;
    }
    schema.check_rows(&input.rows)?;
    Ok(Some(schema))
}

/// The refusal of a data request after `sent` of `total` rows went in.
fn progress(mode: Mode, sent: usize, total: usize, text: &str) -> String {
    if sent == 0 {
        return text.to_owned();
    }
    let last = sent - 1;
    match mode {
        Mode::Append => format!(
            "{text}. Rows 0 to {last} ({sent} of {total}) were already added: send only the rows \
             from {sent} on"
        ),
        Mode::Replace => format!(
            "{text}. The dataset was already replaced with rows 0 to {last} ({sent} of {total}): \
             send the rows from {sent} on with mode append"
        ),
    }
}

/// A refused definition, with what to do about a conflict.
fn definition_refused((status, text): Refusal) -> Failure {
    if status == 409 {
        tool_error(format!("{text}. {CONFLICT}"))
    } else {
        tool_error(text)
    }
}

/// Finds the dataset with these fields or creates it; with `recreate`, a
/// dataset that has other fields is deleted and created again.
///
/// # Errors
///
/// [`Failure::Connector`] for a definition Geckoboard would refuse; a tool
/// error quoting Geckoboard when it refuses.
pub(crate) fn define_dataset(api: &mut Api<'_>, input: &Define) -> Result<ToolResponse, Failure> {
    let id = dataset_id(&input.dataset)?;
    let body = schema(&input.fields, &input.unique_by)?.body();
    let path = format!("/datasets/{id}");
    let (answer, recreated) = match api.send(Method::Put, &path, Some(&body))? {
        Ok(answer) => (answer, false),
        Err((409, _)) if input.recreate => {
            api.send(Method::Delete, &path, None)?
                .map_err(|(_, text)| tool_error(text))?;
            let answer = api
                .send(Method::Put, &path, Some(&body))?
                .map_err(|(_, text)| {
                    tool_error(format!(
                        "{text}. The old dataset {id} and its rows were already deleted: call \
                     defineDataset again, without recreate"
                    ))
                })?;
            (answer, true)
        }
        Err(refusal) => return Err(definition_refused(refusal)),
    };
    let mut out = describe(&answer, id);
    out.insert("recreated".into(), Value::from(recreated));
    structured(&out)
}

/// Deletes a dataset and its rows.
///
/// # Errors
///
/// [`Failure::Connector`] for an id Geckoboard would refuse; a tool error
/// quoting Geckoboard when it refuses.
pub(crate) fn delete_dataset(api: &mut Api<'_>, input: &Delete) -> Result<ToolResponse, Failure> {
    let id = dataset_id(&input.dataset)?;
    api.send(Method::Delete, &format!("/datasets/{id}"), None)?
        .map_err(|(_, text)| tool_error(text))?;
    structured(&json!({ "dataset": id, "deleted": true }))
}

/// Checks the API key: valid, or refused and why.
///
/// # Errors
///
/// A tool error quoting Geckoboard when it refuses for another reason.
pub(crate) fn check_key(api: &mut Api<'_>, _input: &Check) -> Result<ToolResponse, Failure> {
    match api.send(Method::Get, "/", None)? {
        Ok(_) => structured(&json!({ "valid": true })),
        Err((401, reason)) => structured(&json!({ "valid": false, "reason": reason })),
        Err((_, text)) => Err(tool_error(text)),
    }
}
