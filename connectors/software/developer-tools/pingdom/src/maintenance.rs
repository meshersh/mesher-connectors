// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Maintenance windows (`/maintenance`) and their occurrences
//! (`/maintenance.occurrences`): while one runs, its checks raise no
//! alerts. Pingdom takes only future times, with `1` for "now".

use mesher_connectors_kit::time::DAY;
use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Client, Query, int, invalid, iso, iso_of, joined, list, moment, put, required};

/// How a window repeats.
const RECURRENCES: [&str; 4] = ["none", "day", "week", "month"];

/// `listMaintenance`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListMaintenance {
    window_id: Option<u64>,
    from: Option<String>,
    to: Option<String>,
}

/// The maintenance windows (or one), each with its checks and the
/// occurrences due in a period.
pub(crate) fn list_maintenance(
    client: &mut Client<'_, impl Transport>,
    args: &ListMaintenance,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let from = args
        .from
        .as_deref()
        .map_or(Ok(now), |from| moment("from", from, now))?;
    let to = args
        .to
        .as_deref()
        .map_or(Ok(from + 30 * DAY), |to| moment("to", to, now))?;
    if from >= to {
        return Err(invalid(format!(
            "from ({}) must be before to ({})",
            iso(from),
            iso(to)
        )));
    }
    let mut span: Query = vec![("from", from.to_string()), ("to", to.to_string())];
    let windows = if let Some(id) = args.window_id {
        let body = client.get(&format!("maintenance/{id}"), &Query::new())?;
        span.insert(0, ("maintenanceid", id.to_string()));
        vec![body["maintenance"].clone()]
    } else {
        let query: Query = vec![("orderby", "from".to_owned()), ("order", "asc".to_owned())];
        let body = client.get("maintenance", &query)?;
        list(&body["maintenance"]).to_vec()
    };
    let occurrences = client.get("maintenance.occurrences", &span)?;
    let occurrences = list(&occurrences["occurrences"]);
    let windows: Vec<Value> = windows
        .iter()
        .map(|window| {
            let mut out = window_of(window);
            let mine: Vec<Value> = occurrences
                .iter()
                .filter(|o| int(&o["maintenanceid"]) == int(&window["id"]))
                .map(|o| {
                    json!({ "id": o["id"], "from": iso_of(&o["from"]), "to": iso_of(&o["to"]) })
                })
                .collect();
            out.insert("occurrences".into(), Value::Array(mine));
            Value::Object(out)
        })
        .collect();
    structured(&json!({
        "from": iso(from),
        "to": iso(to),
        "count": windows.len(),
        "windows": windows,
    }))
}

/// A window as answers show it.
fn window_of(window: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "id", int(&window["id"]).map(|id| json!(id)));
    put(&mut out, "description", window.get("description").cloned());
    put(&mut out, "from", iso_of(&window["from"]));
    put(&mut out, "to", iso_of(&window["to"]));
    put(
        &mut out,
        "recurrence",
        window.get("recurrencetype").cloned(),
    );
    put(
        &mut out,
        "repeatEvery",
        int(&window["repeatevery"]).map(|n| json!(n)),
    );
    put(&mut out, "effectiveTo", iso_of(&window["effectiveto"]));
    for (key, name) in [("uptime", "checkIds"), ("tms", "transactionCheckIds")] {
        let ids: Vec<Value> = list(&window["checks"][key])
            .iter()
            .filter_map(|id| int(id).map(|id| json!(id)))
            .collect();
        out.insert(name.into(), Value::Array(ids));
    }
    out
}

/// The input of `scheduleMaintenance` and `updateMaintenance`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct WindowInput {
    window_id: Option<u64>,
    occurrence_id: Option<u64>,
    description: Option<String>,
    from: Option<String>,
    to: Option<String>,
    recurrence: Option<String>,
    repeat_every: Option<u32>,
    effective_to: Option<String>,
    check_ids: Option<Vec<u64>>,
    transaction_check_ids: Option<Vec<u64>>,
}

/// A time Pingdom takes for a window: `now` is `1`, anything else must be
/// in the future.
fn future(field: &str, given: &str, now: i64) -> Result<i64, Failure> {
    if given.trim() == "now" {
        return Ok(1);
    }
    let at = moment(field, given, now)?;
    if at <= now {
        return Err(invalid(format!(
            "{field} ({}) is past: Pingdom takes only future times (or now)",
            iso(at)
        )));
    }
    Ok(at)
}

/// The body of a window's POST or PUT, from the settings given, with the
/// names of those set, in camelCase.
fn window_body(
    args: &WindowInput,
    now: i64,
) -> Result<(Map<String, Value>, Vec<&'static str>), Failure> {
    let mut body = Map::new();
    let mut changed = Vec::new();
    if let Some(description) = &args.description {
        body.insert(
            "description".into(),
            json!(required("description", description)?),
        );
        changed.push("description");
    }
    for (name, key, given) in [
        ("from", "from", &args.from),
        ("to", "to", &args.to),
        ("effectiveTo", "effectiveto", &args.effective_to),
    ] {
        if let Some(given) = given {
            body.insert(key.into(), json!(future(name, given, now)?));
            changed.push(name);
        }
    }
    let at = |key: &str| body.get(key).and_then(int);
    if let (Some(from), Some(to)) = (at("from"), at("to"))
        && from != 1
        && to <= from
    {
        return Err(invalid("to must be after from"));
    }
    if let Some(recurrence) = &args.recurrence {
        if !RECURRENCES.contains(&recurrence.as_str()) {
            return Err(invalid(format!(
                "recurrence {recurrence:?} is not one of {}",
                RECURRENCES.join(", ")
            )));
        }
        body.insert("recurrencetype".into(), json!(recurrence));
        changed.push("recurrence");
    }
    if let Some(every) = args.repeat_every {
        body.insert("repeatevery".into(), json!(every));
        changed.push("repeatEvery");
    }
    for (name, key, ids) in [
        ("checkIds", "uptimeids", &args.check_ids),
        ("transactionCheckIds", "tmsids", &args.transaction_check_ids),
    ] {
        if let Some(ids) = ids {
            body.insert(key.into(), json!(ids));
            changed.push(name);
        }
    }
    Ok((body, changed))
}

