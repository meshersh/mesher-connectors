// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Apps: found by label and status, read with who has them, and assigned
//! to or taken from users and groups.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, Failure, Query, batch, check_batch, choose, filled, groups, is_id, limit, list, outcome,
    pick, text, tool_error, users,
};

/// Whether an app is in use.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Active,
    Inactive,
}

/// findApps' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Find {
    query: Option<String>,
    status: Option<Status>,
    limit: Option<u64>,
    cursor: Option<String>,
}

/// Finds apps by the start of their label or name, and status.
///
/// # Errors
///
/// [`Failure`] when a filter is blank or Okta refuses.
pub(crate) fn find(api: &mut Api<'_>, input: &Find) -> Result<ToolResponse, Failure> {
    let size = limit(input.limit, 25, 200)?;
    let query = match &input.query {
        Some(query) => Some(filled("query", query)?),
        None => None,
    };
    let filter = input.status.map(|status| match status {
        Status::Active => "status eq \"ACTIVE\"",
        Status::Inactive => "status eq \"INACTIVE\"",
    });
    let path = Query::default()
        .text("q", query)
        .text("filter", filter)
        .text("includeNonDeleted", Some("true"))
        .page(size, input.cursor.as_deref())
        .on("/apps");
    let page = api.get(&path)?;
    let apps: Vec<Value> = list(&page.value).iter().map(detail).collect();
    structured(&json!({ "apps": apps, "nextCursor": page.next }))
}

/// An app's id, label, name and status, as a group's answer lists it.
pub(crate) fn brief(app: &Value) -> Value {
    Value::Object(pick(app, &["id", "label", "name", "status"]))
}

/// An app with how it signs in, what it provisions and its dates.
fn detail(app: &Value) -> Value {
    Value::Object(pick(
        app,
        &[
            "id",
            "label",
            "name",
            "status",
            "signOnMode",
            "features",
            "created",
            "lastUpdated",
        ],
    ))
}

/// The id of the app `name` names: an id as it is, a label looked up.
///
/// # Errors
///
/// [`Failure`] when no app or several have the label or Okta refuses.
fn resolve(api: &mut Api<'_>, name: &str) -> Result<String, Failure> {
    let name = filled("app", name)?;
    if is_id(name, "0oa") {
        return Ok(name.to_owned());
    }
    let path = Query::default()
        .text("q", Some(name))
        .text("includeNonDeleted", Some("true"))
        .page(200, None)
        .on("/apps");
    let found = api.get(&path)?.value;
    let app = choose("app", name, list(&found), |app| &app["label"]).map_err(tool_error)?;
    Ok(text(&app["id"]).to_owned())
}

/// getApp's input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Get {
    app: String,
    user_query: Option<String>,
    limit: Option<u64>,
    cursor: Option<String>,
}

/// Reads an app with the groups assigned to it and a page of its users.
///
/// # Errors
///
/// [`Failure`] when the app is not found or Okta refuses.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let size = limit(input.limit, 50, 200)?;
    let query = match &input.user_query {
        Some(query) => Some(filled("userQuery", query)?),
        None => None,
    };
    let id = resolve(api, &input.app)?;
    let mut out = detail(&api.get(&format!("/apps/{id}"))?.value);
    let assigned = api
        .get(&format!("/apps/{id}/groups?expand=group&limit=200"))?
        .value;
    out["groups"] = list(&assigned)
        .iter()
        .map(|entry| {
            let name = &entry["_embedded"]["group"]["profile"]["name"];
            json!({ "id": entry["id"], "name": name, "priority": entry["priority"] })
        })
        .collect();
    let path = Query::default()
        .text("q", query)
        .page(size, input.cursor.as_deref())
        .on(&format!("/apps/{id}/users"));
    let page = api.get(&path)?;
    out["users"] = list(&page.value)
        .iter()
        .map(|user| {
            let mut row = pick(user, &["id"]);
            row.insert("userName".into(), user["credentials"]["userName"].clone());
            row.insert("name".into(), users::name(&user["profile"]));
            row.insert(
                "assignedBy".into(),
                match text(&user["scope"]) {
                    "GROUP" => "group".into(),
                    "USER" => "user".into(),
                    _ => Value::Null,
                },
            );
            row.extend(pick(user, &["status", "created", "lastSync"]));
            Value::Object(row)
        })
        .collect();
    out["nextCursor"] = page.next.into();
    structured(&out)
}

/// changeAppAssignments' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ChangeAssignments {
    app: String,
    #[serde(default)]
    assign_users: Vec<String>,
    #[serde(default)]
    unassign_users: Vec<String>,
    #[serde(default)]
    assign_groups: Vec<String>,
    #[serde(default)]
    unassign_groups: Vec<String>,
}

/// Assigns an app to users and groups and takes it from others, with a
/// result for each.
///
/// # Errors
///
/// [`Failure`] when there is nothing or too much to change, the app is not
/// found or a request fails; a refused change is in its result.
pub(crate) fn change_assignments(
    api: &mut Api<'_>,
    input: &ChangeAssignments,
) -> Result<ToolResponse, Failure> {
    let count = input.assign_users.len()
        + input.unassign_users.len()
        + input.assign_groups.len()
        + input.unassign_groups.len();
    check_batch(
        count,
        "assignUsers, unassignUsers, assignGroups or unassignGroups",
    )?;
    let app = resolve(api, &input.app)?;
    let mut results = Vec::new();
    for user in &input.assign_users {
        let done = match users::resolve(api, filled("assignUsers", user)?)? {
            Ok(id) => {
                let body = json!({ "id": id, "scope": "USER" });
                let path = format!("/apps/{app}/users");
                api.exchange(Method::Post, &path, Some(&body))?.map(|_| ())
            }
            Err(error) => Err(error),
        };
        results.push(outcome("assign", "user", user, done));
    }
    for user in &input.unassign_users {
        let done = match users::resolve(api, filled("unassignUsers", user)?)? {
            Ok(id) => {
                let path = format!("/apps/{app}/users/{id}");
                api.exchange(Method::Delete, &path, None)?.map(|_| ())
            }
            Err(error) => Err(error),
        };
        results.push(outcome("unassign", "user", user, done));
    }
    let empty = json!({});
    for (action, method, body, field, names) in [
        (
            "assign",
            Method::Put,
            Some(&empty),
            "assignGroups",
            &input.assign_groups,
        ),
        (
            "unassign",
            Method::Delete,
            None,
            "unassignGroups",
            &input.unassign_groups,
        ),
    ] {
        for group in names {
            let done = match groups::resolve(api, filled(field, group)?)? {
                Ok(id) => {
                    let path = format!("/apps/{app}/groups/{id}");
                    api.exchange(method, &path, body)?.map(|_| ())
                }
                Err(error) => Err(error),
            };
            results.push(outcome(action, "group", group, done));
        }
    }
    let mut head = Map::new();
    head.insert("appId".into(), app.into());
    batch(head, results)
}
