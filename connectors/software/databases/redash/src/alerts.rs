// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Alerts: list them with their state, and create, change, mute or delete
//! one.

use super::{
    Client, Failure, Id, Map, Query, Transport, Value, flag, invalid, json, list, optional, put,
    required,
};
use serde::Deserialize;

/// What `listAlerts` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListAlerts {
    state: Option<State>,
    query_id: Option<Id>,
    search: Option<String>,
}

/// An alert's state.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum State {
    /// Its condition holds.
    Triggered,
    /// It does not.
    Ok,
    /// Not checked yet, or the column is missing.
    Unknown,
}

impl State {
    /// The state as Redash writes it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Triggered => "triggered",
            Self::Ok => "ok",
            Self::Unknown => "unknown",
        }
    }
}

/// What `saveAlert` takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveAlert {
    alert_id: Option<Id>,
    name: Option<String>,
    query_id: Option<Id>,
    column: Option<String>,
    op: Option<Op>,
    value: Option<Value>,
    selector: Option<Selector>,
    rearm: Option<u64>,
    muted: Option<bool>,
    custom_subject: Option<String>,
    custom_body: Option<String>,
    delete: Option<bool>,
}

/// How a value compares with the threshold.
#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) enum Op {
    /// Greater than.
    #[serde(rename = ">")]
    Greater,
    /// Greater than or equal to.
    #[serde(rename = ">=")]
    AtLeast,
    /// Less than.
    #[serde(rename = "<")]
    Less,
    /// Less than or equal to.
    #[serde(rename = "<=")]
    AtMost,
    /// Equal to.
    #[serde(rename = "==")]
    Equal,
    /// Not equal to.
    #[serde(rename = "!=")]
    NotEqual,
}

impl Op {
    /// The operator as Redash writes it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Greater => ">",
            Self::AtLeast => ">=",
            Self::Less => "<",
            Self::AtMost => "<=",
            Self::Equal => "==",
            Self::NotEqual => "!=",
        }
    }
}

/// Which row's value an alert checks.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Selector {
    /// The first row's.
    First,
    /// The smallest.
    Min,
    /// The largest.
    Max,
}

impl Selector {
    /// The selector as Redash writes it.
    fn as_str(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Min => "min",
            Self::Max => "max",
        }
    }
}

/// Lists alerts with their state and condition, by state, query or name.
pub(crate) fn list_alerts<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListAlerts,
) -> Result<Map<String, Value>, Failure> {
    let query = input
        .query_id
        .as_ref()
        .map(|id| id.number("queryId"))
        .transpose()?;
    let search = optional(input.search.as_ref()).map(|text| text.to_lowercase());
    let answer = client.get("alerts", &Query::new())?;
    let alerts: Vec<Value> = list(&answer)
        .iter()
        .filter(|alert| {
            input
                .state
                .is_none_or(|state| alert["state"] == state.as_str())
        })
        .filter(|alert| query.is_none_or(|id| alert["query"]["id"] == id))
        .filter(|alert| {
            search.as_ref().is_none_or(|search| {
                alert["name"]
                    .as_str()
                    .is_some_and(|name| name.to_lowercase().contains(search.as_str()))
            })
        })
        .map(|alert| Value::Object(view(client, alert)))
        .collect();
    let triggered = alerts
        .iter()
        .filter(|alert| alert["state"] == "triggered")
        .count();
    let mut out = Map::new();
    out.insert("count".into(), json!(alerts.len()));
    out.insert("triggered".into(), json!(triggered));
    out.insert("alerts".into(), Value::Array(alerts));
    Ok(out)
}

/// Creates an alert, changes one (mute and unmute included), or deletes
/// one.
pub(crate) fn save_alert<T: Transport>(
    client: &mut Client<'_, T>,
    input: &SaveAlert,
) -> Result<Map<String, Value>, Failure> {
    let Alteration { top, options } = changes(input)?;
    let id = input
        .alert_id
        .as_ref()
        .map(|id| id.number("alertId"))
        .transpose()?;
    if input.delete == Some(true) {
        let Some(id) = id else {
            return Err(invalid("delete needs alertId"));
        };
        if !top.is_empty() || !options.is_empty() {
            return Err(invalid(
                "delete goes alone with alertId: delete an alert, or change it",
            ));
        }
        let alert = client.get(&format!("alerts/{id}"), &Query::new())?;
        client.delete(&format!("alerts/{id}"))?;
        return Ok(saved("deleted", client, &alert));
    }
    let Some(id) = id else {
        let complete = ["name", "query_id"]
            .iter()
            .all(|key| top.contains_key(*key))
            && ["column", "op", "value"]
                .iter()
                .all(|key| options.contains_key(*key));
        if !complete {
            return Err(invalid(
                "a new alert needs name, queryId, column, op and value",
            ));
        }
        let mut body = top;
        let mut settings = Map::new();
        settings.insert("selector".into(), json!("first"));
        settings.insert("muted".into(), json!(false));
        settings.extend(options);
        body.insert("options".into(), Value::Object(settings));
        body.entry("rearm").or_insert(Value::Null);
        let created = client.post("alerts", &Value::Object(body))?;
        return Ok(saved("created", client, &created));
    };
    if top.is_empty() && options.is_empty() {
        return Err(invalid(
            "nothing to change: give name, queryId, column, op, value, selector, rearm, muted, \
             customSubject or customBody (or delete: true)",
        ));
    }
    let current = client.get(&format!("alerts/{id}"), &Query::new())?;
    let mut settings = current["options"].as_object().cloned().unwrap_or_default();
    settings.extend(options);
    let mut body = top;
    body.insert("options".into(), Value::Object(settings));
    let updated = client.post(&format!("alerts/{id}"), &Value::Object(body))?;
    Ok(saved("updated", client, &updated))
}