/// A new maintenance window, once or recurring, over some checks.
pub(crate) fn schedule_maintenance(
    client: &mut Client<'_, impl Transport>,
    args: &WindowInput,
    now: i64,
) -> Result<ToolResponse, Failure> {
    if args.window_id.is_some() || args.occurrence_id.is_some() {
        return Err(invalid(
            "scheduleMaintenance makes a new window: updateMaintenance changes one",
        ));
    }
    for (field, given) in [
        ("description", args.description.is_some()),
        ("from", args.from.is_some()),
        ("to", args.to.is_some()),
    ] {
        if !given {
            return Err(invalid(format!("{field} is missing")));
        }
    }
    let (body, _) = window_body(args, now)?;
    let created = client.call(
        Method::Post,
        "maintenance",
        &Query::new(),
        Some(&Value::Object(body.clone())),
    )?;
    let mut window = Map::new();
    put(&mut window, "id", created["maintenance"].get("id").cloned());
    put(&mut window, "description", body.get("description").cloned());
    for (key, name) in [
        ("from", "from"),
        ("to", "to"),
        ("effectiveto", "effectiveTo"),
    ] {
        let at = body
            .get(key)
            .and_then(int)
            .map(|at| if at == 1 { now } else { at });
        put(&mut window, name, at.map(|at| json!(iso(at))));
    }
    put(
        &mut window,
        "recurrence",
        Some(body.get("recurrencetype").cloned().unwrap_or(json!("none"))),
    );
    put(&mut window, "repeatEvery", body.get("repeatevery").cloned());
    window.insert(
        "checkIds".into(),
        json!(args.check_ids.clone().unwrap_or_default()),
    );
    window.insert(
        "transactionCheckIds".into(),
        json!(args.transaction_check_ids.clone().unwrap_or_default()),
    );
    structured(&json!({ "window": window }))
}

/// Changes a window's settings (those given), or moves one occurrence.
pub(crate) fn update_maintenance(
    client: &mut Client<'_, impl Transport>,
    args: &WindowInput,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let (body, changed) = window_body(args, now)?;
    if changed.is_empty() {
        return Err(invalid("nothing to change: give at least one setting"));
    }
    let (path, key, id) = match (args.window_id, args.occurrence_id) {
        (Some(id), None) => (format!("maintenance/{id}"), "windowId", id),
        (None, Some(id)) => {
            if let Some(other) = changed.iter().find(|name| !["from", "to"].contains(name)) {
                return Err(invalid(format!(
                    "an occurrence takes only from and to, not {other}: change its window \
                     with windowId"
                )));
            }
            (format!("maintenance.occurrences/{id}"), "occurrenceId", id)
        }
        _ => {
            return Err(invalid(
                "give windowId (the window) or occurrenceId (one occurrence of it)",
            ));
        }
    };
    let answer = client.call(
        Method::Put,
        &path,
        &Query::new(),
        Some(&Value::Object(body)),
    )?;
    let mut out = Map::new();
    out.insert(key.into(), json!(id));
    out.insert("changed".into(), json!(changed));
    put(&mut out, "message", answer.get("message").cloned());
    structured(&Value::Object(out))
}

/// `deleteMaintenance`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeleteMaintenance {
    window_ids: Option<Vec<u64>>,
    occurrence_ids: Option<Vec<u64>>,
}

/// Deletes future windows and occurrences, saying what Pingdom answered.
pub(crate) fn delete_maintenance(
    client: &mut Client<'_, impl Transport>,
    args: &DeleteMaintenance,
) -> Result<ToolResponse, Failure> {
    let windows = args.window_ids.clone().unwrap_or_default();
    let occurrences = args.occurrence_ids.clone().unwrap_or_default();
    if windows.is_empty() && occurrences.is_empty() {
        return Err(invalid("name what to delete: windowIds or occurrenceIds"));
    }
    let mut results = Vec::new();
    for (name, path, key, ids) in [
        ("windowIds", "maintenance", "maintenanceids", windows),
        (
            "occurrenceIds",
            "maintenance.occurrences",
            "occurenceids",
            occurrences,
        ),
    ] {
        if ids.is_empty() {
            continue;
        }
        let query: Query = vec![(key, joined(&ids))];
        let mut out = Map::new();
        out.insert(name.into(), json!(ids));
        match client.attempt(Method::Delete, path, &query, None)? {
            Ok(answer) => {
                out.insert("deleted".into(), json!(true));
                put(&mut out, "message", answer.get("message").cloned());
            }
            Err(refusal) => {
                out.insert("error".into(), json!(refusal));
            }
        }
        results.push(Value::Object(out));
    }
    structured(&json!({ "results": results }))
}
