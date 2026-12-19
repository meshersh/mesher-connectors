// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! A1 addresses (`B2`, `A1:D20`, `A:C`, `2:5`, `'Q3 Sales'!A1:B9`), range
//! names and worksheet and table names, as Excel takes them.

use serde_json::Value;

use crate::{Failure, invalid, text, upstream};

/// The columns a worksheet has (`XFD`).
pub(crate) const MAX_COLUMNS: u32 = 16_384;

/// The rows a worksheet has.
pub(crate) const MAX_ROWS: u32 = 1_048_576;

/// A cell, by 1-based column and row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Cell {
    /// The column: 1 is `A`.
    pub(crate) col: u32,
    /// The row: 1 is the first.
    pub(crate) row: u32,
}

impl Cell {
    /// The top-left cell of a sheet.
    pub(crate) const A1: Self = Self { col: 1, row: 1 };

    /// The cell's address, such as `B2`.
    pub(crate) fn a1(self) -> String {
        format!("{}{}", column_name(self.col), self.row)
    }
}

/// A rectangle of cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rect {
    /// The top-left cell.
    pub(crate) first: Cell,
    /// The bottom-right cell.
    pub(crate) last: Cell,
}

impl Rect {
    /// The rectangle of `rows` by `columns` cells from `first`, when it fits
    /// in a sheet.
    pub(crate) fn sized(first: Cell, rows: usize, columns: usize) -> Option<Self> {
        let last = |start: u32, count: usize, max: u32| {
            let count = u64::try_from(count).unwrap_or(u64::MAX);
            let last = u64::from(start).saturating_add(count) - 1;
            u32::try_from(last).ok().filter(|last| *last <= max)
        };
        let last_row = last(first.row, rows, MAX_ROWS)?;
        let last_col = last(first.col, columns, MAX_COLUMNS)?;
        Some(Self {
            first,
            last: Cell {
                col: last_col,
                row: last_row,
            },
        })
    }

    /// How many rows it spans.
    pub(crate) fn rows(self) -> u32 {
        self.last.row - self.first.row + 1
    }

    /// How many columns it spans.
    pub(crate) fn columns(self) -> u32 {
        self.last.col - self.first.col + 1
    }

    /// Its address: `B2` for one cell, else `B2:D9`.
    pub(crate) fn a1(self) -> String {
        if self.first == self.last {
            self.first.a1()
        } else {
            format!("{}:{}", self.first.a1(), self.last.a1())
        }
    }

    /// The rows `offset..offset + max` of it, when any are left.
    pub(crate) fn window(self, offset: u64, max: u64) -> Option<Self> {
        let start = u64::from(self.first.row).saturating_add(offset);
        let end = start.saturating_add(max - 1).min(u64::from(self.last.row));
        let start = u32::try_from(start)
            .ok()
            .filter(|start| *start <= self.last.row)?;
        let end = u32::try_from(end).unwrap_or(self.last.row);
        Some(Self {
            first: Cell {
                col: self.first.col,
                row: start,
            },
            last: Cell {
                col: self.last.col,
                row: end,
            },
        })
    }
}

/// What an address names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Target {
    /// Cells: `B2`, `A1:D20`.
    Cells(Rect),
    /// Whole columns or rows: `A:C`, `2:5` (written as given, upper case).
    Lines(String),
    /// A range name: `SalesData`.
    Name(String),
}

/// The sheet an address names and the rest: `'Q3 Sales'!A1:B9` is
/// `Q3 Sales` and `A1:B9`.
pub(crate) fn split_sheet(given: &str) -> (Option<String>, String) {
    let Some((sheet, rest)) = given.rsplit_once('!') else {
        return (None, given.trim().to_owned());
    };
    let sheet = sheet.trim();
    let sheet = sheet
        .strip_prefix('\'')
        .and_then(|inner| inner.strip_suffix('\''))
        .map_or_else(|| sheet.to_owned(), |inner| inner.replace("''", "'"));
    (Some(sheet), rest.trim().to_owned())
}

