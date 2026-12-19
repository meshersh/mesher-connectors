// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Dashboards: find, open with what each widget shows (and its rows), and
//! build (create, rename, tag, publish, add and remove widgets, archive).

use super::jobs::{DEFAULT_WAIT, MAX_WAIT, Outcome, follow, rows_of, values};
use super::queries::MAX_PAGE_SIZE;
use super::{
    Client, Failure, Id, Map, Query, Transport, Value, api_error, bounded, encode, flag, invalid,
    json, list, number_of, optional, paging, put, required, soft, tags,
};
use serde::Deserialize;

/// The columns of Redash's dashboard grid.
const COLUMNS: u64 = 12;

/// The most rows `getDashboard` shows per widget.
const MAX_WIDGET_ROWS: u64 = 200;

/// What `listDashboards` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListDashboards {
    search: Option<String>,
    tags: Option<Vec<String>>,
    mine: Option<bool>,
    page: Option<u64>,
    page_size: Option<u64>,
}

/// What `getDashboard` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetDashboard {
    dashboard: Id,
    rows: Option<u64>,
    wait_seconds: Option<u64>,
}

/// What `saveDashboard` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveDashboard {
    dashboard: Option<Id>,
    name: Option<String>,
    tags: Option<Vec<String>>,
    publish: Option<bool>,
    archive: Option<bool>,
    add_widgets: Option<Vec<NewWidget>>,
    remove_widgets: Option<Vec<Id>>,
}

/// A widget to add.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct NewWidget {
    visualization_id: Option<Id>,
    query_id: Option<Id>,
    text: Option<String>,
    width: Option<Width>,
    height: Option<u64>,
}

/// How wide a widget is.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Width {
    /// Half the grid, six columns.
    Half,
    /// The whole grid.
    Full,
}

/// What a new widget shows.
enum Shows {
    Visualization(u64),
    QueryOf(u64),
    Text(String),
}

/// A widget to add, checked: what it shows and its size in grid cells.
struct Planned {
    shows: Shows,
    width: u64,
    height: u64,
}

/// A dashboard as agents name it.
enum Board {
    /// By its id (`12`, `12-sales-overview`, a dashboard's URL).
    Id(u64),
    /// By its slug (`sales-overview`).
    Slug(String),
}

/// Lists dashboards, found by words and tags.
pub(crate) fn list_dashboards<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListDashboards,
) -> Result<Map<String, Value>, Failure> {
    let page = bounded("page", input.page, 1, 1, 100_000)?;
    let size = bounded("pageSize", input.page_size, 25, 1, MAX_PAGE_SIZE)?;
    let path = if input.mine == Some(true) {
        "dashboards/my"
    } else {
        "dashboards"
    };
    let mut query = Query::new();
    if let Some(search) = optional(input.search.as_ref()) {
        query.push(("q", search));
    }
    for tag in tags(input.tags.as_ref()) {
        query.push(("tags", tag));
    }
    query.push(("page", page.to_string()));
    query.push(("page_size", size.to_string()));
    let answer = client.get(path, &query)?;
    let mut out = paging(&answer);
    let dashboards: Vec<Value> = list(&answer["results"])
        .iter()
        .map(|dashboard| Value::Object(summary(client, dashboard)))
        .collect();
    out.insert("dashboards".into(), Value::Array(dashboards));
    Ok(out)
}

/// Opens a dashboard with its widgets and, with `rows`, what each widget's
/// query answers.
pub(crate) fn get_dashboard<T: Transport>(
    client: &mut Client<'_, T>,
    input: &GetDashboard,
) -> Result<Map<String, Value>, Failure> {
    let rows = bounded("rows", input.rows, 0, 0, MAX_WIDGET_ROWS)?;
    let wait = bounded("waitSeconds", input.wait_seconds, DEFAULT_WAIT, 0, MAX_WAIT)?;
    let dashboard = match board(&input.dashboard)? {
        Board::Id(id) => client.get(&format!("dashboards/{id}"), &Query::new())?,
        Board::Slug(slug) => client.get(
            &format!("dashboards/{}", encode(&slug)),
            &vec![("legacy", String::new())],
        )?,
    };
    let mut out = view(client, &dashboard);
    if rows > 0
        && let Some(Value::Array(widgets)) = out.get_mut("widgets")
    {
        fill(client, &sorted(&dashboard), widgets, rows, wait)?;
    }
    Ok(out)
}

