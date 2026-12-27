// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Users: found by name, status, attribute or group, read with their
//! groups, apps, factors and admin roles, created and updated.

use mesher_connectors_kit::{encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Api, Failure, Query, all_of, any_of, filled, groups, invalid, is_id, limit, list, pick, quoted,
    text, tool_error,
};

/// A user's status, as Okta names it.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Status {
    Staged,
    Provisioned,
    Active,
    Recovery,
    PasswordExpired,
    LockedOut,
    Suspended,
    Deprovisioned,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Self::Staged => "STAGED",
            Self::Provisioned => "PROVISIONED",
            Self::Active => "ACTIVE",
            Self::Recovery => "RECOVERY",
            Self::PasswordExpired => "PASSWORD_EXPIRED",
            Self::LockedOut => "LOCKED_OUT",
            Self::Suspended => "SUSPENDED",
            Self::Deprovisioned => "DEPROVISIONED",
        }
    }
}

/// findUsers' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Find {
    query: Option<String>,
    #[serde(default)]
    status: Vec<Status>,
    #[serde(default)]
    attributes: Map<String, Value>,
    group: Option<String>,
    search: Option<String>,
    limit: Option<u64>,
    cursor: Option<String>,
}

/// Finds users: by a search expression built from the filters, or the
/// members of a group.
///
/// # Errors
///
/// [`Failure`] when a filter cannot be used or Okta refuses.
pub(crate) fn find(api: &mut Api<'_>, input: &Find) -> Result<ToolResponse, Failure> {
    let size = limit(input.limit, 25, 200)?;
    let search = search(input)?;
    let query = Query::default();
    let cursor = input.cursor.as_deref();
    let path = match &input.group {
        Some(_) if search.is_some() => {
            return Err(invalid(
                "group lists that group's members and takes no other filter: leave out query, \
                 status, attributes and search",
            ));
        }
        Some(group) => {
            let id = groups::resolve(api, filled("group", group)?)?.map_err(tool_error)?;
            query.page(size, cursor).on(&format!("/groups/{id}/users"))
        }
        None => query
            .text("search", search.as_deref())
            .page(size, cursor)
            .on("/users"),
    };
    let page = api.get(&path)?;
    let users: Vec<Value> = list(&page.value).iter().map(row).collect();
    structured(&json!({ "users": users, "nextCursor": page.next }))
}

/// The search expression of findUsers' filters, `None` without any.
fn search(input: &Find) -> Result<Option<String>, Failure> {
    let mut terms = Vec::new();
    if let Some(query) = &input.query {
        let query = filled("query", query)?;
        let mut any: Vec<String> = ["firstName", "lastName", "displayName", "email", "login"]
            .iter()
            .map(|field| format!("profile.{field} sw {}", quoted(query)))
            .collect();
        if let Some((first, last)) = query.split_once(' ') {
            any.push(format!(
                "(profile.firstName sw {} and profile.lastName sw {})",
                quoted(first),
                quoted(last)
            ));
        }
        terms.push(any_of(&any));
    }
    if !input.status.is_empty() {
        let any: Vec<String> = input
            .status
            .iter()
            .map(|status| format!("status eq {}", quoted(status.as_str())))
            .collect();
        terms.push(any_of(&any));
    }
    for (name, value) in &input.attributes {
        let named = !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        let value = match value {
            Value::String(value) if named => quoted(value),
            Value::Bool(_) | Value::Number(_) if named => value.to_string(),
            _ => {
                return Err(invalid(format!(
                    "attributes.{name}: give a profile attribute's variable name, such as \
                     department, with a text, number or true/false value"
                )));
            }
        };
        terms.push(format!("profile.{name} eq {value}"));
    }
    if let Some(search) = &input.search {
        let search = filled("search", search)?;
        terms.push(if terms.is_empty() {
            search.to_owned()
        } else {
            format!("({search})")
        });
    }
    Ok(all_of(&terms))
}

