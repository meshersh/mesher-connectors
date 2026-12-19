// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listObjects` and `describeTable`, through `SHOW` and `DESCRIBE`, which
//! need no running warehouse; only `describeTable`'s sample rows do.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::names::{Part, literal, parts, single};
use super::statements::{Run, Statement, submit, window};
use super::{Client, Failure, Transport, api_error, bounded, invalid, optional, put};

/// How long a catalog call waits for its statements, in seconds.
const WAIT: u64 = 60;

/// The most objects a list answers (Snowflake's own cap on `SHOW … LIMIT`).
const MAX_LIMIT: u64 = 10_000;

/// How many objects a list answers unless told otherwise.
const DEFAULT_LIMIT: u64 = 500;

/// The most sample rows `describeTable` reads.
const MAX_SAMPLE: u64 = 100;

/// A field of an answer, from a column of a `SHOW` or `DESCRIBE` row.
#[derive(Clone, Copy)]
enum Field {
    /// The column's value as it is (left out when null or empty).
    Same(&'static str, &'static str),
    /// A count, from a number or its digits.
    Count(&'static str, &'static str),
    /// A yes-or-no (`Y`, `true`…) as a boolean.
    Flag(&'static str, &'static str),
    /// A yes-or-no, shown only when yes.
    Yes(&'static str, &'static str),
}

/// What `listObjects` answers for each database.
const DATABASE: [Field; 9] = [
    Field::Same("name", "name"),
    Field::Same("kind", "kind"),
    Field::Same("owner", "owner"),
    Field::Same("comment", "comment"),
    Field::Same("origin", "origin"),
    Field::Count("retentionDays", "retention_time"),
    Field::Same("createdAt", "created_on"),
    Field::Yes("isDefault", "is_default"),
    Field::Yes("isCurrent", "is_current"),
];

/// What `listObjects` answers for each warehouse.
const WAREHOUSE: [Field; 12] = [
    Field::Same("name", "name"),
    Field::Same("state", "state"),
    Field::Same("type", "type"),
    Field::Same("size", "size"),
    Field::Count("running", "running"),
    Field::Count("queued", "queued"),
    Field::Count("autoSuspendSeconds", "auto_suspend"),
    Field::Flag("autoResume", "auto_resume"),
    Field::Same("owner", "owner"),
    Field::Same("comment", "comment"),
    Field::Yes("isDefault", "is_default"),
    Field::Yes("isCurrent", "is_current"),
];

/// What `listObjects` answers for each schema.
const SCHEMA: [Field; 6] = [
    Field::Same("name", "name"),
    Field::Same("owner", "owner"),
    Field::Same("comment", "comment"),
    Field::Count("retentionDays", "retention_time"),
    Field::Same("createdAt", "created_on"),
    Field::Yes("isDefault", "is_default"),
];

/// What `listObjects` and `describeTable` answer for a table or view (its
/// `kind` is added from the row's flags).
const OBJECT: [Field; 7] = [
    Field::Same("name", "name"),
    Field::Count("rowCount", "rows"),
    Field::Count("bytes", "bytes"),
    Field::Same("owner", "owner"),
    Field::Same("comment", "comment"),
    Field::Same("clusterBy", "cluster_by"),
    Field::Same("createdAt", "created_on"),
];

/// What `describeTable` answers for each column.
const COLUMN: [Field; 10] = [
    Field::Same("name", "name"),
    Field::Same("type", "type"),
    Field::Flag("nullable", "null?"),
    Field::Same("default", "default"),
    Field::Yes("primaryKey", "primary key"),
    Field::Yes("uniqueKey", "unique key"),
    Field::Same("comment", "comment"),
    Field::Same("expression", "expression"),
    Field::Same("maskingPolicy", "policy name"),
    Field::Same("privacyDomain", "privacy domain"),
];

/// The table flags `SHOW OBJECTS` sets, and the kind each names.
const SUBTYPES: [(&str, &str); 4] = [
    ("is_dynamic", "DYNAMIC TABLE"),
    ("is_hybrid", "HYBRID TABLE"),
    ("is_iceberg", "ICEBERG TABLE"),
    ("is_interactive", "INTERACTIVE TABLE"),
];

/// What `listObjects` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListObjects {
    database: Option<String>,
    schema: Option<String>,
    like: Option<String>,
    role: Option<String>,
    limit: Option<u64>,
}

