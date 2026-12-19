// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Saved queries: find, open, write (create, edit, publish, schedule) and
//! archive.

use super::{
    Client, Failure, Id, Map, Query, Transport, Value, bounded, flag, invalid, json, list,
    optional, paging, put, required, tags,
};
use serde::{Deserialize, Deserializer};

/// The most items a list page holds (Redash's own limit).
pub(crate) const MAX_PAGE_SIZE: u64 = 250;

/// The parameter types Redash knows.
const PARAMETER_TYPES: [&str; 10] = [
    "text",
    "number",
    "enum",
    "query",
    "date",
    "datetime-local",
    "datetime-with-seconds",
    "date-range",
    "datetime-range",
    "datetime-range-with-seconds",
];

/// The days a weekly schedule may name.
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// Seconds in a day and in a week.
const DAY: i64 = 86_400;
const WEEK: i64 = 7 * DAY;

/// What `listQueries` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListQueries {
    search: Option<String>,
    tags: Option<Vec<String>>,
    mine: Option<bool>,
    archived: Option<bool>,
    page: Option<u64>,
    page_size: Option<u64>,
}

/// What `getQuery` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetQuery {
    query_id: Id,
}

/// What `saveQuery` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveQuery {
    query_id: Option<Id>,
    name: Option<String>,
    sql: Option<String>,
    data_source_id: Option<Id>,
    description: Option<String>,
    tags: Option<Vec<String>>,
    parameters: Option<Vec<Parameter>>,
    #[serde(default, deserialize_with = "present")]
    #[expect(
        clippy::option_option,
        reason = "left out keeps the schedule, null stops it"
    )]
    schedule: Option<Option<Schedule>>,
    publish: Option<bool>,
    archive: Option<bool>,
}

/// A parameter of a saved query, as agents define it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Parameter {
    name: String,
    title: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    value: Option<Value>,
    options: Option<Vec<String>>,
    query_id: Option<Id>,
}

/// When Redash refreshes a query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Schedule {
    every: Every,
    at: Option<String>,
    weekday: Option<String>,
    until: Option<String>,
}

/// An interval: seconds, or a number and a unit (`30m`, `1h`, `1d`, `1w`).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Every {
    /// `3600`.
    Seconds(i64),
    /// `"1h"`.
    Text(String),
}

