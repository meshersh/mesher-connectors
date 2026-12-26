// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Groups: found by name and type, read with their members, apps and the
//! rules that fill them, created, renamed, and their members changed.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, Failure, Query, all_of, apps, batch, check_batch, choose, filled, invalid, is_id, limit,
    list, outcome, pick, quoted, text, tool_error, users,
};

/// Where a group comes from.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    OktaGroup,
    AppGroup,
    BuiltIn,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::OktaGroup => "OKTA_GROUP",
            Self::AppGroup => "APP_GROUP",
            Self::BuiltIn => "BUILT_IN",
        }
    }
}

/// findGroups' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Find {
    query: Option<String>,
    #[serde(rename = "type")]
    kind: Option<Kind>,
    search: Option<String>,
    limit: Option<u64>,
    cursor: Option<String>,
}

/// Finds groups, with how many users and apps each has.
///
/// # Errors
///
/// [`Failure`] when a filter is blank or Okta refuses.
pub(crate) fn find(api: &mut Api<'_>, input: &Find) -> Result<ToolResponse, Failure> {
    let size = limit(input.limit, 25, 200)?;
    let mut terms = Vec::new();
    if let Some(query) = &input.query {
        terms.push(format!(
            "profile.name co {}",
            quoted(filled("query", query)?)
        ));
    }
    if let Some(kind) = input.kind {
        terms.push(format!("type eq {}", quoted(kind.as_str())));
    }
    if let Some(search) = &input.search {
        terms.push(format!("({})", filled("search", search)?));
    }
    let path = Query::default()
        .text("search", all_of(&terms).as_deref())
        .text("expand", Some("stats"))
        .page(size, input.cursor.as_deref())
        .on("/groups");
    let page = api.get(&path)?;
    let groups: Vec<Value> = list(&page.value)
        .iter()
        .map(|group| {
            let mut out = detail(group);
            let stats = &group["_embedded"]["stats"];
            out.extend(pick(stats, &["usersCount", "appsCount"]));
            Value::Object(out)
        })
        .collect();
    structured(&json!({ "groups": groups, "nextCursor": page.next }))
}

/// A group's id, name and type, as a user's or an app's answer lists it.
pub(crate) fn brief(group: &Value) -> Value {
    json!({ "id": group["id"], "name": group["profile"]["name"], "type": group["type"] })
}

/// A group with its description and dates.
fn detail(group: &Value) -> Map<String, Value> {
    let mut out = pick(group, &["id"]);
    out.extend(pick(&group["profile"], &["name", "description"]));
    out.extend(pick(
        group,
        &["type", "created", "lastUpdated", "lastMembershipUpdated"],
    ));
    out
}

/// The id of the group `name` names: an id as it is, a name looked up;
/// else the text saying why not.
///
/// # Errors
///
/// [`Failure::Connector`] when the request fails.
pub(crate) fn resolve(api: &mut Api<'_>, name: &str) -> Result<Result<String, String>, Failure> {
    if is_id(name, "00g") {
        return Ok(Ok(name.to_owned()));
    }
    let path = Query::default().text("q", Some(name)).page(200, None);
    let found = api.try_get(&path.on("/groups"))?;
    Ok(found.and_then(|page| {
        let group = choose("group", name, list(&page.value), |group| {
            &group["profile"]["name"]
        })?;
        Ok(text(&group["id"]).to_owned())
    }))
}

/// getGroup's input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Get {
    group: String,
    limit: Option<u64>,
    cursor: Option<String>,
}

