// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Runs of saved and ad-hoc queries. Redash answers a run with a cached
//! result or a job; a job is checked with growing pauses until it ends or
//! the call's time is up, then its result is read.

use super::{
    Client, Failure, Id, MAX_ERROR_CHARS, Map, PROVIDER, Query, Transport, Value, api_error,
    bounded, cut, encode, invalid, json, list, optional, put, upstream,
};
use serde::Deserialize;

/// The longest a call waits for jobs, in seconds.
pub(crate) const MAX_WAIT: u64 = 240;

/// How long a call waits for jobs unless told otherwise.
pub(crate) const DEFAULT_WAIT: u64 = 60;

/// The most rows a run answers.
const MAX_ROWS: u64 = 1000;

/// How many rows a run answers unless told otherwise.
const DEFAULT_ROWS: u64 = 100;

/// The pauses between checks of a job, in seconds; the last one repeats.
const PAUSES: [u64; 5] = [1, 1, 2, 3, 5];

/// What `runQuery` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RunQuery {
    query_id: Option<Id>,
    data_source_id: Option<Id>,
    sql: Option<String>,
    parameters: Option<Map<String, Value>>,
    max_age: Option<i64>,
    max_rows: Option<u64>,
    wait_seconds: Option<u64>,
    job_id: Option<String>,
}

/// How a job ended, or that it has not yet.
pub(crate) enum End {
    /// It finished: the job, with its `result` and `query_result_id`.
    Done(Value),
    /// It failed or was cancelled: why.
    Failed(String),
    /// It still waits or runs: its `status`, `jobId` and `waitedSeconds`.
    Pending(Map<String, Value>),
}

/// Where a run got to.
pub(crate) enum Outcome {
    /// Its result, and whether Redash answered it from its cache.
    Rows(Value, bool),
    /// Why it failed.
    Failed(String),
    /// It still waits or runs.
    Pending(Map<String, Value>),
}

/// Runs a saved query (its saved parameter values filled in) or an ad-hoc
/// one, or goes on waiting for `jobId`, and answers the rows.
pub(crate) fn run_query<T: Transport>(
    client: &mut Client<'_, T>,
    input: &RunQuery,
) -> Result<Map<String, Value>, Failure> {
    let rows = bounded("maxRows", input.max_rows, DEFAULT_ROWS, 1, MAX_ROWS)?;
    let wait = bounded("waitSeconds", input.wait_seconds, DEFAULT_WAIT, 0, MAX_WAIT)?;
    let max_age = input.max_age.unwrap_or(0);
    if max_age < -1 {
        return Err(invalid(format!(
            "maxAge must be -1 (any cached result), 0 (run now) or a number of seconds, not \
             {max_age}"
        )));
    }
    let sql = optional(input.sql.as_ref());
    if let Some(job) = optional(input.job_id.as_ref()) {
        if input.query_id.is_some()
            || input.data_source_id.is_some()
            || sql.is_some()
            || input.parameters.is_some()
            || input.max_age.is_some()
        {
            return Err(invalid(
                "give jobId alone (with maxRows and waitSeconds) to go on waiting for a run, or \
                 a new run without it",
            ));
        }
        let first = client.get(&format!("jobs/{}", encode(&job)), &Query::new())?;
        let started = json!({ "job": first["job"] });
        return finish_run(client, &started, wait, rows, Map::new());
    }
    match (&input.query_id, sql) {
        (Some(id), None) => {
            if input.data_source_id.is_some() {
                return Err(invalid(
                    "dataSourceId goes with sql: a saved query runs on its own data source",
                ));
            }
            let id = id.number("queryId")?;
            let query = client.get(&format!("queries/{id}"), &Query::new())?;
            let values = values(&query, input.parameters.as_ref()).map_err(invalid)?;
            let body = json!({ "parameters": values, "max_age": max_age });
            let started = client.post(&format!("queries/{id}/results"), &body)?;
            let mut context = Map::new();
            context.insert("queryId".into(), json!(id));
            put(&mut context, "queryName", &query["name"]);
            if !values.is_empty() {
                context.insert("parameters".into(), Value::Object(values));
            }
            finish_run(client, &started, wait, rows, context)
        }
        (None, Some(sql)) => {
            let Some(source) = &input.data_source_id else {
                return Err(invalid(
                    "sql needs dataSourceId: listDataSources gives the ids",
                ));
            };
            let source = source.number("dataSourceId")?;
            let mut body = json!({ "data_source_id": source, "query": sql, "max_age": max_age });
            if let Some(parameters) = &input.parameters {
                body["parameters"] = Value::Object(parameters.clone());
            }
            let started = client.post("query_results", &body)?;
            let mut context = Map::new();
            context.insert("dataSourceId".into(), json!(source));
            finish_run(client, &started, wait, rows, context)
        }
        (Some(_), Some(_)) => Err(invalid(
            "give queryId (a saved query) or sql with dataSourceId (an ad-hoc query), not both",
        )),
        (None, None) => Err(invalid(
            "give queryId (a saved query: listQueries finds it), or sql with dataSourceId (an \
             ad-hoc query), or jobId to go on waiting for a run",
        )),
    }
}