/// Lists databases and warehouses, a database's schemas, or a schema's
/// tables and views.
pub(crate) fn list_objects<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListObjects,
) -> Result<Map<String, Value>, Failure> {
    let limit = bounded("limit", input.limit, DEFAULT_LIMIT, 1, MAX_LIMIT)?;
    let database = single("database", input.database.as_ref())?;
    let schema = single("schema", input.schema.as_ref())?;
    let role = single("role", input.role.as_ref())?.map(|part| part.resolved());
    let like =
        optional(input.like.as_ref()).map_or_default(|like| format!(" LIKE {}", literal(&like)));
    let mut out = Map::new();
    let found = match (&database, &schema) {
        (None, Some(_)) => {
            return Err(invalid(
                "schema goes with database: give both to list a schema's tables and views",
            ));
        }
        (None, None) => {
            let databases = show(
                client,
                &format!("SHOW DATABASES{like} LIMIT {limit}"),
                role.as_ref(),
                limit,
            )?;
            let found = databases.len() as u64;
            out.insert("databases".into(), picked(&databases, &DATABASE));
            let mut warehouses = show(
                client,
                &format!("SHOW WAREHOUSES{like}"),
                role.as_ref(),
                limit,
            )?;
            warehouses.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
            out.insert("warehouses".into(), picked(&warehouses, &WAREHOUSE));
            found.max(warehouses.len() as u64)
        }
        (Some(database), None) => {
            out.insert("database".into(), json!(database.resolved()));
            let sql = format!(
                "SHOW SCHEMAS{like} IN DATABASE {} LIMIT {limit}",
                database.sql()
            );
            let schemas = show(client, &sql, role.as_ref(), limit)?;
            out.insert("schemas".into(), picked(&schemas, &SCHEMA));
            schemas.len() as u64
        }
        (Some(database), Some(schema)) => {
            out.insert("database".into(), json!(database.resolved()));
            out.insert("schema".into(), json!(schema.resolved()));
            let sql = format!(
                "SHOW OBJECTS{like} IN SCHEMA {}.{} LIMIT {limit}",
                database.sql(),
                schema.sql()
            );
            let objects = show(client, &sql, role.as_ref(), limit)?;
            let objects: Vec<Value> = objects
                .iter()
                .map(|row| Value::Object(object_of(row)))
                .collect();
            let found = objects.len() as u64;
            out.insert("objects".into(), Value::Array(objects));
            found
        }
    };
    if found >= limit {
        out.insert("truncated".into(), json!(true));
    }
    Ok(out)
}

/// What `describeTable` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DescribeTable {
    table: String,
    database: Option<String>,
    schema: Option<String>,
    role: Option<String>,
    warehouse: Option<String>,
    sample_rows: Option<u64>,
}

/// Describes a table or view: its columns, what `SHOW OBJECTS` says of it
/// and, when asked, a few of its rows.
pub(crate) fn describe_table<T: Transport>(
    client: &mut Client<'_, T>,
    input: &DescribeTable,
) -> Result<Map<String, Value>, Failure> {
    let sample = bounded("sampleRows", input.sample_rows, 0, 0, MAX_SAMPLE)?;
    let [database, schema, table] = qualified(input)?;
    let role = single("role", input.role.as_ref())?.map(|part| part.resolved());
    let warehouse = single("warehouse", input.warehouse.as_ref())?.map(|part| part.resolved());
    let name = format!("{}.{}.{}", database.sql(), schema.sql(), table.sql());
    let mut out = Map::new();
    out.insert("database".into(), json!(database.resolved()));
    out.insert("schema".into(), json!(schema.resolved()));
    out.insert("name".into(), json!(table.resolved()));
    let columns = show(
        client,
        &format!("DESCRIBE TABLE {name}"),
        role.as_ref(),
        MAX_LIMIT,
    )?;
    let sql = format!(
        "SHOW OBJECTS LIKE {} IN SCHEMA {}.{}",
        literal(&table.resolved()),
        database.sql(),
        schema.sql()
    );
    let objects = show(client, &sql, role.as_ref(), MAX_LIMIT)?;
    if let Some(found) = objects
        .iter()
        .find(|row| row.get("name").and_then(Value::as_str) == Some(table.resolved().as_str()))
    {
        let mut object = object_of(found);
        object.shift_remove("name");
        out.extend(object);
    }
    out.insert("columns".into(), picked(&columns, &COLUMN));
    if sample > 0 {
        let statement = Statement {
            sql: format!("SELECT * FROM {name} LIMIT {sample}"),
            role,
            warehouse,
            ..Statement::default()
        };
        let rows = rows_of(client, &statement, sample)?;
        out.insert(
            "sampleRows".into(),
            Value::Array(rows.into_iter().map(Value::Object).collect()),
        );
    }
    Ok(out)
}