/// Reads a group with a page of its members, its apps and the active or
/// inactive rules that add members to it; a section Okta refuses is
/// answered under `errors`.
///
/// # Errors
///
/// [`Failure`] when the group is not found or a request fails.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let size = limit(input.limit, 50, 200)?;
    let id = resolve(api, filled("group", &input.group)?)?.map_err(tool_error)?;
    let mut out = detail(&api.get(&format!("/groups/{id}"))?.value);
    let mut errors = Map::new();
    let members = Query::default().page(size, input.cursor.as_deref());
    match api.try_get(&members.on(&format!("/groups/{id}/users")))? {
        Ok(page) => {
            let members = list(&page.value).iter().map(users::row).collect();
            out.insert("members".into(), members);
            out.insert("nextCursor".into(), page.next.into());
        }
        Err(error) => {
            errors.insert("members".into(), error.into());
        }
    }
    match api.try_get(&format!("/groups/{id}/apps?limit=200"))? {
        Ok(page) => {
            let apps = list(&page.value).iter().map(apps::brief).collect();
            out.insert("apps".into(), apps);
        }
        Err(error) => {
            errors.insert("apps".into(), error.into());
        }
    }
    match api.try_get("/groups/rules?limit=200")? {
        Ok(page) => {
            out.insert("rules".into(), rules(&page.value, &id));
        }
        Err(error) => {
            errors.insert("rules".into(), error.into());
        }
    }
    out.insert("errors".into(), errors.into());
    structured(&out)
}

/// The group rules that add members to the group `id`.
fn rules(all: &Value, id: &str) -> Value {
    list(all)
        .iter()
        .filter(|rule| {
            list(&rule["actions"]["assignUserToGroups"]["groupIds"])
                .iter()
                .any(|group| group == id)
        })
        .map(|rule| {
            let mut out = pick(rule, &["id", "name", "status"]);
            let expression = &rule["conditions"]["expression"]["value"];
            out.insert("expression".into(), expression.clone());
            Value::Object(out)
        })
        .collect()
}

/// saveGroup's input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Save {
    group: Option<String>,
    name: Option<String>,
    description: Option<String>,
}

/// Creates a group, or changes the name or description of one.
///
/// # Errors
///
/// [`Failure`] when nothing is given, the group is not found or Okta
/// refuses.
pub(crate) fn save(api: &mut Api<'_>, input: &Save) -> Result<ToolResponse, Failure> {
    let mut changes = Map::new();
    if let Some(name) = &input.name {
        changes.insert("name".into(), filled("name", name)?.into());
    }
    if let Some(description) = &input.description {
        changes.insert("description".into(), description.trim().into());
    }
    let Some(group) = &input.group else {
        if input.name.is_none() {
            return Err(invalid(
                "give name to create a group, or group to change one",
            ));
        }
        let made = api.write(Method::Post, "/groups", &json!({ "profile": changes }))?;
        return saved(&made, true);
    };
    if changes.is_empty() {
        return Err(invalid("nothing to change: give name or description"));
    }
    let id = resolve(api, filled("group", group)?)?.map_err(tool_error)?;
    let path = format!("/groups/{id}");
    // A PUT replaces the profile: keep the attributes that do not change.
    let mut profile = api.get(&path)?.value["profile"].take();
    for (key, value) in changes {
        profile[key] = value;
    }
    let body = json!({ "profile": profile });
    saved(&api.write(Method::Put, &path, &body)?, false)
}

/// saveGroup's answer.
fn saved(group: &Value, created: bool) -> Result<ToolResponse, Failure> {
    let mut out = detail(group);
    out.insert("createdNow".into(), created.into());
    structured(&out)
}

/// changeGroupMembers' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ChangeMembers {
    group: String,
    #[serde(default)]
    add: Vec<String>,
    #[serde(default)]
    remove: Vec<String>,
}

/// Adds users to a group and removes others, with a result for each.
///
/// # Errors
///
/// [`Failure`] when there is nothing or too much to change, the group is
/// not found or a request fails; a refused change is in its result.
pub(crate) fn change_members(
    api: &mut Api<'_>,
    input: &ChangeMembers,
) -> Result<ToolResponse, Failure> {
    check_batch(input.add.len() + input.remove.len(), "add or remove")?;
    let id = resolve(api, filled("group", &input.group)?)?.map_err(tool_error)?;
    let mut results = Vec::new();
    for (action, method, users) in [
        ("add", Method::Put, &input.add),
        ("remove", Method::Delete, &input.remove),
    ] {
        for user in users {
            let done = match users::resolve(api, filled(action, user)?)? {
                Ok(user) => {
                    let path = format!("/groups/{id}/users/{user}");
                    api.exchange(method, &path, None)?.map(|_| ())
                }
                Err(error) => Err(error),
            };
            results.push(outcome(action, "user", user, done));
        }
    }
    let mut head = Map::new();
    head.insert("groupId".into(), id.into());
    batch(head, results)
}
