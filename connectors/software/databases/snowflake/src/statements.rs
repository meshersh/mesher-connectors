// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Statements through `POST /api/v2/statements`: Snowflake answers 200 with
//! the first partition of the result when the statement ends within 45
//! seconds, else 202 with its handle, which `GET
//! /api/v2/statements/<handle>` is asked with growing pauses until it ends
//! or the call's time is up. A result's later partitions are read with
//! `?partition=<n>` only as far as the rows asked for need them.

use mesher_sdk::http::Method;
use serde_json::{Map, Value, json};

use super::values::{Column, columns_of, row_of};
use super::{Client, Failure, Transport, api_error, json_of, list, refused};

/// How long Snowflake holds a statement's POST before answering 202.
const HELD_SECONDS: u64 = 45;

/// The pauses between checks of a statement, in seconds; the last one
/// repeats.
const PAUSES: [u64; 5] = [1, 1, 2, 3, 5];

/// What to run, and where.
#[derive(Debug, Default)]
pub(crate) struct Statement {
    /// The SQL: one statement, or several joined with `;`.
    pub(crate) sql: String,
    /// How many statements `sql` holds, when more than one.
    pub(crate) count: Option<usize>,
    /// Values for `?` placeholders, keyed `"1"`, `"2"`…
    pub(crate) bindings: Option<Map<String, Value>>,
    /// The `database`, `schema`, `warehouse` and `role` fields, as
    /// Snowflake stores the names.
    pub(crate) database: Option<String>,
    pub(crate) schema: Option<String>,
    pub(crate) warehouse: Option<String>,
    pub(crate) role: Option<String>,
    /// Seconds Snowflake lets it run before cancelling it.
    pub(crate) timeout: Option<u64>,
    /// The `QUERY_TAG` it carries in the query history.
    pub(crate) tag: Option<String>,
}

/// Where a statement got to.
pub(crate) enum Run {
    /// It ended: its result (the first partition and the metadata).
    Done(Value),
    /// It still runs: its handle.
    Running(String),
}

/// Starts `statement` and waits for it until `wait` seconds have passed in
/// this call.
///
/// # Errors
///
/// A [`Failure::Api`] quoting Snowflake when it refuses the statement or
/// the statement fails, and [`Failure::Connector`] when a request fails.
pub(crate) fn submit<T: Transport>(
    client: &mut Client<'_, T>,
    statement: &Statement,
    wait: u64,
) -> Result<Run, Failure> {
    let mut body = Map::new();
    body.insert("statement".into(), json!(statement.sql));
    if let Some(timeout) = statement.timeout {
        body.insert("timeout".into(), json!(timeout));
    }
    let context = [
        ("database", statement.database.as_ref()),
        ("schema", statement.schema.as_ref()),
        (
            "warehouse",
            statement.warehouse.as_ref().or(client.warehouse.as_ref()),
        ),
        ("role", statement.role.as_ref().or(client.role.as_ref())),
    ];
    for (key, value) in context {
        if let Some(value) = value {
            body.insert(key.into(), json!(value));
        }
    }
    if let Some(bindings) = &statement.bindings {
        body.insert("bindings".into(), Value::Object(bindings.clone()));
    }
    let mut parameters = Map::new();
    if let Some(count) = statement.count {
        parameters.insert("MULTI_STATEMENT_COUNT".into(), json!(count.to_string()));
    }
    if let Some(tag) = &statement.tag {
        parameters.insert("QUERY_TAG".into(), json!(tag));
    }
    if !parameters.is_empty() {
        body.insert("parameters".into(), Value::Object(parameters));
    }
    let held = wait >= HELD_SECONDS;
    let path = if held { "" } else { "?async=true" };
    let response = client.send(Method::Post, path, Some(&Value::Object(body)))?;
    match response.status {
        200 => Ok(Run::Done(json_of(&response)?)),
        202 => {
            let handle = handle_in(&json_of(&response)?)?;
            if held {
                client.waited += HELD_SECONDS;
            }
            follow(client, &handle, wait, false)
        }
        _ => Err(api_error(refused(&response))),
    }
}