/// The alert's own fields and its options a save sets.
struct Alteration {
    top: Map<String, Value>,
    options: Map<String, Value>,
}

/// The alert's own fields and its options that `input` sets, checked.
///
/// # Errors
///
/// [`Failure::Connector`] for a blank name or column, a bad query id, or a
/// threshold that is not a number, text or boolean.
fn changes(input: &SaveAlert) -> Result<Alteration, Failure> {
    let mut top = Map::new();
    if let Some(name) = &input.name {
        top.insert("name".into(), json!(required("name", name)?));
    }
    if let Some(query) = &input.query_id {
        top.insert("query_id".into(), json!(query.number("queryId")?));
    }
    if let Some(rearm) = input.rearm {
        let rearm = if rearm == 0 {
            Value::Null
        } else {
            json!(rearm)
        };
        top.insert("rearm".into(), rearm);
    }
    let mut options = Map::new();
    if let Some(column) = &input.column {
        options.insert("column".into(), json!(required("column", column)?));
    }
    if let Some(op) = input.op {
        options.insert("op".into(), json!(op.as_str()));
    }
    if let Some(value) = &input.value {
        if !(value.is_number() || value.is_string() || value.is_boolean()) {
            return Err(invalid(format!(
                "value must be a number, text or true/false, not {value}"
            )));
        }
        options.insert("value".into(), value.clone());
    }
    if let Some(selector) = input.selector {
        options.insert("selector".into(), json!(selector.as_str()));
    }
    if let Some(muted) = input.muted {
        options.insert("muted".into(), json!(muted));
    }
    if let Some(subject) = &input.custom_subject {
        options.insert("custom_subject".into(), json!(subject));
    }
    if let Some(body) = &input.custom_body {
        options.insert("custom_body".into(), json!(body));
    }
    Ok(Alteration { top, options })
}

/// What a save answers: what was done and the alert.
fn saved<T: Transport>(action: &str, client: &Client<'_, T>, alert: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("action".into(), json!(action));
    out.insert("alert".into(), Value::Object(view(client, alert)));
    out
}

/// An alert: its state, condition, query and notifications.
fn view<T: Transport>(client: &Client<'_, T>, alert: &Value) -> Map<String, Value> {
    let options = &alert["options"];
    let selector = options["selector"].as_str().unwrap_or("first");
    let value = match &options["value"] {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    let mut out = Map::new();
    out.insert("id".into(), alert["id"].clone());
    put(&mut out, "name", &alert["name"]);
    put(&mut out, "state", &alert["state"]);
    let column = options["column"].as_str().unwrap_or_default();
    let op = options["op"].as_str().unwrap_or_default();
    let condition = if selector == "first" {
        format!("{column} {op} {value} in the first row")
    } else {
        format!("{selector}({column}) {op} {value}")
    };
    out.insert("condition".into(), json!(condition));
    put(&mut out, "column", &options["column"]);
    put(&mut out, "op", &options["op"]);
    put(&mut out, "value", &options["value"]);
    out.insert("selector".into(), json!(selector));
    out.insert("muted".into(), json!(flag(&options["muted"])));
    put(&mut out, "rearm", &alert["rearm"]);
    put(&mut out, "customSubject", &options["custom_subject"]);
    put(&mut out, "customBody", &options["custom_body"]);
    put(&mut out, "lastTriggeredAt", &alert["last_triggered_at"]);
    let query = &alert["query"];
    if query.is_object() {
        out.insert(
            "query".into(),
            json!({ "id": query["id"], "name": query["name"] }),
        );
    }
    put(&mut out, "author", &alert["user"]["name"]);
    put(&mut out, "updatedAt", &alert["updated_at"]);
    out.insert(
        "url".into(),
        json!(client.page(&format!("alerts/{}", alert["id"]))),
    );
    out
}
