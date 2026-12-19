// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Maintenance windows, which keep alerts from being sent while uptime
//! checks (by id or tag) are worked on: list, create or change, delete.

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{Failure, Transport};
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::checks::{deleted, trimmed};
use crate::{Client, Form, Id, Query, id_list, invalid, object, outcome, required, save};

/// The states a window is in.
const STATES: [&str; 3] = ["active", "paused", "pending"];

/// How often a window comes back.
const REPEATS: [&str; 5] = ["never", "1d", "1w", "2w", "1m"];

/// `listMaintenanceWindows`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListWindows {
    state: Option<String>,
}

/// Every maintenance window, or those in one state.
pub(crate) fn list_windows(
    client: &mut Client<'_, impl Transport>,
    args: &ListWindows,
) -> Result<Map<String, Value>, Failure> {
    let mut query = Query::new();
    if let Some(state) = &args.state {
        let state = state.trim();
        if !STATES.contains(&state) {
            return Err(invalid(format!(
                "state {state:?} is not one of {}",
                STATES.join(", ")
            )));
        }
        query.push(("state", state.to_owned()));
    }
    let (items, truncated) = client.pages("maintenance-windows", &query)?;
    let windows: Vec<Value> = items.iter().map(window_row).collect();
    let mut out = Map::new();
    out.insert("total".into(), json!(windows.len()));
    out.insert("windows".into(), Value::Array(windows));
    if truncated {
        out.insert("truncated".into(), json!(true));
    }
    Ok(out)
}

/// A window as the tools show it: `StatusCake`'s fields in `camelCase`,
/// with `tests` named `checkIds`, as `saveMaintenanceWindow` takes them.
fn window_row(item: &Value) -> Value {
    let row = object(item)
        .into_iter()
        .map(|(key, value)| {
            if key == "tests" {
                ("checkIds".to_owned(), value)
            } else {
                (key, value)
            }
        })
        .collect();
    Value::Object(row)
}

/// `saveMaintenanceWindow`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveWindow {
    window_id: Option<Id>,
    name: Option<String>,
    start_at: Option<String>,
    end_at: Option<String>,
    timezone: Option<String>,
    repeat_interval: Option<String>,
    check_ids: Option<Vec<Id>>,
    tags: Option<Vec<String>>,
}

/// Creates a window (no `windowId`) or changes the settings given of one,
/// and answers it.
pub(crate) fn save_window(
    client: &mut Client<'_, impl Transport>,
    args: &SaveWindow,
) -> Result<Map<String, Value>, Failure> {
    let id = args
        .window_id
        .as_ref()
        .map(|id| id.digits("windowId"))
        .transpose()?;
    let form = window_form(args, id.is_none())?;
    save(
        client,
        "maintenance-windows",
        id.as_deref(),
        &form,
        "window",
        &window_row,
    )
}

/// The form a window's create or update sends.
///
/// # Errors
///
/// [`Failure::Connector`] when a new window lacks a name, times, a time
/// zone or checks, or a setting is not one `StatusCake` takes.
fn window_form(args: &SaveWindow, creating: bool) -> Result<Form, Failure> {
    let start = args
        .start_at
        .as_deref()
        .map(|start| local_time("startAt", start))
        .transpose()?;
    let end = args
        .end_at
        .as_deref()
        .map(|end| local_time("endAt", end))
        .transpose()?;
    if let (Some((start, from)), Some((end, to))) = (&start, &end)
        && from >= to
    {
        return Err(invalid(format!(
            "startAt ({start}) must be before endAt ({end})"
        )));
    }
    let checks = args
        .check_ids
        .as_deref()
        .map(|ids| {
            ids.iter()
                .map(|id| id.digits("checkIds"))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    let tags = args.tags.as_deref().map(trimmed);
    if creating {
        let mut missing = Vec::new();
        for (field, given) in [
            ("name", args.name.is_some()),
            ("startAt", start.is_some()),
            ("endAt", end.is_some()),
            ("timezone", args.timezone.is_some()),
            (
                "checkIds or tags",
                checks.as_ref().is_some_and(|ids| !ids.is_empty())
                    || tags.as_ref().is_some_and(|tags| !tags.is_empty()),
            ),
        ] {
            if !given {
                missing.push(field);
            }
        }
        if !missing.is_empty() {
            return Err(invalid(format!(
                "a new maintenance window needs {}",
                missing.join(", ")
            )));
        }
    }
    let mut form = Form::default();
    if let Some(name) = &args.name {
        form.text("name", required("name", name)?);
    }
    if let Some((start, _)) = start {
        form.text("start_at", start);
    }
    if let Some((end, _)) = end {
        form.text("end_at", end);
    }
    if let Some(timezone) = &args.timezone {
        form.text("timezone", required("timezone", timezone)?);
    }
    if let Some(repeat) = &args.repeat_interval {
        let repeat = repeat.trim();
        if !REPEATS.contains(&repeat) {
            return Err(invalid(format!(
                "repeatInterval {repeat:?} is not one of {}",
                REPEATS.join(", ")
            )));
        }
        form.text("repeat_interval", repeat);
    }
    if let Some(checks) = checks {
        form.list("tests", &checks);
    }
    if let Some(tags) = tags {
        form.list("tags", &tags);
    }
    Ok(form)
}

/// A local date-time in the window's time zone, as `StatusCake` takes it
/// (`2026-12-20T01:30:00Z`, whose `Z` it ignores), and its order.
///
/// # Errors
///
/// [`Failure::Connector`] for anything but `YYYY-MM-DDTHH:MM[:SS]`, with or
/// without a `Z`; `field` names it.
fn local_time(field: &str, given: &str) -> Result<(String, i64), Failure> {
    let given = given.trim();
    let bare = given.strip_suffix('Z').unwrap_or(given);
    let bare = if bare.len() == 16 {
        format!("{bare}:00")
    } else {
        bare.to_owned()
    };
    let text = format!("{bare}Z");
    match parse_time(&text) {
        Some(order) if bare.len() == 19 && bare.as_bytes()[10] == b'T' => Ok((text, order)),
        _ => Err(invalid(format!(
            "{field} {given:?} is not a local date-time: give it as 2026-12-20T01:30:00, the \
             time in the window's timezone (an offset is not read)"
        ))),
    }
}

/// `deleteMaintenanceWindows`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeleteWindows {
    window_ids: Vec<Id>,
}

/// Deletes the windows given, reporting each.
pub(crate) fn delete_windows(
    client: &mut Client<'_, impl Transport>,
    args: &DeleteWindows,
) -> Result<Map<String, Value>, Failure> {
    let ids = id_list("windowIds", &args.window_ids)?;
    let mut results = Vec::new();
    for id in ids {
        let result = client.attempt(Method::Delete, &format!("maintenance-windows/{id}"), None)?;
        let mut item = Map::new();
        item.insert("id".into(), json!(id));
        results.push(outcome(item, result));
    }
    Ok(deleted(results))
}
