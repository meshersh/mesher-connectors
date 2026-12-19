// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `readRange` and `writeRange`: a sheet's data, an address, a range name or
//! a table's rows, read a page of rows at a time; values written from a
//! top-left cell or below a sheet's data.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::address::{Cell, Rect, Target, located, split_sheet, target};
use crate::{
    Book, Client, Failure, Transport, bounded, encode, find_book, grid, invalid, list, text,
};

/// The most cells `writeRange` writes in one call.
pub(crate) const MAX_CELLS: usize = 100_000;

/// What `readRange` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReadRange {
    /// The workbook, as `findWorkbooks` answers it, a path or a link.
    workbook: String,
    /// The worksheet's name.
    #[serde(default)]
    sheet: Option<String>,
    /// An address (`A1:D20`, `A:C`, `Sheet1!A1:B9`) or a range name.
    #[serde(default)]
    address: Option<String>,
    /// A table's name.
    #[serde(default)]
    table: Option<String>,
    /// Rows to skip from the top.
    #[serde(default)]
    offset: Option<u64>,
    /// Rows to answer, 1 to 1000 (100).
    #[serde(default)]
    max_rows: Option<u64>,
    /// Raw values, the text Excel shows, or formulas.
    #[serde(default)]
    values_as: Option<ValuesAs>,
}

/// Which grid of a range to read.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ValuesAs {
    /// Numbers, text and booleans; dates as serial numbers.
    #[default]
    Values,
    /// What each cell shows, formatted.
    Text,
    /// Formulas, and the values of cells without one.
    Formulas,
}

impl ValuesAs {
    /// Graph's name for the grid.
    fn field(self) -> &'static str {
        match self {
            Self::Values => "values",
            Self::Text => "text",
            Self::Formulas => "formulas",
        }
    }
}

/// Where the rows to read are.
enum Source {
    /// A table's data rows.
    Table(String),
    /// A sheet's data, or the data within whole columns or rows of it.
    Used(String, Option<String>),
    /// Cells of a sheet.
    Cells(String, Rect),
    /// A range name.
    Name(String),
}

/// Reads a page of rows.
///
/// # Errors
///
/// [`Failure::Connector`] for input that names no range; as
/// [`Client::get`].
pub(crate) fn read_range<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ReadRange,
) -> Result<Map<String, Value>, Failure> {
    let max = bounded("maxRows", input.max_rows, 100, 1, 1000)?;
    let offset = input.offset.unwrap_or_default();
    let source = source(input)?;
    let (book, _) = find_book(client, &input.workbook)?;
    let mut out = Map::new();
    let mut table_of = Map::new();
    let (sheet, rect) = match source {
        Source::Table(table) => {
            let header = client.get(&book.table(&table, "headerRowRange?$select=values"))?;
            let body = client.get(&book.table(&table, "dataBodyRange?$select=address"))?;
            table_of.insert("table".into(), json!(table));
            table_of.insert("headers".into(), header["values"][0].clone());
            located(&body)?
        }
        Source::Used(sheet, lines) => {
            let rest = match lines {
                Some(lines) => format!("range(address='{lines}')/usedRange(valuesOnly=true)"),
                None => "usedRange(valuesOnly=true)".to_owned(),
            };
            located(&client.get(&book.sheet(&sheet, &format!("{rest}?$select=address")))?)?
        }
        Source::Cells(sheet, rect) => (sheet, rect),
        Source::Name(name) => located(
            &client
                .get(&book.workbook(&format!("names/{}/range?$select=address", encode(&name))))?,
        )?,
    };
    out.insert("worksheet".into(), json!(sheet));
    out.insert("address".into(), json!(rect.a1()));
    out.append(&mut table_of);
    let values = match rect.window(offset, max) {
        Some(window) => {
            let field = input.values_as.unwrap_or_default().field();
            let answer = client.get(&book.sheet(
                &sheet,
                &format!("range(address='{}')?$select=address,{field}", window.a1()),
            ))?;
            out.insert("firstRow".into(), json!(window.first.row));
            answer[field].clone()
        }
        None => json!([]),
    };
    let rows = u64::try_from(list(&values).len()).unwrap_or_default();
    let total = u64::from(rect.rows());
    let more = offset.saturating_add(rows) < total;
    out.insert("totalRows".into(), json!(total));
    out.insert("rows".into(), json!(rows));
    out.insert("values".into(), values);
    out.insert("more".into(), json!(more));
    if more {
        out.insert("nextOffset".into(), json!(offset + rows));
    }
    Ok(out)
}

