// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Object names as agents write them (`analytics.public.orders`,
//! `"Sales"."Q4 Orders"`), as Snowflake reads them: a name without double
//! quotes means its uppercase form, a quoted one exactly itself.

use super::{Failure, invalid};

/// One part of a dotted object name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Part {
    text: String,
    quoted: bool,
}

impl Part {
    /// The part as SQL: a plain identifier as it was written (Snowflake
    /// reads it in uppercase), anything else in double quotes.
    pub(crate) fn sql(&self) -> String {
        if !self.quoted && plain(&self.text) {
            self.text.clone()
        } else {
            format!("\"{}\"", self.text.replace('"', "\"\""))
        }
    }

    /// The name Snowflake stores: a plain identifier in uppercase, anything
    /// else as written. The SQL API's `database`, `schema`, `warehouse` and
    /// `role` fields take this form.
    pub(crate) fn resolved(&self) -> String {
        if !self.quoted && plain(&self.text) {
            self.text.to_ascii_uppercase()
        } else {
            self.text.clone()
        }
    }
}

/// Whether `text` is an identifier Snowflake takes without quotes.
fn plain(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
}

/// The parts of the dotted name `given`: dots inside double quotes belong
/// to the name, and `""` inside them is one quote.
///
/// # Errors
///
/// [`Failure::Connector`] for an empty part or an unclosed quote; `field`
/// names the input.
pub(crate) fn parts(field: &str, given: &str) -> Result<Vec<Part>, Failure> {
    let refused = || {
        invalid(format!(
            "{field} {given:?} is not an object name: write it as orders, \
             analytics.public.orders or \"Mixed Case\" (with double quotes when it has spaces, \
             dots or lowercase letters that matter)"
        ))
    };
    let mut out = Vec::new();
    let mut chars = given.trim().chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let mut text = String::new();
        let quoted = chars.next_if_eq(&'"').is_some();
        if quoted {
            loop {
                match chars.next() {
                    Some('"') if chars.next_if_eq(&'"').is_some() => text.push('"'),
                    Some('"') => break,
                    Some(c) => text.push(c),
                    None => return Err(refused()),
                }
            }
            while chars.next_if(|c| c.is_whitespace()).is_some() {}
        } else {
            while let Some(c) = chars.next_if(|c| *c != '.') {
                text.push(c);
            }
            text.truncate(text.trim_end().len());
        }
        if text.is_empty() || (!quoted && text.contains('"')) {
            return Err(refused());
        }
        out.push(Part { text, quoted });
        match chars.next() {
            None => return Ok(out),
            Some('.') => {}
            Some(_) => return Err(refused()),
        }
    }
}

/// The one part of `given`, an unqualified name (a database, schema,
/// warehouse or role), when one is given.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not a single name.
pub(crate) fn single(field: &str, given: Option<&String>) -> Result<Option<Part>, Failure> {
    let Some(given) = given.filter(|given| !given.trim().is_empty()) else {
        return Ok(None);
    };
    let mut found = parts(field, given)?;
    if found.len() > 1 {
        return Err(invalid(format!(
            "{field} {given:?} is one name, without dots (put a name that has dots in double \
             quotes)"
        )));
    }
    Ok(found.pop())
}

/// `text` as a SQL string literal: in single quotes, with quotes and
/// backslashes escaped.
pub(crate) fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "''"))
}
