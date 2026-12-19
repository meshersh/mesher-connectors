// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getWorkbook` (a workbook's sheets with their data's extent, its tables
//! with their columns, and its range names) and `createWorkbook` (a new
//! `.xlsx` with named sheets, values and tables).

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::address::{Cell, Rect, is_name, located, sheet_name};
use crate::ranges::{MAX_CELLS, write_cells};
use crate::{
    Book, Client, Failure, ITEM_FIELDS, Transport, drive_path, encode, find_book, grid, invalid,
    item_summary, list, put, shared_item, soft, text, xlsx,
};

/// What `getWorkbook` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetWorkbook {
    /// The workbook, as `findWorkbooks` answers it, a path or a link.
    workbook: String,
}

/// A workbook's file, sheets, tables and range names, read in one
/// non-persistent session.
///
/// # Errors
///
/// As [`Client::get`].
pub(crate) fn get_workbook<T: Transport>(
    client: &mut Client<'_, T>,
    input: &GetWorkbook,
) -> Result<Map<String, Value>, Failure> {
    let (book, item) = find_book(client, &input.workbook)?;
    let item = match item {
        Some(item) => item,
        None => client.get(&format!("{}?$select={ITEM_FIELDS}", book.item))?,
    };
    client.open_session(&book, false)?;
    let contents = contents(client, &book);
    client.close_session(&book);
    let mut out = item_summary(&item);
    out.append(&mut contents?);
    Ok(out)
}

/// The sheets, tables and range names of `book`.
///
/// # Errors
///
/// As [`Client::get`].
fn contents<T: Transport>(
    client: &mut Client<'_, T>,
    book: &Book,
) -> Result<Map<String, Value>, Failure> {
    let listed = client.get(&book.workbook("worksheets?$select=name,position,visibility"))?;
    let mut sheets = Vec::new();
    for sheet in list(&listed["value"]) {
        let name = text(&sheet["name"]);
        let used = client.get(&book.sheet(&name, "usedRange(valuesOnly=true)?$select=address"))?;
        let (_, rect) = located(&used)?;
        sheets.push(json!({
            "name": name,
            "position": sheet["position"],
            "visibility": sheet["visibility"],
            "usedRange": rect.a1(),
            "rows": rect.rows(),
            "columns": rect.columns(),
        }));
    }
    let listed = client.get(&book.workbook("tables?$select=name,showHeaders,showTotals"))?;
    let mut tables = Vec::new();
    for table in list(&listed["value"]) {
        let name = text(&table["name"]);
        let range = client.get(&book.table(&name, "range?$select=address"))?;
        let (sheet, rect) = located(&range)?;
        let headers = table["showHeaders"].as_bool().unwrap_or_default();
        let totals = table["showTotals"].as_bool().unwrap_or_default();
        let mut out = Map::new();
        out.insert("name".into(), json!(name));
        out.insert("worksheet".into(), json!(sheet));
        out.insert("address".into(), json!(rect.a1()));
        if headers {
            let header = client.get(&book.table(&name, "headerRowRange?$select=values"))?;
            out.insert("columns".into(), header["values"][0].clone());
        }
        let rows = rect.rows() - u32::from(headers) - u32::from(totals);
        out.insert("rows".into(), json!(rows));
        if totals {
            out.insert("totalsRow".into(), json!(true));
        }
        tables.push(Value::Object(out));
    }
    let listed = client.get(&book.workbook("names?$select=name,type,value,visible"))?;
    let names: Vec<Value> = list(&listed["value"])
        .iter()
        .map(|name| {
            let mut out = Map::new();
            put(&mut out, "name", &name["name"]);
            put(&mut out, "type", &name["type"]);
            put(&mut out, "refersTo", &name["value"]);
            if name["visible"] == json!(false) {
                out.insert("hidden".into(), json!(true));
            }
            Value::Object(out)
        })
        .collect();
    let mut out = Map::new();
    out.insert("worksheets".into(), Value::Array(sheets));
    out.insert("tables".into(), Value::Array(tables));
    out.insert("names".into(), Value::Array(names));
    Ok(out)
}

/// A worksheet to make: its name, the values to write from A1, and whether
/// to make them a table.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct NewSheet {
    /// The worksheet's name.
    pub(crate) name: String,
    /// Rows of cell values from A1, written as if typed.
    #[serde(default)]
    pub(crate) values: Option<Vec<Vec<Value>>>,
    /// `true`, or the table's name: the values become a table whose first
    /// row is its header.
    #[serde(default)]
    pub(crate) table: Option<TableSpec>,
}

/// Whether, and under which name, values become a table.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum TableSpec {
    /// `true` for a table Excel names, `false` for none.
    Flag(bool),
    /// A table with this name.
    Name(String),
}

