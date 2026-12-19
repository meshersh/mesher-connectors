// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `runQuery` (one statement, or several run in order as one request, with
//! the rows they answer) and `cancelQuery`.

use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::names::single;
use super::statements::{Run, Statement, follow, handles_in, submit, window};
use super::{
    Client, Failure, Transport, api_error, bounded, handle_of, invalid, json_of, optional, put,
    refused,
};

/// The longest a call waits for a statement, in seconds.
pub(crate) const MAX_WAIT: u64 = 240;

/// How long a call waits for a statement unless told otherwise.
pub(crate) const DEFAULT_WAIT: u64 = 60;

/// The most rows a call answers (per statement).
const MAX_ROWS: u64 = 5000;

/// How many rows a call answers unless told otherwise.
const DEFAULT_ROWS: u64 = 100;

/// The longest statement timeout Snowflake takes, in seconds (7 days).
const MAX_TIMEOUT: u64 = 604_800;

/// The most statements one call runs.
const MAX_STATEMENTS: usize = 50;

/// The binding types the SQL API takes.
const BINDING_TYPES: [&str; 11] = [
    "FIXED",
    "REAL",
    "DECFLOAT",
    "TEXT",
    "BINARY",
    "BOOLEAN",
    "DATE",
    "TIME",
    "TIMESTAMP_TZ",
    "TIMESTAMP_LTZ",
    "TIMESTAMP_NTZ",
];

/// SQL as agents give it: one statement, or several to run in order.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Sql {
    /// `"select 1"`.
    One(String),
    /// `["begin", "update …", "commit"]`.
    Many(Vec<String>),
}

/// A value for a `?` placeholder: plain (typed from its JSON type) or
/// `{"type": "DATE", "value": "2026-12-01"}`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Binding {
    /// A value with its Snowflake binding type.
    Typed(Typed),
    /// A number, text, boolean, null, or JSON to bind as text.
    Plain(Value),
}

/// A value with its Snowflake binding type.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Typed {
    #[serde(rename = "type")]
    kind: String,
    value: Value,
}

/// What `runQuery` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RunQuery {
    sql: Option<Sql>,
    bindings: Option<Vec<Binding>>,
    database: Option<String>,
    schema: Option<String>,
    warehouse: Option<String>,
    role: Option<String>,
    timeout_seconds: Option<u64>,
    query_tag: Option<String>,
    max_rows: Option<u64>,
    offset: Option<u64>,
    wait_seconds: Option<u64>,
    statement_handle: Option<String>,
}