/// Runs the query of each of the `raw` widgets once (a cached result will
/// do, with its saved parameter values and the widget's fixed ones) and
/// puts its first `rows` rows, its error or its unfinished job on the same
/// widget of `widgets`.
fn fill<T: Transport>(
    client: &mut Client<'_, T>,
    raw: &[&Value],
    widgets: &mut [Value],
    rows: u64,
    wait: u64,
) -> Result<(), Failure> {
    let mut runs: Vec<(String, Result<Value, String>)> = Vec::new();
    let mut keys: Vec<Option<String>> = Vec::new();
    for widget in raw {
        let query = &widget["visualization"]["query"];
        if !query.is_object() {
            keys.push(None);
            continue;
        }
        let fixed = fixed_of(widget);
        let key = format!("{}:{}", query["id"], Value::Object(fixed.clone()));
        if !runs.iter().any(|(seen, _)| *seen == key) {
            let started = match values(query, Some(&fixed)) {
                Ok(values) => {
                    let body = json!({ "parameters": values, "max_age": -1 });
                    soft(client.post(&format!("queries/{}/results", query["id"]), &body))?
                }
                Err(error) => Err(error),
            };
            runs.push((key.clone(), started));
        }
        keys.push(Some(key));
    }
    let mut ends: Vec<(String, Map<String, Value>)> = Vec::new();
    for (key, started) in runs {
        let mut end = Map::new();
        match started.map(|started| soft(follow(client, &started, wait))) {
            Ok(Ok(Ok(Outcome::Rows(result, _)))) => {
                end.insert("result".into(), Value::Object(rows_of(&result, rows)));
            }
            Ok(Ok(Ok(Outcome::Pending(pending)))) => {
                end.insert("pending".into(), Value::Object(pending));
            }
            Ok(Ok(Ok(Outcome::Failed(error)))) => {
                end.insert("error".into(), json!(format!("the run failed: {error}")));
            }
            Ok(Ok(Err(error))) | Err(error) => {
                end.insert("error".into(), json!(error));
            }
            Ok(Err(failure)) => return Err(failure),
        }
        ends.push((key, end));
    }
    for (widget, key) in widgets.iter_mut().zip(keys) {
        if let Some((_, end)) = key.and_then(|key| ends.iter().find(|(seen, _)| *seen == key))
            && let Value::Object(fields) = widget
        {
            fields.extend(end.clone());
        }
    }
    Ok(())
}

/// The parameter values a widget fixes (its static-value mappings).
fn fixed_of(widget: &Value) -> Map<String, Value> {
    let mut fixed = Map::new();
    let mappings = widget["options"]["parameterMappings"].as_object();
    for (name, mapping) in mappings.into_iter().flatten() {
        if mapping["type"] == "static-value" && !mapping["value"].is_null() {
            fixed.insert(name.clone(), mapping["value"].clone());
        }
    }
    fixed
}

/// Creates a dashboard or changes one (name, tags, publish, widgets), or
/// archives it.
pub(crate) fn save_dashboard<T: Transport>(
    client: &mut Client<'_, T>,
    input: &SaveDashboard,
) -> Result<Map<String, Value>, Failure> {
    let mut changes = Map::new();
    if let Some(name) = &input.name {
        changes.insert("name".into(), json!(required("name", name)?));
    }
    if input.tags.is_some() {
        changes.insert("tags".into(), json!(tags(input.tags.as_ref())));
    }
    if let Some(publish) = input.publish {
        changes.insert("is_draft".into(), json!(!publish));
    }
    let added = planned(input.add_widgets.as_deref().unwrap_or_default())?;
    let removed = input
        .remove_widgets
        .iter()
        .flatten()
        .map(|id| id.number("removeWidgets[]"))
        .collect::<Result<Vec<_>, _>>()?;
    let id = match &input.dashboard {
        Some(given) => match board(given)? {
            Board::Id(id) => Some(id),
            Board::Slug(slug) => {
                return Err(invalid(format!(
                    "saveDashboard needs the dashboard's id (listDashboards gives it), not the \
                     slug {slug:?}"
                )));
            }
        },
        None => None,
    };
    let something = !changes.is_empty() || !added.is_empty() || !removed.is_empty();
    if input.archive == Some(true) {
        let Some(id) = id else {
            return Err(invalid("archive needs dashboard"));
        };
        if something {
            return Err(invalid(
                "archive goes alone with dashboard: archive a dashboard, or change it",
            ));
        }
        let archived = client.delete(&format!("dashboards/{id}"))?;
        return Ok(done("archived", client, &archived, &[], &[]));
    }
    let (id, action, existing) = match id {
        None => {
            let Some(name) = changes.remove("name") else {
                return Err(invalid("a new dashboard needs a name"));
            };
            if !removed.is_empty() {
                return Err(invalid("a new dashboard has no widgets to remove"));
            }
            let created = client.post("dashboards", &json!({ "name": name }))?;
            (
                created["id"].as_u64().unwrap_or_default(),
                "created",
                Vec::new(),
            )
        }
        Some(_) if !something => {
            return Err(invalid(
                "nothing to change: give name, tags, publish, addWidgets or removeWidgets (or \
                 archive: true)",
            ));
        }
        Some(id) if added.is_empty() && removed.is_empty() => (id, "updated", Vec::new()),
        Some(id) => {
            let current = client.get(&format!("dashboards/{id}"), &Query::new())?;
            (id, "updated", list(&current["widgets"]).to_vec())
        }
    };
    if !changes.is_empty() {
        client.post(&format!("dashboards/{id}"), &Value::Object(changes))?;
    }
    let mut kept = existing;
    for widget in &removed {
        let Some(at) = kept.iter().position(|seen| seen["id"] == *widget) else {
            let ids: Vec<String> = kept.iter().map(|seen| seen["id"].to_string()).collect();
            return Err(api_error(format!(
                "dashboard {id} has no widget {widget}: its widgets are {}",
                ids.join(", ")
            )));
        };
        client.delete(&format!("widgets/{widget}"))?;
        kept.remove(at);
    }
    let ids = add(client, id, &kept, &added)?;
    let dashboard = client.get(&format!("dashboards/{id}"), &Query::new())?;
    Ok(done(action, client, &dashboard, &ids, &removed))
}