/// A field that is there, null included (left out stays `None`).
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// Lists queries: all those the key may see, your own, or the archived
/// ones, found by words and tags.
pub(crate) fn list_queries<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListQueries,
) -> Result<Map<String, Value>, Failure> {
    let page = bounded("page", input.page, 1, 1, 100_000)?;
    let size = bounded("pageSize", input.page_size, 25, 1, MAX_PAGE_SIZE)?;
    let path = match (input.mine == Some(true), input.archived == Some(true)) {
        (true, true) => {
            return Err(invalid(
                "mine and archived cannot go together: Redash lists your own queries or the \
                 archived ones",
            ));
        }
        (true, false) => "queries/my",
        (false, true) => "queries/archive",
        (false, false) => "queries",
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
    let queries: Vec<Value> = list(&answer["results"])
        .iter()
        .map(|item| Value::Object(brief(client, item)))
        .collect();
    out.insert("queries".into(), Value::Array(queries));
    Ok(out)
}

/// Opens one query: its SQL, parameters, schedule and visualizations.
pub(crate) fn get_query<T: Transport>(
    client: &mut Client<'_, T>,
    input: &GetQuery,
) -> Result<Map<String, Value>, Failure> {
    let id = input.query_id.number("queryId")?;
    let query = client.get(&format!("queries/{id}"), &Query::new())?;
    Ok(full(client, &query))
}

/// Creates a query (and publishes it), changes one, or archives one.
pub(crate) fn save_query<T: Transport>(
    client: &mut Client<'_, T>,
    input: &SaveQuery,
) -> Result<Map<String, Value>, Failure> {
    let mut body = fields(input)?;
    let parameters = input
        .parameters
        .as_ref()
        .map(|given| definitions(given))
        .transpose()?;
    if input.archive == Some(true) {
        let Some(id) = &input.query_id else {
            return Err(invalid("archive needs queryId"));
        };
        if !body.is_empty() || parameters.is_some() || input.publish.is_some() {
            return Err(invalid(
                "archive goes alone with queryId: archive a query, or change it",
            ));
        }
        let id = id.number("queryId")?;
        client.delete(&format!("queries/{id}"))?;
        let query = client.get(&format!("queries/{id}"), &Query::new())?;
        return Ok(saved("archived", client, &query));
    }
    let Some(id) = &input.query_id else {
        if !(body.contains_key("name")
            && body.contains_key("query")
            && body.contains_key("data_source_id"))
        {
            return Err(invalid(
                "a new query needs name, sql and dataSourceId (listDataSources gives the ids)",
            ));
        }
        if let Some(parameters) = parameters {
            body.insert("options".into(), json!({ "parameters": parameters }));
        }
        let created = client.post("queries", &Value::Object(body))?;
        if input.publish != Some(true) {
            return Ok(saved("created", client, &created));
        }
        let id = created["id"].as_u64().unwrap_or_default();
        let published = client.post(&format!("queries/{id}"), &json!({ "is_draft": false }))?;
        return Ok(saved("created", client, &published));
    };
    let id = id.number("queryId")?;
    if let Some(publish) = input.publish {
        body.insert("is_draft".into(), json!(!publish));
    }
    if let Some(parameters) = parameters {
        let current = client.get(&format!("queries/{id}"), &Query::new())?;
        let mut options = current["options"].as_object().cloned().unwrap_or_default();
        options.insert("parameters".into(), Value::Array(parameters));
        body.insert("options".into(), Value::Object(options));
    }
    if body.is_empty() {
        return Err(invalid(
            "nothing to change: give name, sql, dataSourceId, description, tags, parameters, \
             schedule or publish (or archive: true)",
        ));
    }
    let updated = client.post(&format!("queries/{id}"), &Value::Object(body))?;
    Ok(saved("updated", client, &updated))
}

/// The Redash fields `input` sets, checked.
fn fields(input: &SaveQuery) -> Result<Map<String, Value>, Failure> {
    let mut body = Map::new();
    if let Some(name) = &input.name {
        body.insert("name".into(), json!(required("name", name)?));
    }
    if let Some(sql) = &input.sql {
        body.insert("query".into(), json!(required("sql", sql)?));
    }
    if let Some(source) = &input.data_source_id {
        body.insert(
            "data_source_id".into(),
            json!(source.number("dataSourceId")?),
        );
    }
    if let Some(description) = &input.description {
        body.insert("description".into(), json!(description.trim()));
    }
    if input.tags.is_some() {
        body.insert("tags".into(), json!(tags(input.tags.as_ref())));
    }
    if let Some(schedule) = &input.schedule {
        let value = match schedule {
            Some(schedule) => schedule_body(schedule)?,
            None => Value::Null,
        };
        body.insert("schedule".into(), value);
    }
    Ok(body)
}

/// Redash's parameter definitions for `given`.
///
/// # Errors
///
/// [`Failure::Connector`] for a blank or repeated name, an unknown type, an
/// enum without options or a dropdown without its query.
fn definitions(given: &[Parameter]) -> Result<Vec<Value>, Failure> {
    let mut out: Vec<Value> = Vec::new();
    for parameter in given {
        let name = required("parameters[].name", &parameter.name)?;
        if out.iter().any(|seen| seen["name"] == name.as_str()) {
            return Err(invalid(format!("parameter {name} is given twice")));
        }
        let kind = optional(parameter.kind.as_ref()).unwrap_or_else(|| "text".to_owned());
        if !PARAMETER_TYPES.contains(&kind.as_str()) {
            return Err(invalid(format!(
                "parameter {name} has type {kind:?}: give one of {}",
                PARAMETER_TYPES.join(", ")
            )));
        }
        let title = optional(parameter.title.as_ref()).unwrap_or_else(|| name.clone());
        let mut definition = Map::new();
        definition.insert("name".into(), json!(name));
        definition.insert("title".into(), json!(title));
        definition.insert("type".into(), json!(kind));
        if let Some(value) = &parameter.value {
            definition.insert("value".into(), value.clone());
        }
        match (kind.as_str(), &parameter.options, &parameter.query_id) {
            ("enum", Some(options), None) if !options.is_empty() => {
                definition.insert("enumOptions".into(), json!(options.join("\n")));
            }
            ("query", None, Some(query)) => {
                definition.insert("queryId".into(), json!(query.number("queryId")?));
            }
            ("enum", ..) => {
                return Err(invalid(format!(
                    "parameter {name} is an enum: give its options (and no queryId)"
                )));
            }
            ("query", ..) => {
                return Err(invalid(format!(
                    "parameter {name} is a dropdown of a query's values: give its queryId (and \
                     no options)"
                )));
            }
            (_, None, None) => {}
            _ => {
                return Err(invalid(format!(
                    "parameter {name}: options go with type enum, queryId with type query"
                )));
            }
        }
        out.push(Value::Object(definition));
    }
    Ok(out)
}

/// Redash's schedule for `schedule`.
///
/// # Errors
///
/// [`Failure::Connector`] for an interval under a minute, a time on one
/// that is not whole days, a weekday on one that is not whole weeks, or a
/// bad time, day or date.
fn schedule_body(schedule: &Schedule) -> Result<Value, Failure> {
    let every = seconds(&schedule.every)?;
    let at = match optional(schedule.at.as_ref()) {
        Some(_) if every % DAY != 0 => {
            return Err(invalid(
                "schedule.at goes with an interval of whole days (1d, 1w)",
            ));
        }
        Some(at) if is_clock(&at) => Some(at),
        Some(at) => {
            return Err(invalid(format!(
                "schedule.at {at:?} is not a time: give HH:MM in UTC, such as 07:30"
            )));
        }
        None => None,
    };
    let weekday = match optional(schedule.weekday.as_ref()) {
        Some(_) if every % WEEK != 0 => {
            return Err(invalid(
                "schedule.weekday goes with an interval of whole weeks (1w)",
            ));
        }
        Some(day) => Some(weekday(&day)?),
        None => None,
    };
    let until = match optional(schedule.until.as_ref()) {
        Some(until) if is_date(&until) => Some(until),
        Some(until) => {
            return Err(invalid(format!(
                "schedule.until {until:?} is not a date: give YYYY-MM-DD"
            )));
        }
        None => None,
    };
    Ok(json!({ "interval": every, "time": at, "day_of_week": weekday, "until": until }))
}

/// The seconds an interval stands for.
///
/// # Errors
///
/// [`Failure::Connector`] when it is not a number with a unit (s, m, h, d,
/// w) or is under a minute.
fn seconds(every: &Every) -> Result<i64, Failure> {
    let seconds = match every {
        Every::Seconds(seconds) => Some(*seconds),
        Every::Text(text) => {
            let text = text.trim();
            let split = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            let (number, unit) = text.split_at(split);
            let unit = match unit.trim() {
                "" | "s" => Some(1),
                "m" => Some(60),
                "h" => Some(3600),
                "d" => Some(DAY),
                "w" => Some(WEEK),
                _ => None,
            };
            number
                .parse::<i64>()
                .ok()
                .zip(unit)
                .and_then(|(number, unit)| number.checked_mul(unit))
        }
    };
    match seconds {
        Some(seconds) if seconds >= 60 => Ok(seconds),
        _ => Err(invalid(format!(
            "schedule.every {every:?} is not an interval of a minute or more: give seconds or a \
             number with a unit, such as 30m, 1h, 1d or 1w"
        ))),
    }
}

/// Whether `text` is a time of day, `HH:MM`.
fn is_clock(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 5
        && bytes[2] == b':'
        && text[..2].parse::<u8>().is_ok_and(|hour| hour < 24)
        && text[3..].parse::<u8>().is_ok_and(|minute| minute < 60)
}

/// Whether `text` is a date, `YYYY-MM-DD`.
fn is_date(text: &str) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    parts.len() == 3
        && [4, 2, 2]
            .iter()
            .zip(&parts)
            .all(|(len, part)| part.len() == *len && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The weekday `given` names, as Redash writes it (`Monday`).
///
/// # Errors
///
/// [`Failure::Connector`] when it names none.
fn weekday(given: &str) -> Result<String, Failure> {
    WEEKDAYS
        .iter()
        .find(|day| day.eq_ignore_ascii_case(given))
        .map(|day| (*day).to_owned())
        .ok_or_else(|| {
            invalid(format!(
                "schedule.weekday {given:?} is not a day: give one of {}",
                WEEKDAYS.join(", ")
            ))
        })
}

/// What a save answers: what was done and the query as it is now.
fn saved<T: Transport>(action: &str, client: &Client<'_, T>, query: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("action".into(), json!(action));
    out.insert("query".into(), Value::Object(full(client, query)));
    out
}

/// A query as a list shows it.
pub(crate) fn brief<T: Transport>(client: &Client<'_, T>, query: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), query["id"].clone());
    put(&mut out, "name", &query["name"]);
    put(&mut out, "description", &query["description"]);
    put(&mut out, "dataSourceId", &query["data_source_id"]);
    out.insert("tags".into(), json!(list(&query["tags"])));
    out.insert("draft".into(), json!(flag(&query["is_draft"])));
    out.insert("archived".into(), json!(flag(&query["is_archived"])));
    put(&mut out, "schedule", &schedule_of(&query["schedule"]));
    let names: Vec<&Value> = list(&query["options"]["parameters"])
        .iter()
        .map(|parameter| &parameter["name"])
        .collect();
    if !names.is_empty() {
        out.insert("parameters".into(), json!(names));
    }
    put(&mut out, "author", &query["user"]["name"]);
    put(&mut out, "lastRunAt", &query["retrieved_at"]);
    put(&mut out, "runtime", &query["runtime"]);
    put(&mut out, "updatedAt", &query["updated_at"]);
    out.insert(
        "url".into(),
        json!(client.page(&format!("queries/{}", query["id"]))),
    );
    out
}

/// A query with its SQL, parameters and visualizations.
fn full<T: Transport>(client: &Client<'_, T>, query: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("id".into(), query["id"].clone());
    put(&mut out, "name", &query["name"]);
    put(&mut out, "description", &query["description"]);
    put(&mut out, "dataSourceId", &query["data_source_id"]);
    put(&mut out, "sql", &query["query"]);
    out.insert("tags".into(), json!(list(&query["tags"])));
    out.insert("draft".into(), json!(flag(&query["is_draft"])));
    out.insert("archived".into(), json!(flag(&query["is_archived"])));
    put(&mut out, "schedule", &schedule_of(&query["schedule"]));
    let parameters: Vec<Value> = list(&query["options"]["parameters"])
        .iter()
        .map(parameter_of)
        .collect();
    out.insert("parameters".into(), Value::Array(parameters));
    let visualizations: Vec<Value> = list(&query["visualizations"])
        .iter()
        .map(|visualization| {
            json!({
                "id": visualization["id"],
                "type": visualization["type"],
                "name": visualization["name"],
            })
        })
        .collect();
    out.insert("visualizations".into(), Value::Array(visualizations));
    put(&mut out, "version", &query["version"]);
    put(&mut out, "canEdit", &query["can_edit"]);
    put(&mut out, "author", &query["user"]["name"]);
    put(
        &mut out,
        "lastModifiedBy",
        &query["last_modified_by"]["name"],
    );
    put(&mut out, "latestResultId", &query["latest_query_data_id"]);
    put(&mut out, "createdAt", &query["created_at"]);
    put(&mut out, "updatedAt", &query["updated_at"]);
    out.insert(
        "url".into(),
        json!(client.page(&format!("queries/{}", query["id"]))),
    );
    out
}

/// A parameter definition as agents read it: its options as a list.
fn parameter_of(parameter: &Value) -> Value {
    let mut out = Map::new();
    put(&mut out, "name", &parameter["name"]);
    put(&mut out, "title", &parameter["title"]);
    put(&mut out, "type", &parameter["type"]);
    put(&mut out, "value", &parameter["value"]);
    let options: Vec<&str> = match &parameter["enumOptions"] {
        Value::String(text) => text.lines().filter(|line| !line.is_empty()).collect(),
        other => list(other).iter().filter_map(Value::as_str).collect(),
    };
    if !options.is_empty() {
        out.insert("options".into(), json!(options));
    }
    put(&mut out, "queryId", &parameter["queryId"]);
    Value::Object(out)
}

/// A schedule as agents read it, or null when there is none.
fn schedule_of(schedule: &Value) -> Value {
    if schedule["interval"].is_null() {
        return Value::Null;
    }
    let mut out = Map::new();
    put(&mut out, "everySeconds", &schedule["interval"]);
    put(&mut out, "at", &schedule["time"]);
    put(&mut out, "weekday", &schedule["day_of_week"]);
    put(&mut out, "until", &schedule["until"]);
    Value::Object(out)
}