/// Runs `sql` (or goes on with `statementHandle`) and answers its rows.
pub(crate) fn run_query<T: Transport>(
    client: &mut Client<'_, T>,
    input: &RunQuery,
) -> Result<Map<String, Value>, Failure> {
    let max = bounded("maxRows", input.max_rows, DEFAULT_ROWS, 1, MAX_ROWS)?;
    let wait = bounded("waitSeconds", input.wait_seconds, DEFAULT_WAIT, 0, MAX_WAIT)?;
    if let Some(handle) = optional(input.statement_handle.as_ref()) {
        let given = input.sql.is_some()
            || input.bindings.is_some()
            || input.database.is_some()
            || input.schema.is_some()
            || input.warehouse.is_some()
            || input.role.is_some()
            || input.timeout_seconds.is_some()
            || input.query_tag.is_some();
        if given {
            return Err(invalid(
                "give statementHandle alone (with offset, maxRows and waitSeconds) to go on with \
                 a statement, or sql without it",
            ));
        }
        let handle = handle_of(&handle)?;
        let run = follow(client, &handle, wait, true)?;
        return answer(client, &handle, run, input.offset.unwrap_or(0), max);
    }
    if input.offset.is_some() {
        return Err(invalid(
            "offset goes with statementHandle: page on through a result with the nextOffset an \
             answer gives",
        ));
    }
    let statement = statement_of(input)?;
    let run = submit(client, &statement, wait)?;
    let handle = match &run {
        Run::Done(result) => result["statementHandle"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        Run::Running(handle) => handle.clone(),
    };
    answer(client, &handle, run, 0, max)
}

/// The statement `input` asks for, checked.
///
/// # Errors
///
/// [`Failure::Connector`] when the SQL, bindings, context or timeout cannot
/// be sent.
fn statement_of(input: &RunQuery) -> Result<Statement, Failure> {
    let (sql, count) = match &input.sql {
        None => {
            return Err(invalid(
                "give sql (a statement, or a list of statements to run in order), or \
                 statementHandle to go on with one",
            ));
        }
        Some(Sql::One(sql)) => (sql.trim().to_owned(), None),
        Some(Sql::Many(all)) => {
            let all: Vec<&str> = all
                .iter()
                .map(|sql| sql.trim().trim_end_matches(';').trim_end())
                .collect();
            if !(1..=MAX_STATEMENTS).contains(&all.len()) || all.iter().any(|sql| sql.is_empty()) {
                return Err(invalid(format!(
                    "sql as a list holds 1 to {MAX_STATEMENTS} statements, none of them empty"
                )));
            }
            (all.join(";\n"), Some(all.len()))
        }
    };
    if sql.is_empty() {
        return Err(invalid("sql is empty"));
    }
    let bindings = match &input.bindings {
        Some(_) if count.is_some() => {
            return Err(invalid(
                "bindings go with a single statement: Snowflake does not bind values in a list \
                 of statements",
            ));
        }
        Some(given) => Some(bindings_of(given)?),
        None => None,
    };
    if let Some(timeout) = input.timeout_seconds
        && timeout > MAX_TIMEOUT
    {
        return Err(invalid(format!(
            "timeoutSeconds must be from 0 (the longest, 7 days) to {MAX_TIMEOUT}, not {timeout}"
        )));
    }
    let resolved = |field: &str, given: Option<&String>| -> Result<Option<String>, Failure> {
        Ok(single(field, given)?.map(|part| part.resolved()))
    };
    Ok(Statement {
        sql,
        count,
        bindings,
        database: resolved("database", input.database.as_ref())?,
        schema: resolved("schema", input.schema.as_ref())?,
        warehouse: resolved("warehouse", input.warehouse.as_ref())?,
        role: resolved("role", input.role.as_ref())?,
        timeout: input.timeout_seconds,
        tag: optional(input.query_tag.as_ref()),
    })
}

/// The SQL API's `bindings` for `given`, keyed `"1"`, `"2"`… in order.
///
/// # Errors
///
/// [`Failure::Connector`] for a binding type Snowflake does not have.
fn bindings_of(given: &[Binding]) -> Result<Map<String, Value>, Failure> {
    let mut out = Map::new();
    for (at, binding) in given.iter().enumerate() {
        let (kind, value) = match binding {
            Binding::Typed(typed) => {
                let kind = typed.kind.trim().to_ascii_uppercase();
                if !BINDING_TYPES.contains(&kind.as_str()) {
                    return Err(invalid(format!(
                        "bindings[{at}].type must be one of {}, not {:?}",
                        BINDING_TYPES.join(", "),
                        typed.kind
                    )));
                }
                (kind, text_of(&typed.value))
            }
            Binding::Plain(value) => {
                let kind = match value {
                    Value::Number(number) if number.is_f64() => "REAL",
                    Value::Number(_) => "FIXED",
                    Value::Bool(_) => "BOOLEAN",
                    _ => "TEXT",
                };
                (kind.to_owned(), text_of(value))
            }
        };
        out.insert(
            (at + 1).to_string(),
            json!({ "type": kind, "value": value }),
        );
    }
    Ok(out)
}

/// A bound value as the SQL API takes it: text, or null.
fn text_of(value: &Value) -> Value {
    match value {
        Value::Null => Value::Null,
        Value::String(text) => json!(text),
        other => json!(other.to_string()),
    }
}

/// The answer for `run` of statement `handle`: rows `offset..offset + max`
/// of its result, of each statement's result for a run of several, or that
/// it still runs.
///
/// # Errors
///
/// As [`window`] and [`follow`].
fn answer<T: Transport>(
    client: &mut Client<'_, T>,
    handle: &str,
    run: Run,
    offset: u64,
    max: u64,
) -> Result<Map<String, Value>, Failure> {
    let mut out = Map::new();
    let result = match run {
        Run::Running(_) => {
            out.insert("status".into(), json!("running"));
            out.insert("statementHandle".into(), json!(handle));
            out.insert("waitedSeconds".into(), json!(client.waited));
            return Ok(out);
        }
        Run::Done(result) => result,
    };
    out.insert("status".into(), json!("done"));
    out.insert("statementHandle".into(), json!(handle));
    let handles = handles_in(&result);
    if handles.is_empty() || handles == [handle] {
        out.extend(rows(client, handle, &result, offset, max)?);
        return Ok(out);
    }
    let wait = client.waited.max(DEFAULT_WAIT);
    let mut statements = Vec::new();
    for child in handles {
        let mut one = Map::new();
        match follow(client, &child, wait, true)? {
            Run::Done(result) => {
                one.insert("statementHandle".into(), json!(child));
                one.extend(rows(client, &child, &result, 0, max)?);
            }
            Run::Running(_) => {
                one.insert("status".into(), json!("running"));
                one.insert("statementHandle".into(), json!(child));
            }
        }
        statements.push(Value::Object(one));
    }
    out.insert("statements".into(), Value::Array(statements));
    Ok(out)
}

/// The columns, rows `offset..offset + max`, row count, paging and DML
/// counts of `result`.
///
/// # Errors
///
/// As [`window`].
fn rows<T: Transport>(
    client: &mut Client<'_, T>,
    handle: &str,
    result: &Value,
    offset: u64,
    max: u64,
) -> Result<Map<String, Value>, Failure> {
    let window = window(client, handle, result, offset, max)?;
    let mut out = Map::new();
    let columns: Vec<Value> = window
        .columns
        .iter()
        .map(|column| column.shown.clone())
        .collect();
    out.insert("columns".into(), Value::Array(columns));
    let returned = window.rows.len() as u64;
    let rows = window.rows.into_iter().map(Value::Object).collect();
    out.insert("rows".into(), Value::Array(rows));
    out.insert("rowCount".into(), json!(window.total));
    if offset > 0 {
        out.insert("offset".into(), json!(offset));
    }
    let next = offset.saturating_add(returned);
    let truncated = next < window.total;
    out.insert("truncated".into(), json!(truncated));
    if truncated {
        out.insert("nextOffset".into(), json!(next));
    }
    put(&mut out, "stats", &result["stats"]);
    Ok(out)
}

/// What `cancelQuery` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CancelQuery {
    statement_handle: String,
}

/// Cancels a running statement.
///
/// # Errors
///
/// A [`Failure::Api`] quoting Snowflake when it refuses (an unknown or
/// ended statement), and [`Failure::Connector`] when the request fails.
pub(crate) fn cancel_query<T: Transport>(
    client: &mut Client<'_, T>,
    input: &CancelQuery,
) -> Result<Map<String, Value>, Failure> {
    let handle = handle_of(&input.statement_handle)?;
    let response = client.send(Method::Post, &format!("/{handle}/cancel"), None)?;
    if response.status != 200 {
        return Err(api_error(refused(&response)));
    }
    let answer = json_of(&response)?;
    let mut out = Map::new();
    out.insert(
        "statementHandle".into(),
        json!(input.statement_handle.trim()),
    );
    out.insert("cancelled".into(), json!(true));
    put(&mut out, "message", &answer["message"]);
    Ok(out)
}