/// Adds the `added` widgets to dashboard `id` below its `kept` ones, and
/// answers their ids.
///
/// # Errors
///
/// [`Failure`] when a query has no visualization or Redash refuses a widget.
fn add<T: Transport>(
    client: &mut Client<'_, T>,
    id: u64,
    kept: &[Value],
    added: &[Planned],
) -> Result<Vec<u64>, Failure> {
    let mut ids = Vec::new();
    for (widget, (col, row)) in added.iter().zip(place(kept, added)) {
        let (visualization, text) = match &widget.shows {
            Shows::Visualization(id) => (json!(id), Value::Null),
            Shows::QueryOf(query) => (first_visualization(client, *query)?, Value::Null),
            Shows::Text(text) => (Value::Null, json!(text)),
        };
        let body = json!({
            "dashboard_id": id,
            "visualization_id": visualization,
            "text": text,
            "width": 1,
            "options": { "position": {
                "col": col, "row": row, "sizeX": widget.width, "sizeY": widget.height
            } },
        });
        let made = client.post("widgets", &body)?;
        ids.push(made["id"].as_u64().unwrap_or_default());
    }
    Ok(ids)
}

/// The widgets to add, checked, with their sizes in grid cells.
///
/// # Errors
///
/// [`Failure::Connector`] for a widget that does not show exactly one
/// thing, or a height outside 2 to 40.
fn planned(widgets: &[NewWidget]) -> Result<Vec<Planned>, Failure> {
    widgets
        .iter()
        .map(|widget| {
            let text = optional(widget.text.as_ref());
            let shows = match (&widget.visualization_id, &widget.query_id, text) {
                (Some(id), None, None) => Shows::Visualization(id.number("visualizationId")?),
                (None, Some(id), None) => Shows::QueryOf(id.number("queryId")?),
                (None, None, Some(text)) => Shows::Text(text),
                _ => {
                    return Err(invalid(
                        "each of addWidgets shows one thing: give visualizationId, queryId (its \
                         first visualization) or text",
                    ));
                }
            };
            let tall = if matches!(shows, Shows::Text(_)) {
                3
            } else {
                8
            };
            let height = bounded("addWidgets[].height", widget.height, tall, 2, 40)?;
            let width = match widget.width.unwrap_or(Width::Half) {
                Width::Half => COLUMNS / 2,
                Width::Full => COLUMNS,
            };
            Ok(Planned {
                shows,
                width,
                height,
            })
        })
        .collect()
}

/// The first visualization of query `id` (every query has a table).
///
/// # Errors
///
/// [`Failure`] when the query cannot be read or has none.
fn first_visualization<T: Transport>(
    client: &mut Client<'_, T>,
    id: u64,
) -> Result<Value, Failure> {
    let query = client.get(&format!("queries/{id}"), &Query::new())?;
    match list(&query["visualizations"]).first() {
        Some(visualization) => Ok(visualization["id"].clone()),
        None => Err(api_error(format!(
            "query {id} has no visualization to show"
        ))),
    }
}