/// The id of the user `who` names: an id as it is, a login (or its
/// unambiguous short form) looked up; else the refusal's text.
///
/// # Errors
///
/// [`Failure::Connector`] when the request fails.
pub(crate) fn resolve(api: &mut Api<'_>, who: &str) -> Result<Result<String, String>, Failure> {
    if is_id(who, "00u") {
        return Ok(Ok(who.to_owned()));
    }
    let found = api.try_get(&format!("/users/{}", encode(who)))?;
    Ok(found.map(|page| text(&page.value["id"]).to_owned()))
}

/// What a list of users shows of one.
pub(crate) fn row(user: &Value) -> Value {
    let profile = &user["profile"];
    let mut row = Map::new();
    row.insert("id".into(), user["id"].clone());
    row.insert("login".into(), profile["login"].clone());
    row.insert("name".into(), name(profile));
    row.insert("email".into(), profile["email"].clone());
    row.insert("status".into(), user["status"].clone());
    row.extend(pick(profile, &["title", "department"]));
    row.extend(pick(user, &["created", "lastLogin"]));
    Value::Object(row)
}

/// The name a profile shows: its display name, else first and last name.
pub(crate) fn name(profile: &Value) -> Value {
    if !text(&profile["displayName"]).is_empty() {
        return profile["displayName"].clone();
    }
    let name = format!(
        "{} {}",
        text(&profile["firstName"]),
        text(&profile["lastName"])
    );
    name.trim().into()
}

/// All of a user that is worth reading: its state and every profile
/// attribute that is set.
fn detail(user: &Value) -> Map<String, Value> {
    let mut out = pick(user, &["id", "status"]);
    out.insert("name".into(), name(&user["profile"]));
    out.extend(pick(
        user,
        &[
            "created",
            "activated",
            "statusChanged",
            "lastLogin",
            "lastUpdated",
            "passwordChanged",
        ],
    ));
    out.insert(
        "signInWith".into(),
        user["credentials"]["provider"]["type"].clone(),
    );
    let mut profile = user["profile"].clone();
    if let Some(profile) = profile.as_object_mut() {
        profile.retain(|_, value| !value.is_null());
    }
    out.insert("profile".into(), profile);
    out
}

/// A part of getUser's answer beside the profile.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Section {
    Groups,
    Apps,
    Factors,
    Roles,
}

impl Section {
    /// Its name in the answer, and the path under the user it is read from.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Groups => ("groups", "groups"),
            Self::Apps => ("apps", "appLinks"),
            Self::Factors => ("factors", "factors"),
            Self::Roles => ("roles", "roles"),
        }
    }

    /// What the answer shows of the section Okta sent.
    fn read(self, value: &Value) -> Value {
        let items = list(value).iter();
        match self {
            Self::Groups => items.map(groups::brief).collect(),
            Self::Apps => {
                // Okta lists an app with several links (Google's) once per link.
                let mut seen: Vec<Value> = Vec::new();
                for link in items {
                    let app = json!({
                        "id": link["appInstanceId"], "label": link["label"], "name": link["appName"],
                    });
                    if !seen.iter().any(|known| known["id"] == app["id"]) {
                        seen.push(app);
                    }
                }
                seen.into()
            }
            Self::Factors => items
                .map(|factor| {
                    let mut out = pick(factor, &["id", "factorType", "provider", "status"]);
                    let profile = &factor["profile"];
                    let on = [
                        "phoneNumber",
                        "email",
                        "name",
                        "authenticatorName",
                        "credentialId",
                    ]
                    .iter()
                    .map(|field| &profile[*field])
                    .find(|value| value.is_string());
                    out.insert("on".into(), on.cloned().unwrap_or_default());
                    Value::Object(out)
                })
                .collect(),
            Self::Roles => items.map(role).collect(),
        }
    }
}

/// What the answer shows of an admin role assignment.
pub(crate) fn role(role: &Value) -> Value {
    Value::Object(pick(
        role,
        &["id", "label", "type", "status", "assignmentType"],
    ))
}