/// Where `input` says the rows are.
///
/// # Errors
///
/// [`Failure::Connector`] when it names no range, or two.
fn source(input: &ReadRange) -> Result<Source, Failure> {
    let given = |value: &Option<String>| {
        value
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let (sheet, address, table) = (
        given(&input.sheet),
        given(&input.address),
        given(&input.table),
    );
    if let Some(table) = table {
        if sheet.is_some() || address.is_some() {
            return Err(invalid(
                "give table alone: a table knows its sheet and range",
            ));
        }
        return Ok(Source::Table(table));
    }
    let Some(address) = address else {
        return match sheet {
            Some(sheet) => Ok(Source::Used(sheet, None)),
            None => Err(invalid(
                "give sheet (its data), sheet and address, a range name as address, or table",
            )),
        };
    };
    let (sheet, cells) = sheet_of(sheet, &address)?;
    match (target(&cells), sheet) {
        (Some(Target::Name(name)), None) => Ok(Source::Name(name)),
        (Some(Target::Cells(rect)), Some(sheet)) => Ok(Source::Cells(sheet, rect)),
        (Some(Target::Lines(lines)), Some(sheet)) => Ok(Source::Used(sheet, Some(lines))),
        (Some(Target::Name(_)), Some(_)) => Err(invalid(format!(
            "address {address:?} is a range name: give it without sheet"
        ))),
        (Some(_), None) => Err(invalid(format!(
            "address {address:?} needs a sheet: give sheet, or write it as Sheet1!{cells}"
        ))),
        (None, _) => Err(invalid(format!(
            "address {address:?} is not an address such as A1:D20, A:C or 2:5, nor a range name"
        ))),
    }
}

/// The sheet an address is on and the address without it: the sheet in
/// the address, else `sheet`.
///
/// # Errors
///
/// [`Failure::Connector`] when both name a sheet, and differ.
fn sheet_of(sheet: Option<String>, address: &str) -> Result<(Option<String>, String), Failure> {
    let (named, cells) = split_sheet(address);
    match (named, sheet) {
        (Some(named), Some(sheet)) if !named.eq_ignore_ascii_case(&sheet) => Err(invalid(format!(
            "address {address:?} is on sheet {named:?}, not {sheet:?}: give one sheet"
        ))),
        (Some(named), _) => Ok((Some(named), cells)),
        (None, sheet) => Ok((sheet, cells)),
    }
}

/// What `writeRange` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct WriteRange {
    /// The workbook, as `findWorkbooks` answers it, a path or a link.
    workbook: String,
    /// The worksheet's name.
    #[serde(default)]
    sheet: Option<String>,
    /// The top-left cell (`B2`), or the whole range (`B2:D4`).
    #[serde(default)]
    address: Option<String>,
    /// Rows of cell values, written as if typed.
    values: Vec<Vec<Value>>,
    /// Write below the sheet's data instead of at an address.
    #[serde(default)]
    append: bool,
    /// A number format for every cell written (`yyyy-mm-dd`, `0.00`).
    #[serde(default)]
    number_format: Option<String>,
}