/// The answer to a run Redash `started`: its rows, its job while it runs,
/// or a tool error when it failed; `context` says which run it is.
fn finish_run<T: Transport>(
    client: &mut Client<'_, T>,
    started: &Value,
    wait: u64,
    rows: u64,
    context: Map<String, Value>,
) -> Result<Map<String, Value>, Failure> {
    let mut out = Map::new();
    out.insert("status".into(), json!("done"));
    out.extend(context);
    match follow(client, started, wait)? {
        Outcome::Rows(result, cached) => {
            out.insert("fromCache".into(), json!(cached));
            out.extend(rows_of(&result, rows));
            Ok(out)
        }
        Outcome::Pending(pending) => {
            out.extend(pending);
            Ok(out)
        }
        Outcome::Failed(error) => Err(api_error(format!(
            "{PROVIDER} could not run the query: {}",
            cut(&error, MAX_ERROR_CHARS)
        ))),
    }
}

/// Where the run Redash `started` gets to by `deadline` (seconds this call
/// has waited): a result, read once its job is done, a failure or a job
/// still running.
///
/// # Errors
///
/// [`Failure`] when a request fails or Redash refuses it.
pub(crate) fn follow<T: Transport>(
    client: &mut Client<'_, T>,
    started: &Value,
    deadline: u64,
) -> Result<Outcome, Failure> {
    if started["query_result"].is_object() {
        return Ok(Outcome::Rows(started["query_result"].clone(), true));
    }
    match wait_for(client, &started["job"], deadline)? {
        End::Done(job) => {
            let id = job["query_result_id"].as_u64().unwrap_or_default();
            let answer = client.get(&format!("query_results/{id}"), &Query::new())?;
            Ok(Outcome::Rows(answer["query_result"].clone(), false))
        }
        End::Failed(error) => Ok(Outcome::Failed(error)),
        End::Pending(pending) => Ok(Outcome::Pending(pending)),
    }
}

/// Checks `job` until it ends or this call has waited `deadline` seconds.
///
/// # Errors
///
/// [`Failure`] when a check fails, or the job has no status.
pub(crate) fn wait_for<T: Transport>(
    client: &mut Client<'_, T>,
    job: &Value,
    deadline: u64,
) -> Result<End, Failure> {
    let id = job["id"].as_str().unwrap_or_default().to_owned();
    let mut job = job.clone();
    let mut step = 0;
    loop {
        let Some(status) = job["status"].as_i64() else {
            return Err(upstream("a run with neither a result nor a job"));
        };
        match status {
            3 => return Ok(End::Done(job)),
            4 | 5 => return Ok(End::Failed(error_text(&job["error"]))),
            _ if client.waited >= deadline => {
                let mut pending = Map::new();
                let state = if status == 2 { "running" } else { "queued" };
                pending.insert("status".into(), json!(state));
                pending.insert("jobId".into(), json!(id));
                pending.insert("waitedSeconds".into(), json!(client.waited));
                return Ok(End::Pending(pending));
            }
            _ => {}
        }
        let seconds = PAUSES[step.min(PAUSES.len() - 1)].min(deadline - client.waited);
        client.wait(seconds);
        step += 1;
        job = client.get(&format!("jobs/{}", encode(&id)), &Query::new())?["job"].take();
    }
}