/// getUser's input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Get {
    user: String,
    include: Option<Vec<Section>>,
}

/// Reads a user with their groups, apps, factors and admin roles; a
/// section Okta refuses is answered under `errors`.
///
/// # Errors
///
/// [`Failure`] when Okta refuses the user or a request fails.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let who = filled("user", &input.user)?;
    let user = api.get(&format!("/users/{}", encode(who)))?.value;
    let mut out = detail(&user);
    let all = [
        Section::Groups,
        Section::Apps,
        Section::Factors,
        Section::Roles,
    ];
    let mut errors = Map::new();
    for section in input.include.as_deref().unwrap_or(&all) {
        let (name, path) = section.names();
        match api.try_get(&format!("/users/{}/{path}", text(&user["id"])))? {
            Ok(page) => out.insert(name.into(), section.read(&page.value)),
            Err(error) => errors.insert(name.into(), error.into()),
        };
    }
    out.insert("errors".into(), errors.into());
    structured(&out)
}

/// createUser's input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Create {
    first_name: String,
    last_name: String,
    email: String,
    login: Option<String>,
    #[serde(default)]
    profile: Map<String, Value>,
    #[serde(default)]
    groups: Vec<String>,
    activate: Option<bool>,
}

/// Creates a user without a password, in the groups named, and unless told
/// otherwise activates them, which emails them how to set one.
///
/// # Errors
///
/// [`Failure`] when a field is blank or repeated, a group is not found or
/// Okta refuses.
pub(crate) fn create(api: &mut Api<'_>, input: &Create) -> Result<ToolResponse, Failure> {
    let email = email("email", &input.email)?;
    let login = match &input.login {
        Some(login) => filled("login", login)?,
        None => email,
    };
    let mut profile = Map::new();
    for (key, value) in [
        ("firstName", filled("firstName", &input.first_name)?),
        ("lastName", filled("lastName", &input.last_name)?),
        ("email", email),
        ("login", login),
    ] {
        if input.profile.contains_key(key) {
            return Err(invalid(format!("give {key} on its own, not in profile")));
        }
        profile.insert(key.into(), value.into());
    }
    profile.extend(input.profile.clone());
    let mut ids = Vec::new();
    for group in &input.groups {
        ids.push(groups::resolve(api, filled("groups", group)?)?.map_err(tool_error)?);
    }
    let mut body = json!({ "profile": profile });
    if !ids.is_empty() {
        body["groupIds"] = ids.clone().into();
    }
    let activate = input.activate.unwrap_or(true);
    let user = api.write(Method::Post, &format!("/users?activate={activate}"), &body)?;
    let mut out = detail(&user);
    out.insert("groupIds".into(), ids.into());
    structured(&out)
}

/// `value` as an email address.
///
/// # Errors
///
/// [`Failure::Connector`] when it has no text on both sides of an `@`.
fn email<'a>(field: &str, value: &'a str) -> Result<&'a str, Failure> {
    let value = value.trim();
    match value.split_once('@') {
        Some((name, domain)) if !name.is_empty() && !domain.is_empty() => Ok(value),
        _ => Err(invalid(format!(
            "{field} {value:?} is not an email address"
        ))),
    }
}

/// updateUser's input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Update {
    user: String,
    profile: Map<String, Value>,
}

/// Changes the profile attributes given and keeps the rest.
///
/// # Errors
///
/// [`Failure`] when nothing is given or Okta refuses.
pub(crate) fn update(api: &mut Api<'_>, input: &Update) -> Result<ToolResponse, Failure> {
    let who = filled("user", &input.user)?;
    if input.profile.is_empty() {
        return Err(invalid(
            "profile is empty: give the attributes to change, such as {\"title\": \"Director\"}",
        ));
    }
    let user = api.write(
        Method::Post,
        &format!("/users/{}", encode(who)),
        &json!({ "profile": input.profile }),
    )?;
    structured(&detail(&user))
}