/// Writes rows of values.
///
/// # Errors
///
/// [`Failure::Connector`] for values or an address Excel would refuse; as
/// [`Client::patch`].
pub(crate) fn write_range<T: Transport>(
    client: &mut Client<'_, T>,
    input: &WriteRange,
) -> Result<Map<String, Value>, Failure> {
    let (rows, columns) = grid("values", &input.values, MAX_CELLS)?;
    let address = input.address.as_deref().map_or_default(str::trim);
    let sheet = input
        .sheet
        .as_deref()
        .map(str::trim)
        .filter(|sheet| !sheet.is_empty())
        .map(str::to_owned);
    let (sheet, cells) = sheet_of(sheet, address)?;
    let Some(sheet) = sheet else {
        return Err(invalid("give sheet: the worksheet to write on"));
    };
    let first = match (input.append, cells.is_empty()) {
        (true, false) => {
            return Err(invalid(
                "give address or append, not both: append writes below the sheet's data",
            ));
        }
        (false, true) => {
            return Err(invalid(
                "give address (the top-left cell, such as A1) or append: true",
            ));
        }
        (true, true) => None,
        (false, false) => Some(top_left(&cells, rows, columns)?),
    };
    let (book, _) = find_book(client, &input.workbook)?;
    let first = match first {
        Some(first) => first,
        None => below_data(client, &book, &sheet)?,
    };
    let Some(rect) = Rect::sized(first, rows, columns) else {
        return Err(invalid(format!(
            "{rows} rows from {} go past the end of the sheet",
            first.a1()
        )));
    };
    let written = write_cells(
        client,
        &book,
        &sheet,
        rect,
        &input.values,
        input.number_format.as_deref(),
    )?;
    let mut out = Map::new();
    out.insert("worksheet".into(), json!(sheet));
    out.insert("address".into(), json!(rect.a1()));
    out.insert("rows".into(), json!(rows));
    out.insert("columns".into(), json!(columns));
    out.insert("values".into(), written["values"].clone());
    Ok(out)
}

/// The cell `cells` starts at, when it is one cell or a range as big as the
/// values.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not.
fn top_left(cells: &str, rows: usize, columns: usize) -> Result<Cell, Failure> {
    let Some(Target::Cells(rect)) = target(cells) else {
        return Err(invalid(format!(
            "address {cells:?} is not a cell or range such as B2 or B2:D4"
        )));
    };
    let fits = rect.first == rect.last
        || (usize::try_from(rect.rows()).ok() == Some(rows)
            && usize::try_from(rect.columns()).ok() == Some(columns));
    if fits {
        Ok(rect.first)
    } else {
        Err(invalid(format!(
            "address {cells} is {} rows by {} columns but values are {rows} by {columns}: give \
             the top-left cell alone",
            rect.rows(),
            rect.columns()
        )))
    }
}

/// The first cell below `sheet`'s data, in its first column (A1 on an
/// empty sheet).
///
/// # Errors
///
/// As [`Client::get`].
fn below_data<T: Transport>(
    client: &mut Client<'_, T>,
    book: &Book,
    sheet: &str,
) -> Result<Cell, Failure> {
    let used = client.get(&book.sheet(sheet, "usedRange(valuesOnly=true)?$select=address"))?;
    let (_, rect) = located(&used)?;
    if rect.first == Cell::A1 && rect.last == Cell::A1 {
        let cell = client.get(&book.sheet(sheet, "range(address='A1')?$select=values"))?;
        if text(&cell["values"][0][0]).is_empty() {
            return Ok(Cell::A1);
        }
    }
    Ok(Cell {
        col: rect.first.col,
        row: rect.last.row + 1,
    })
}

/// Writes `values` into `rect` of `sheet`, with `format` as every cell's
/// number format when given, and answers the range Excel holds now.
///
/// # Errors
///
/// As [`Client::patch`].
pub(crate) fn write_cells<T: Transport>(
    client: &mut Client<'_, T>,
    book: &Book,
    sheet: &str,
    rect: Rect,
    values: &[Vec<Value>],
    format: Option<&str>,
) -> Result<Value, Failure> {
    let mut body = Map::new();
    body.insert("values".into(), json!(values));
    if let Some(format) = format.filter(|format| !format.trim().is_empty()) {
        let row = vec![format; values[0].len()];
        body.insert("numberFormat".into(), json!(vec![row; values.len()]));
    }
    client.patch(
        &book.sheet(sheet, &format!("range(address='{}')", rect.a1())),
        &Value::Object(body),
    )
}
