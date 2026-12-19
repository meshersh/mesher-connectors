// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `addTableRows`: rows added to an Excel table, given as lists of cells or
//! as objects keyed by the table's column names.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::ranges::MAX_CELLS;
use crate::{Client, Failure, Transport, find_book, grid, invalid, list, required, scalar, text};

/// What `addTableRows` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct AddTableRows {
    /// The workbook, as `findWorkbooks` answers it, a path or a link.
    workbook: String,
    /// The table's name.
    table: String,
    /// The rows: lists of cells in column order, or objects by column name.
    rows: Vec<Value>,
    /// Where to insert them (0 is above the first data row); the end when
    /// left out.
    #[serde(default)]
    index: Option<u64>,
}

/// Adds rows to a table.
///
/// # Errors
///
/// [`Failure::Connector`] for rows Excel would refuse or keys that are no
/// column; as [`Client::post`].
pub(crate) fn add_table_rows<T: Transport>(
    client: &mut Client<'_, T>,
    input: &AddTableRows,
) -> Result<Map<String, Value>, Failure> {
    let table = required("table", &input.table)?;
    let objects = input.rows.iter().filter(|row| row.is_object()).count();
    let arrays = input.rows.iter().filter(|row| row.is_array()).count();
    if input.rows.is_empty() || objects + arrays < input.rows.len() || objects * arrays > 0 {
        return Err(invalid(
            "rows must all be lists of cells ([\"Ada\", 3]) or all objects by column name \
             ({\"Name\": \"Ada\"})",
        ));
    }
    let lists: Vec<Vec<Value>> = input.rows.iter().map(|row| list(row).to_vec()).collect();
    if arrays > 0 {
        grid("rows", &lists, MAX_CELLS)?;
    }
    let (book, _) = find_book(client, &input.workbook)?;
    let mut columns_of = Map::new();
    let values = if objects > 0 {
        let header = client.get(&book.table(&table, "headerRowRange?$select=values"))?;
        let columns: Vec<String> = list(&header["values"][0]).iter().map(text).collect();
        let values = by_column(&input.rows, &columns)?;
        grid("rows", &values, MAX_CELLS)?;
        columns_of.insert("columns".into(), json!(columns));
        values
    } else {
        lists
    };
    let mut body = Map::new();
    body.insert("values".into(), json!(values));
    if let Some(index) = input.index {
        body.insert("index".into(), json!(index));
    }
    let added = client.post(&book.table(&table, "rows/add"), &Value::Object(body))?;
    let mut out = Map::new();
    out.insert("table".into(), json!(table));
    out.insert("added".into(), json!(values.len()));
    out.insert("index".into(), added["index"].clone());
    out.append(&mut columns_of);
    out.insert("values".into(), added["values"].clone());
    Ok(out)
}

/// The rows `objects` give, as cells in the order of `columns` (blank for
/// a column a row leaves out); keys match column names, case ignored when
/// no name matches exactly.
///
/// # Errors
///
/// [`Failure::Connector`] for a key that is no column, or a value that is
/// not a cell.
fn by_column(objects: &[Value], columns: &[String]) -> Result<Vec<Vec<Value>>, Failure> {
    let mut rows = Vec::new();
    for (at, object) in objects.iter().enumerate() {
        let mut row = vec![json!(""); columns.len()];
        for (key, value) in object.as_object().into_iter().flatten() {
            let column = columns.iter().position(|column| column == key).or_else(|| {
                columns
                    .iter()
                    .position(|column| column.eq_ignore_ascii_case(key))
            });
            let Some(column) = column else {
                return Err(invalid(format!(
                    "rows {} has {key:?}, which is no column of the table: its columns are {}",
                    at + 1,
                    columns.join(", ")
                )));
            };
            scalar(&format!("rows {} {key:?}", at + 1), value)?;
            row[column] = value.clone();
        }
        rows.push(row);
    }
    Ok(rows)
}
