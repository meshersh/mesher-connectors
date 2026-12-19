// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `manageWorksheet`: add a worksheet (with values and a table), rename
//! one, or delete one.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::address::sheet_name;
use crate::workbook::{Fill, NewSheet, TableSpec, fill_sheet};
use crate::{Book, Client, Failure, Transport, find_book, invalid, required, soft};

/// What `manageWorksheet` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ManageWorksheet {
    /// The workbook, as `findWorkbooks` answers it, a path or a link.
    workbook: String,
    /// What to do.
    action: Action,
    /// The worksheet: the new one's name for `add`.
    sheet: String,
    /// The new name, for `rename`.
    #[serde(default)]
    new_name: Option<String>,
    /// Rows of cell values to write from A1 of a new worksheet.
    #[serde(default)]
    values: Option<Vec<Vec<Value>>>,
    /// `true` or a name: make the new worksheet's values a table.
    #[serde(default)]
    table: Option<TableSpec>,
}

/// What `manageWorksheet` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Action {
    /// Add a worksheet at the end.
    Add,
    /// Rename a worksheet.
    Rename,
    /// Delete a worksheet and everything on it.
    Delete,
}

impl Action {
    /// Its name.
    fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Rename => "rename",
            Self::Delete => "delete",
        }
    }
}

/// Adds, renames or deletes a worksheet.
///
/// # Errors
///
/// [`Failure::Connector`] for a name Excel would refuse or settings the
/// action does not take; as [`Client::post`], [`Client::patch`] and
/// [`Client::delete`].
pub(crate) fn manage_worksheet<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ManageWorksheet,
) -> Result<Map<String, Value>, Failure> {
    let action = input.action;
    let fills = input.values.is_some() || input.table.is_some();
    if action != Action::Add && fills {
        return Err(invalid(format!(
            "values and table are for add, not {}",
            action.as_str()
        )));
    }
    if (action == Action::Rename) != input.new_name.is_some() {
        return Err(invalid("newName is for rename, and rename needs it"));
    }
    let mut out = Map::new();
    out.insert("action".into(), json!(action.as_str()));
    match action {
        Action::Add => {
            let fill = Fill::of(
                "sheet",
                &NewSheet {
                    name: input.sheet.clone(),
                    values: input.values.clone(),
                    table: input.table.clone(),
                },
            )?;
            let (book, _) = find_book(client, &input.workbook)?;
            add(client, &book, &fill, &mut out)?;
        }
        Action::Rename => {
            let sheet = required("sheet", &input.sheet)?;
            let new_name = sheet_name("newName", input.new_name.as_deref().unwrap_or_default())?;
            let (book, _) = find_book(client, &input.workbook)?;
            let renamed = client.patch(&book.sheet(&sheet, ""), &json!({ "name": new_name }))?;
            out.insert("worksheet".into(), worksheet(&renamed));
            out.insert("renamedFrom".into(), json!(sheet));
        }
        Action::Delete => {
            let sheet = required("sheet", &input.sheet)?;
            let (book, _) = find_book(client, &input.workbook)?;
            client.delete(&book.sheet(&sheet, ""))?;
            out.insert("deleted".into(), json!(sheet));
        }
    }
    Ok(out)
}

/// Adds `fill`'s worksheet; with values, in one persistent session that
/// also writes them and makes the table. A refusal after the worksheet
/// exists is answered as `error` beside it.
///
/// # Errors
///
/// As [`Client::post`], and [`Failure::Connector`] when the connection is
/// lost.
fn add<T: Transport>(
    client: &mut Client<'_, T>,
    book: &Book,
    fill: &Fill,
    out: &mut Map<String, Value>,
) -> Result<(), Failure> {
    if fill.values.is_some() {
        client.open_session(book, true)?;
    }
    let added = client.post(
        &book.workbook("worksheets/add"),
        &json!({ "name": fill.name }),
    );
    let added = match added {
        Ok(added) => added,
        Err(failure) => {
            client.close_session(book);
            return Err(failure);
        }
    };
    out.insert("worksheet".into(), worksheet(&added));
    let filled = soft(fill_sheet(client, book, fill, out));
    client.close_session(book);
    if let Err(error) = filled? {
        out.insert("error".into(), json!(error));
    }
    Ok(())
}

/// What the tools say about a worksheet Graph answered.
fn worksheet(answer: &Value) -> Value {
    json!({
        "name": answer["name"],
        "position": answer["position"],
        "visibility": answer["visibility"],
    })
}