/// A worksheet to fill, checked.
#[derive(Debug)]
pub(crate) struct Fill {
    /// The worksheet's name.
    pub(crate) name: String,
    /// The values from A1, and the range they cover.
    pub(crate) values: Option<(Vec<Vec<Value>>, Rect)>,
    /// The table to make of them: `Some(None)` for one Excel names.
    #[expect(
        clippy::option_option,
        reason = "no table, a table Excel names, or a named one"
    )]
    pub(crate) table: Option<Option<String>>,
}

impl Fill {
    /// `sheet` checked; `field` names it in errors.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] for a name, values or table Excel would
    /// refuse.
    pub(crate) fn of(field: &str, sheet: &NewSheet) -> Result<Self, Failure> {
        let name = sheet_name(&format!("{field} name"), &sheet.name)?;
        let values = match &sheet.values {
            Some(values) => {
                let (rows, columns) = grid(&format!("{field} values"), values, MAX_CELLS)?;
                let rect = Rect::sized(Cell::A1, rows, columns)
                    .ok_or_else(|| invalid(format!("{field} values do not fit in a worksheet")))?;
                Some((values.clone(), rect))
            }
            None => None,
        };
        let table = match &sheet.table {
            None | Some(TableSpec::Flag(false)) => None,
            Some(TableSpec::Flag(true)) => Some(None),
            Some(TableSpec::Name(table)) => {
                let table = table.trim();
                if !is_name(table) {
                    return Err(invalid(format!(
                        "{field} table {table:?} is not a table name Excel takes: a letter or _ \
                         first, then letters, digits, _ and ., and not a cell address"
                    )));
                }
                Some(Some(table.to_owned()))
            }
        };
        if table.is_some() && values.is_none() {
            return Err(invalid(format!(
                "{field} table needs values: the first row becomes the table's header"
            )));
        }
        Ok(Self {
            name,
            values,
            table,
        })
    }
}

/// Writes `fill`'s values on its sheet of `book` and makes the table, and
/// says what was made: the address written and the table, if any.
///
/// # Errors
///
/// As [`Client::patch`] and [`Client::post`].
pub(crate) fn fill_sheet<T: Transport>(
    client: &mut Client<'_, T>,
    book: &Book,
    fill: &Fill,
    out: &mut Map<String, Value>,
) -> Result<(), Failure> {
    let Some((values, rect)) = &fill.values else {
        return Ok(());
    };
    write_cells(client, book, &fill.name, *rect, values, None)?;
    out.insert("address".into(), json!(rect.a1()));
    let Some(name) = &fill.table else {
        return Ok(());
    };
    let body = json!({ "address": rect.a1(), "hasHeaders": true });
    let mut table = client.post(&book.sheet(&fill.name, "tables/add"), &body)?;
    if let Some(name) = name {
        let path = book.workbook(&format!("tables/{}", encode(&text(&table["id"]))));
        table = client.patch(&path, &json!({ "name": name }))?;
    }
    out.insert(
        "table".into(),
        json!({
            "name": table["name"],
            "worksheet": fill.name,
            "address": rect.a1(),
            "columns": values[0],
            "rows": rect.rows() - 1,
        }),
    );
    Ok(())
}

/// What `createWorkbook` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CreateWorkbook {
    /// The file's name; `.xlsx` is added when left out.
    name: String,
    /// The folder: a path in your `OneDrive`, or a link to a folder.
    #[serde(default)]
    folder: Option<String>,
    /// The worksheets, in order (one `Sheet1` when left out).
    #[serde(default)]
    sheets: Option<Vec<NewSheet>>,
    /// What to do when the folder has a file with that name.
    #[serde(default)]
    conflict: Option<Conflict>,
}

/// What to do when a file with the name exists.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Conflict {
    /// Refuse.
    #[default]
    Fail,
    /// Add a number to the new file's name.
    Rename,
    /// Overwrite the file.
    Replace,
}

impl Conflict {
    /// Graph's name for it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Fail => "fail",
            Self::Rename => "rename",
            Self::Replace => "replace",
        }
    }
}

/// The extensions of files the Excel API does not open.
const OTHER_TYPES: [&str; 6] = [".xls", ".xlsm", ".xlsb", ".csv", ".ods", ".numbers"];