/// A job's error: its text, or the `message` (and `details`) of an error
/// object, as a schema job sends it.
fn error_text(error: &Value) -> String {
    let text = match error {
        Value::String(text) => text.trim().to_owned(),
        Value::Object(fields) => [&fields.get("message"), &fields.get("details")]
            .into_iter()
            .filter_map(|part| part.and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(": "),
        _ => String::new(),
    };
    if text.is_empty() {
        "the run failed or was cancelled".to_owned()
    } else {
        text
    }
}

/// A query result's rows, the first `max` of them, with its columns.
pub(crate) fn rows_of(result: &Value, max: u64) -> Map<String, Value> {
    let data = &result["data"];
    let columns: Vec<Value> = list(&data["columns"])
        .iter()
        .map(|column| {
            let mut out = Map::new();
            put(&mut out, "name", &column["name"]);
            put(&mut out, "type", &column["type"]);
            Value::Object(out)
        })
        .collect();
    let rows = list(&data["rows"]);
    let shown = usize::try_from(max).unwrap_or(usize::MAX).min(rows.len());
    let mut out = Map::new();
    put(&mut out, "queryResultId", &result["id"]);
    put(&mut out, "retrievedAt", &result["retrieved_at"]);
    put(&mut out, "runtime", &result["runtime"]);
    out.insert("columns".into(), Value::Array(columns));
    out.insert("rowCount".into(), json!(rows.len()));
    out.insert("truncated".into(), json!(shown < rows.len()));
    out.insert("rows".into(), Value::Array(rows[..shown].to_vec()));
    out
}

/// The parameter values to run `query` with: those `given`, else each
/// parameter's saved value (Redash's API does not fill those in).
///
/// # Errors
///
/// Why not, when a name is not one of the query's parameters or a saved
/// value is a dynamic date only Redash's web page works out.
pub(crate) fn values(
    query: &Value,
    given: Option<&Map<String, Value>>,
) -> Result<Map<String, Value>, String> {
    let given = given.cloned().unwrap_or_default();
    let definitions = list(&query["options"]["parameters"]);
    if definitions.is_empty() {
        return Ok(given);
    }
    let names: Vec<&str> = definitions
        .iter()
        .filter_map(|definition| definition["name"].as_str())
        .collect();
    let unknown: Vec<&str> = given
        .keys()
        .map(String::as_str)
        .filter(|name| !names.contains(name))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "query {} has no parameter {}: its parameters are {}",
            query["id"],
            unknown.join(", "),
            names.join(", ")
        ));
    }
    let mut values = Map::new();
    for name in names {
        let saved = definitions
            .iter()
            .find(|definition| definition["name"] == name)
            .map_or(&Value::Null, |definition| &definition["value"]);
        let value = given.get(name).unwrap_or(saved);
        if let Some(dynamic) = value.as_str().filter(|text| text.starts_with("d_")) {
            return Err(format!(
                "parameter {name}'s saved value {dynamic:?} is a dynamic date that only Redash's \
                 web page works out: give parameters.{name} (a date such as 2026-12-01, or \
                 {{\"start\": \"2026-12-01\", \"end\": \"2026-12-31\"}} for a range)"
            ));
        }
        if !value.is_null() {
            values.insert(name.to_owned(), value.clone());
        }
    }
    Ok(values)
}