/// Where the `added` widgets go: in rows below the `existing` ones, left to
/// right.
fn place(existing: &[Value], added: &[Planned]) -> Vec<(u64, u64)> {
    let bottom = existing
        .iter()
        .map(|widget| {
            let position = &widget["options"]["position"];
            position["row"].as_u64().unwrap_or_default()
                + position["sizeY"].as_u64().unwrap_or_default()
        })
        .max()
        .unwrap_or_default();
    let (mut col, mut row, mut line_bottom) = (0, bottom, bottom);
    let mut out = Vec::new();
    for widget in added {
        if col + widget.width > COLUMNS {
            col = 0;
            row = line_bottom;
        }
        out.push((col, row));
        col += widget.width;
        line_bottom = line_bottom.max(row + widget.height);
    }
    out
}

/// What a save answers: what was done and the dashboard as it is now.
fn done<T: Transport>(
    action: &str,
    client: &Client<'_, T>,
    dashboard: &Value,
    added: &[u64],
    removed: &[u64],
) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("action".into(), json!(action));
    out.insert("dashboard".into(), Value::Object(view(client, dashboard)));
    out.insert("addedWidgets".into(), json!(added));
    out.insert("removedWidgets".into(), json!(removed));
    out
}

/// A dashboard as agents name it: `12`, `12-sales-overview`, a dashboard's
/// URL, or a slug.
///
/// # Errors
///
/// [`Failure::Connector`] when it is none of these.
fn board(given: &Id) -> Result<Board, Failure> {
    let text = match given {
        Id::Number(number) => number.to_string(),
        Id::Text(text) => text.trim().to_owned(),
    };
    let path = text.split(['?', '#']).next().unwrap_or_default();
    let last = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    let head = last.split('-').next().unwrap_or_default();
    if let Some(id) = number_of(head) {
        return Ok(Board::Id(id));
    }
    let slug = !last.is_empty()
        && last
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'));
    if slug {
        Ok(Board::Slug(last.to_owned()))
    } else {
        Err(invalid(format!(
            "dashboard {text:?} is not a dashboard: give its id (12), its slug (sales-overview) \
             or its address"
        )))
    }
}

/// A dashboard as a list shows it.
fn summary<T: Transport>(client: &Client<'_, T>, dashboard: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), dashboard["id"].clone());
    put(&mut out, "slug", &dashboard["slug"]);
    put(&mut out, "name", &dashboard["name"]);
    out.insert("tags".into(), json!(list(&dashboard["tags"])));
    out.insert("draft".into(), json!(flag(&dashboard["is_draft"])));
    out.insert("archived".into(), json!(flag(&dashboard["is_archived"])));
    put(&mut out, "author", &dashboard["user"]["name"]);
    put(&mut out, "updatedAt", &dashboard["updated_at"]);
    let slug = dashboard["slug"].as_str().unwrap_or_default();
    out.insert(
        "url".into(),
        json!(client.page(&format!("dashboards/{}-{slug}", dashboard["id"]))),
    );
    out
}

/// A dashboard with its widgets, top to bottom and left to right.
fn view<T: Transport>(client: &Client<'_, T>, dashboard: &Value) -> Map<String, Value> {
    let mut out = summary(client, dashboard);
    let widgets: Vec<Value> = sorted(dashboard).into_iter().map(widget_of).collect();
    out.insert("widgets".into(), Value::Array(widgets));
    out
}

/// A dashboard's widgets, top to bottom and left to right.
fn sorted(dashboard: &Value) -> Vec<&Value> {
    let mut widgets: Vec<&Value> = list(&dashboard["widgets"]).iter().collect();
    widgets.sort_by_key(|widget| {
        let position = &widget["options"]["position"];
        (
            position["row"].as_u64().unwrap_or_default(),
            position["col"].as_u64().unwrap_or_default(),
        )
    });
    widgets
}

/// A widget: what it shows and where.
fn widget_of(widget: &Value) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), widget["id"].clone());
    let visualization = &widget["visualization"];
    let kind = if visualization.is_object() {
        "visualization"
    } else if flag(&widget["restricted"]) {
        "restricted"
    } else {
        "text"
    };
    out.insert("type".into(), json!(kind));
    put(&mut out, "text", &widget["text"]);
    if visualization.is_object() {
        out.insert(
            "visualization".into(),
            json!({
                "id": visualization["id"],
                "type": visualization["type"],
                "name": visualization["name"],
            }),
        );
        let query = &visualization["query"];
        out.insert(
            "query".into(),
            json!({ "id": query["id"], "name": query["name"] }),
        );
    }
    let position = &widget["options"]["position"];
    out.insert(
        "position".into(),
        json!({
            "col": position["col"],
            "row": position["row"],
            "width": position["sizeX"],
            "height": position["sizeY"],
        }),
    );
    Value::Object(out)
}