/// Creates a workbook: uploads an `.xlsx` with the sheets named, then, in
/// one persistent session, writes the values and makes the tables. A
/// refusal after the upload is answered as `error` beside the workbook,
/// which exists by then.
///
/// # Errors
///
/// [`Failure::Connector`] for a name, folder or sheets Excel or `OneDrive`
/// would refuse; as [`Client::put_file`].
pub(crate) fn create_workbook<T: Transport>(
    client: &mut Client<'_, T>,
    input: &CreateWorkbook,
) -> Result<Map<String, Value>, Failure> {
    let file = file_name(&input.name)?;
    let fills = match &input.sheets {
        Some(sheets) if !sheets.is_empty() => sheets
            .iter()
            .enumerate()
            .map(|(at, sheet)| Fill::of(&format!("sheets[{at}]"), sheet))
            .collect::<Result<Vec<_>, _>>()?,
        _ => vec![Fill {
            name: "Sheet1".into(),
            values: None,
            table: None,
        }],
    };
    let names: Vec<&str> = fills.iter().map(|fill| fill.name.as_str()).collect();
    for (at, name) in names.iter().enumerate() {
        if names[..at]
            .iter()
            .any(|other| other.eq_ignore_ascii_case(name))
        {
            return Err(invalid(format!(
                "sheets name {name:?} is given twice: worksheet names differ in more than case"
            )));
        }
    }
    let folder = folder(client, input.folder.as_deref())?;
    let conflict = input.conflict.unwrap_or_default().as_str();
    let item = client.put_file(
        &format!("{folder}/{file}:/content?@microsoft.graph.conflictBehavior={conflict}"),
        xlsx::workbook(&names),
    )?;
    let book = Book::of(
        &text(&item["parentReference"]["driveId"]),
        &text(&item["id"]),
    );
    let mut out = item_summary(&item);
    out.insert("worksheets".into(), json!(names));
    if fills.iter().any(|fill| fill.values.is_some()) {
        let mut tables = Vec::new();
        let done = soft(fill_all(client, &book, &fills, &mut tables))?;
        client.close_session(&book);
        out.insert("tables".into(), Value::Array(tables));
        if let Err(error) = done {
            out.insert("error".into(), json!(error));
        }
    }
    Ok(out)
}

/// Writes every sheet's values and makes its table, in one persistent
/// session, collecting the tables made in `tables`.
///
/// # Errors
///
/// As [`fill_sheet`] and [`Client::open_session`].
fn fill_all<T: Transport>(
    client: &mut Client<'_, T>,
    book: &Book,
    fills: &[Fill],
    tables: &mut Vec<Value>,
) -> Result<(), Failure> {
    client.open_session(book, true)?;
    for fill in fills {
        let mut made = Map::new();
        fill_sheet(client, book, fill, &mut made)?;
        if let Some(table) = made.remove("table") {
            tables.push(table);
        }
    }
    Ok(())
}

/// The file name `given` with `.xlsx`, encoded for a path.
///
/// # Errors
///
/// [`Failure::Connector`] for another file type or a name `OneDrive` does
/// not take.
fn file_name(given: &str) -> Result<String, Failure> {
    let name = given.trim();
    let lower = name.to_ascii_lowercase();
    if let Some(other) = OTHER_TYPES.iter().find(|other| lower.ends_with(*other)) {
        return Err(invalid(format!(
            "name {given:?} is a {other} file: the Excel API makes .xlsx workbooks only"
        )));
    }
    if name.contains('/') {
        return Err(invalid(format!(
            "name {given:?} has a /: give the folder as folder"
        )));
    }
    let xlsx = std::path::Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("xlsx"));
    let name = if xlsx {
        name.to_owned()
    } else {
        format!("{name}.xlsx")
    };
    drive_path("name", &name)
}

/// The path of the folder to create the file in, ready for `/<name>:`:
/// your `OneDrive`'s root, a path in it, or the folder a link names.
///
/// # Errors
///
/// [`Failure::Connector`] for a folder that is none of those, or a link to
/// a file; as [`Client::get`].
fn folder<T: Transport>(
    client: &mut Client<'_, T>,
    given: Option<&str>,
) -> Result<String, Failure> {
    let given = given.map_or_default(str::trim);
    if given.to_ascii_lowercase().starts_with("https://") {
        let item = shared_item(client, given, "id,name,parentReference,folder")?;
        if item.get("folder").is_none() {
            return Err(invalid(format!(
                "folder {given:?} is a link to a file ({}), not a folder",
                text(&item["name"])
            )));
        }
        let book = Book::of(
            &text(&item["parentReference"]["driveId"]),
            &text(&item["id"]),
        );
        return Ok(format!("{}:", book.item));
    }
    let path = given.trim_matches('/');
    if path.is_empty() {
        return Ok("me/drive/root:".into());
    }
    if !given.starts_with('/') {
        return Err(invalid(format!(
            "folder {given:?} is not a folder: give a path in your OneDrive such as /Reports, or \
             a link to a folder"
        )));
    }
    Ok(format!("me/drive/root:/{}", drive_path("folder", path)?))
}