/// The database, schema and name of the table `input` names, from its
/// dotted `table` and the `database` and `schema` it leaves out.
///
/// # Errors
///
/// [`Failure::Connector`] when a part is missing or given twice.
fn qualified(input: &DescribeTable) -> Result<[Part; 3], Failure> {
    let given = parts("table", &input.table)?;
    let database = single("database", input.database.as_ref())?;
    let schema = single("schema", input.schema.as_ref())?;
    let all: Vec<Part> = match given.len() {
        3 if database.is_none() && schema.is_none() => given,
        2 if schema.is_none() => database.into_iter().chain(given).collect(),
        1 => database.into_iter().chain(schema).chain(given).collect(),
        _ => Vec::new(),
    };
    <[Part; 3]>::try_from(all).map_err(|_| {
        invalid(format!(
            "table {:?} needs its database and schema: write it as DATABASE.SCHEMA.TABLE, or give \
             the parts it leaves out (and only those) as database and schema",
            input.table
        ))
    })
}

/// The rows a `SHOW` or `DESCRIBE` statement answers (at most `max`), run
/// as `role`.
///
/// # Errors
///
/// As [`rows_of`].
fn show<T: Transport>(
    client: &mut Client<'_, T>,
    sql: &str,
    role: Option<&String>,
    max: u64,
) -> Result<Vec<Map<String, Value>>, Failure> {
    let statement = Statement {
        sql: sql.to_owned(),
        role: role.cloned(),
        ..Statement::default()
    };
    rows_of(client, &statement, max)
}

/// The first `max` rows `statement` answers, typed.
///
/// # Errors
///
/// A [`Failure::Api`] quoting Snowflake when it refuses the statement or it
/// is still running after [`WAIT`] seconds, and [`Failure::Connector`] when
/// a request fails.
fn rows_of<T: Transport>(
    client: &mut Client<'_, T>,
    statement: &Statement,
    max: u64,
) -> Result<Vec<Map<String, Value>>, Failure> {
    match submit(client, statement, WAIT)? {
        Run::Done(result) => {
            let handle = result["statementHandle"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            Ok(window(client, &handle, &result, 0, max)?.rows)
        }
        Run::Running(handle) => Err(api_error(format!(
            "Snowflake is still running `{}` after {} seconds (statement {handle}): runQuery with \
             this statementHandle answers its rows when it ends, and cancelQuery stops it",
            statement.sql, client.waited
        ))),
    }
}

/// `rows` with the fields `fields` name.
fn picked(rows: &[Map<String, Value>], fields: &[Field]) -> Value {
    Value::Array(
        rows.iter()
            .map(|row| Value::Object(pick(row, fields)))
            .collect(),
    )
}

/// The fields `fields` name, from `row`.
fn pick(row: &Map<String, Value>, fields: &[Field]) -> Map<String, Value> {
    let mut out = Map::new();
    for field in fields {
        match *field {
            Field::Same(key, column) => put(&mut out, key, cell(row, column)),
            Field::Count(key, column) => put(&mut out, key, &count(cell(row, column))),
            Field::Flag(key, column) => put(&mut out, key, &flag(cell(row, column))),
            Field::Yes(key, column) => {
                if flag(cell(row, column)) == Value::Bool(true) {
                    out.insert(key.into(), Value::Bool(true));
                }
            }
        }
    }
    out
}

/// A table or view from its `SHOW OBJECTS` row, its kind told apart by the
/// row's flags.
fn object_of(row: &Map<String, Value>) -> Map<String, Value> {
    let kind = SUBTYPES
        .iter()
        .find(|(column, _)| flag(cell(row, column)) == Value::Bool(true))
        .map_or_else(|| cell(row, "kind").clone(), |(_, kind)| json!(kind));
    let mut out = Map::new();
    let mut fields = pick(row, &OBJECT).into_iter();
    out.extend(fields.next());
    put(&mut out, "kind", &kind);
    out.extend(fields);
    out
}

/// The value of `column` in `row`, or null.
fn cell<'a>(row: &'a Map<String, Value>, column: &str) -> &'a Value {
    row.get(column).unwrap_or(&Value::Null)
}

/// A count from a number or its digits; anything else is null.
fn count(value: &Value) -> Value {
    match value {
        Value::Number(_) => value.clone(),
        Value::String(text) => text.trim().parse::<u64>().map_or(Value::Null, Value::from),
        _ => Value::Null,
    }
}

/// A yes-or-no from a boolean or `Y`, `N`, `true`, `false`; anything else
/// is null.
fn flag(value: &Value) -> Value {
    match value {
        Value::Bool(_) => value.clone(),
        Value::String(text) => match text.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" | "true" => Value::Bool(true),
            "n" | "no" | "false" => Value::Bool(false),
            _ => Value::Null,
        },
        _ => Value::Null,
    }
}