/// Checks the statement `handle` (at once when `now`, else after the first
/// pause) until it ends or `wait` seconds have passed in this call.
///
/// # Errors
///
/// A [`Failure::Api`] quoting Snowflake when the statement failed or the
/// handle is unknown, and [`Failure::Connector`] when a request fails.
pub(crate) fn follow<T: Transport>(
    client: &mut Client<'_, T>,
    handle: &str,
    wait: u64,
    now: bool,
) -> Result<Run, Failure> {
    let mut checks = 0;
    if !now {
        checks = 1;
        if !pause(client, 0, wait) {
            return Ok(Run::Running(handle.to_owned()));
        }
    }
    loop {
        let response = client.send(Method::Get, &format!("/{handle}"), None)?;
        match response.status {
            200 => return Ok(Run::Done(json_of(&response)?)),
            202 | 429 => {}
            _ => return Err(api_error(refused(&response))),
        }
        if !pause(client, checks, wait) {
            return Ok(Run::Running(handle.to_owned()));
        }
        checks += 1;
    }
}

/// Waits before check `n` (counted from 0) unless `wait` seconds have
/// passed; whether it waited.
fn pause<T: Transport>(client: &mut Client<'_, T>, n: usize, wait: u64) -> bool {
    let left = wait.saturating_sub(client.waited);
    if left == 0 {
        return false;
    }
    let step = PAUSES[n.min(PAUSES.len() - 1)];
    client.wait(step.min(left));
    true
}

/// The handle in a 202 answer.
///
/// # Errors
///
/// [`Failure::Api`] when it has none.
fn handle_in(answer: &Value) -> Result<String, Failure> {
    answer["statementHandle"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| {
            api_error(format!(
                "Snowflake answered 202 without a statement handle: {}",
                answer["message"].as_str().unwrap_or("no message")
            ))
        })
}

/// The handles of the statements a run of several holds, or none for a
/// run of one.
pub(crate) fn handles_in(result: &Value) -> Vec<String> {
    list(&result["statementHandles"])
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Rows `offset..offset + max` of a statement's result.
pub(crate) struct Window {
    /// The result's columns.
    pub(crate) columns: Vec<Column>,
    /// The rows, typed.
    pub(crate) rows: Vec<Map<String, Value>>,
    /// How many rows the whole result has.
    pub(crate) total: u64,
}

/// Rows `offset..offset + max` of `result` (statement `handle`'s first
/// partition and metadata), reading the later partitions they lie in.
///
/// # Errors
///
/// A [`Failure::Api`] quoting Snowflake when it refuses a partition, and
/// [`Failure::Connector`] when a request fails.
pub(crate) fn window<T: Transport>(
    client: &mut Client<'_, T>,
    handle: &str,
    result: &Value,
    offset: u64,
    max: u64,
) -> Result<Window, Failure> {
    let columns = columns_of(result);
    let first = list(&result["data"]);
    let mut sizes: Vec<u64> = list(&result["resultSetMetaData"]["partitionInfo"])
        .iter()
        .map(|partition| partition["rowCount"].as_u64().unwrap_or_default())
        .collect();
    if sizes.is_empty() {
        sizes.push(first.len() as u64);
    }
    let total = result["resultSetMetaData"]["numRows"]
        .as_u64()
        .unwrap_or_else(|| sizes.iter().sum());
    let end = offset.saturating_add(max);
    let mut rows = Vec::new();
    let mut start = 0_u64;
    for (n, size) in sizes.into_iter().enumerate() {
        let stop = start.saturating_add(size);
        if stop > offset && start < end {
            let fetched;
            let data = if n == 0 {
                first
            } else {
                let response =
                    client.send(Method::Get, &format!("/{handle}?partition={n}"), None)?;
                if response.status != 200 {
                    return Err(api_error(refused(&response)));
                }
                fetched = json_of(&response)?;
                list(&fetched["data"])
            };
            let skip = offset.saturating_sub(start);
            let take = end.saturating_sub(start.max(offset));
            rows.extend(
                data.iter()
                    .skip(usize::try_from(skip).unwrap_or(usize::MAX))
                    .take(usize::try_from(take).unwrap_or(usize::MAX))
                    .map(|raw| row_of(&columns, raw)),
            );
        }
        start = stop;
    }
    Ok(Window {
        columns,
        rows,
        total,
    })
}