/// What `given` (without a sheet) names, if it is an address or a name.
pub(crate) fn target(given: &str) -> Option<Target> {
    let plain = given.replace('$', "").to_ascii_uppercase();
    if let Some(rect) = rect(&plain) {
        return Some(Target::Cells(rect));
    }
    if let Some((from, to)) = plain.split_once(':') {
        let columns = column(from).zip(column(to));
        let rows = row(from).zip(row(to));
        return match (columns, rows) {
            (Some((from, to)), _) | (_, Some((from, to))) if from <= to => {
                Some(Target::Lines(plain))
            }
            _ => None,
        };
    }
    is_name(given).then(|| Target::Name(given.to_owned()))
}

/// The cells `given` names: `B2` or `B2:D9` (upper case, without `$`).
pub(crate) fn rect(given: &str) -> Option<Rect> {
    let (first, last) = given.split_once(':').unwrap_or((given, given));
    let first = cell(first)?;
    let last = cell(last)?;
    (first.col <= last.col && first.row <= last.row).then_some(Rect { first, last })
}

/// The sheet and cells of a range Graph answered (`address`, such as
/// `Sheet1!A2:D20`).
///
/// # Errors
///
/// [`Failure::Connector`] when the answer has no such address.
pub(crate) fn located(answer: &Value) -> Result<(String, Rect), Failure> {
    let address = text(&answer["address"]);
    let (sheet, cells) = split_sheet(&address);
    let rect = rect(&cells.replace('$', "").to_ascii_uppercase());
    match (sheet, rect) {
        (Some(sheet), Some(rect)) => Ok((sheet, rect)),
        _ => Err(upstream(format!(
            "a range address that could not be read ({address:?})"
        ))),
    }
}

/// The cell `given` names: `B2` (upper case).
fn cell(given: &str) -> Option<Cell> {
    let split = given.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = given.split_at(split);
    Some(Cell {
        col: column(letters)?,
        row: row(digits)?,
    })
}

/// The column `letters` names (`A` is 1), up to `XFD`.
fn column(letters: &str) -> Option<u32> {
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let mut col = 0;
    for byte in letters.bytes() {
        if !byte.is_ascii_uppercase() {
            return None;
        }
        col = col * 26 + u32::from(byte - b'A' + 1);
    }
    (col <= MAX_COLUMNS).then_some(col)
}

/// The row `digits` names, from 1.
fn row(digits: &str) -> Option<u32> {
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    digits
        .parse()
        .ok()
        .filter(|row| (1..=MAX_ROWS).contains(row))
}

/// The letters of column `col` (1 is `A`).
pub(crate) fn column_name(col: u32) -> String {
    let mut out = Vec::new();
    let mut rest = col;
    while rest > 0 {
        let digit = (rest - 1) % 26;
        out.push(char::from(b'A' + u8::try_from(digit).unwrap_or_default()));
        rest = (rest - 1) / 26;
    }
    out.iter().rev().collect()
}

/// Whether `given` can be a defined name or a table name: a letter, `_` or
/// `\` first, then letters, digits, `_` and `.`, and not a cell address.
pub(crate) fn is_name(given: &str) -> bool {
    let mut chars = given.chars();
    let first = chars
        .next()
        .is_some_and(|c| c.is_alphabetic() || matches!(c, '_' | '\\'));
    first
        && given.chars().count() <= 255
        && chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
        && cell(&given.to_ascii_uppercase()).is_none()
}

/// A worksheet name Excel takes: 1 to 31 characters, none of `[ ] : * ? /
/// \`, not starting or ending with `'`, and not `History`.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not one; `field` names the input.
pub(crate) fn sheet_name(field: &str, given: &str) -> Result<String, Failure> {
    let name = given.trim();
    let problem = if name.is_empty() {
        Some("is empty")
    } else if name.chars().count() > 31 {
        Some("is longer than 31 characters")
    } else if name.contains(['[', ']', ':', '*', '?', '/', '\\']) {
        Some("has one of [ ] : * ? / \\")
    } else if name.starts_with('\'') || name.ends_with('\'') {
        Some("starts or ends with '")
    } else if name.eq_ignore_ascii_case("history") {
        Some("is a name Excel keeps for itself")
    } else {
        None
    };
    match problem {
        Some(problem) => Err(invalid(format!(
            "{field} {given:?} {problem}: Excel does not take it as a worksheet name"
        ))),
        None => Ok(name.to_owned()),
    }
}
