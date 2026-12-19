// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Users (customers and agents) and organizations: found by words, ids or
//! external id, and users created or updated.

use mesher_connectors_kit::structured;
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Api, Failure, Query, invalid, joined, list, next_page, one_of, paging};

/// User roles.
const ROLES: [&str; 3] = ["end-user", "agent", "admin"];

/// findUsers' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FindUsers {
    query: Option<String>,
    role: Option<String>,
    ids: Option<Vec<u64>>,
    external_id: Option<String>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds users by search, ids or external id.
///
/// # Errors
///
/// [`Failure`] when the input is refused or the request fails.
pub(crate) fn find_users(api: &mut Api<'_>, input: &FindUsers) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging(input.limit, input.page, 25, 100)?;
    let role = one_of("role", input.role.as_ref(), &ROLES)?;
    let searched = input.query.is_some() || role.is_some();
    let path = match (searched, &input.ids, &input.external_id) {
        (false, Some(ids), None) => {
            check_ids(ids)?;
            format!("/users/show_many?ids={}&include=organizations", joined(ids))
        }
        (false, None, Some(external)) => Query::default()
            .text("external_id", Some(external))
            .raw("include", Some("organizations".into()))
            .on("/users/search"),
        (true, None, None) => {
            let mut terms: Vec<String> = input.query.iter().map(|q| q.trim().to_owned()).collect();
            terms.extend(role.map(|role| format!("role:{role}")));
            Query::default()
                .text("query", Some(&terms.join(" ")))
                .raw("per_page", Some(limit.to_string()))
                .raw("page", Some(page.to_string()))
                .raw("include", Some("organizations".into()))
                .on("/users/search")
        }
        _ => {
            return Err(invalid(
                "give a query (and or a role), ids or externalId: one way to find users",
            ));
        }
    };
    let answer = api.get(&path)?;
    let organizations = list(answer.get("organizations"));
    let users: Vec<Value> = list(answer.get("users"))
        .iter()
        .map(|found| user(api, found, organizations))
        .collect();
    let count = answer
        .get("count")
        .cloned()
        .unwrap_or_else(|| Value::from(users.len()));
    structured(&json!({
        "count": count,
        "users": users,
        "nextPage": next_page(&answer, page),
    }))
}

/// Refuses an empty list or more than 100 ids.
fn check_ids(ids: &[u64]) -> Result<(), Failure> {
    if ids.is_empty() || ids.len() > 100 {
        return Err(invalid("ids takes 1 to 100 ids"));
    }
    Ok(())
}

/// A user as tools answer it, with the organization's name when
/// `organizations` has it.
fn user(api: &Api<'_>, found: &Value, organizations: &[Value]) -> Value {
    let organization = match found["organization_id"].as_u64() {
        Some(id) => {
            let named = organizations.iter().find(|org| org["id"] == id);
            match named {
                Some(org) => json!({ "id": id, "name": org["name"] }),
                None => json!({ "id": id }),
            }
        }
        None => Value::Null,
    };
    json!({
        "id": found["id"],
        "name": found["name"],
        "email": found["email"],
        "phone": found["phone"],
        "role": found["role"],
        "organization": organization,
        "tags": found["tags"],
        "externalId": found["external_id"],
        "timeZone": found["time_zone"],
        "locale": found["locale"],
        "verified": found["verified"],
        "suspended": found["suspended"],
        "lastLoginAt": found["last_login_at"],
        "createdAt": found["created_at"],
        "notes": found["notes"],
        "details": found["details"],
        "userFields": found["user_fields"],
        "url": api.agent_url("users", &found["id"]),
    })
}

/// saveUser's input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct SaveUser {
    user_id: Option<u64>,
    email: Option<String>,
    external_id: Option<String>,
    name: Option<String>,
    role: Option<String>,
    phone: Option<String>,
    organization_id: Option<u64>,
    tags: Option<Vec<String>>,
    notes: Option<String>,
    details: Option<String>,
    user_fields: Option<Map<String, Value>>,
}

/// Creates or updates a user.
///
/// # Errors
///
/// [`Failure`] when the input is refused or Zendesk refuses the user.
pub(crate) fn save_user(api: &mut Api<'_>, input: &SaveUser) -> Result<ToolResponse, Failure> {
    let role = one_of("role", input.role.as_ref(), &ROLES)?;
    let mut fields = Map::new();
    let texts = [
        ("email", input.email.as_deref()),
        ("external_id", input.external_id.as_deref()),
        ("name", input.name.as_deref()),
        ("role", role),
        ("phone", input.phone.as_deref()),
    ];
    for (key, value) in texts {
        if let Some(value) = value {
            fields.insert(key.into(), Value::from(value));
        }
    }
    if let Some(organization) = input.organization_id {
        fields.insert("organization_id".into(), Value::from(organization));
    }
    if let Some(tags) = &input.tags {
        fields.insert("tags".into(), Value::from(tags.clone()));
    }
    for (key, value) in [
        ("notes", input.notes.as_deref()),
        ("details", input.details.as_deref()),
    ] {
        if let Some(value) = value {
            fields.insert(key.into(), Value::from(value));
        }
    }
    if let Some(custom) = &input.user_fields {
        fields.insert("user_fields".into(), Value::Object(custom.clone()));
    }
    let (method, path) = match input.user_id {
        Some(_) if fields.is_empty() => {
            return Err(invalid("nothing to change: give a field to set"));
        }
        Some(id) => (Method::Put, format!("/users/{id}")),
        None if input.email.is_none() && input.external_id.is_none() => {
            return Err(invalid(
                "give userId to update a user, or an email or externalId that finds or \
                 creates one",
            ));
        }
        None => (Method::Post, "/users/create_or_update".to_owned()),
    };
    let (status, answer) = api.write(method, &path, &json!({ "user": fields }))?;
    let saved = user(api, &answer["user"], &[]);
    structured(&json!({ "user": saved, "created": status == 201 }))
}

/// findOrganizations' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct FindOrganizations {
    name: Option<String>,
    ids: Option<Vec<u64>>,
    external_id: Option<String>,
    limit: Option<u64>,
    page: Option<u64>,
}

/// Finds organizations by part of their name, ids or external id, or
/// lists them.
///
/// # Errors
///
/// [`Failure`] when the input is refused or the request fails.
pub(crate) fn find_organizations(
    api: &mut Api<'_>,
    input: &FindOrganizations,
) -> Result<ToolResponse, Failure> {
    let (limit, page) = paging(input.limit, input.page, 25, 100)?;
    let paged = |query: Query| {
        query
            .raw("per_page", Some(limit.to_string()))
            .raw("page", Some(page.to_string()))
    };
    let path = match (&input.name, &input.ids, &input.external_id) {
        (Some(name), None, None) => {
            if name.trim().chars().count() < 2 {
                return Err(invalid("name needs at least 2 characters"));
            }
            paged(Query::default().text("name", Some(name.trim())))
                .on("/organizations/autocomplete")
        }
        (None, Some(ids), None) => {
            check_ids(ids)?;
            format!("/organizations/show_many?ids={}", joined(ids))
        }
        (None, None, Some(external)) => Query::default()
            .text("external_id", Some(external))
            .on("/organizations/search"),
        (None, None, None) => paged(Query::default()).on("/organizations"),
        _ => {
            return Err(invalid(
                "give name, ids or externalId (one of them), or none to list every \
                 organization",
            ));
        }
    };
    let answer = api.get(&path)?;
    let organizations: Vec<Value> = list(answer.get("organizations"))
        .iter()
        .map(|found| {
            json!({
                "id": found["id"],
                "name": found["name"],
                "domainNames": found["domain_names"],
                "tags": found["tags"],
                "details": found["details"],
                "notes": found["notes"],
                "groupId": found["group_id"],
                "externalId": found["external_id"],
                "sharedTickets": found["shared_tickets"],
                "fields": found["organization_fields"],
                "createdAt": found["created_at"],
                "updatedAt": found["updated_at"],
                "url": api.agent_url("organizations", &found["id"]),
            })
        })
        .collect();
    let count = answer
        .get("count")
        .cloned()
        .unwrap_or_else(|| Value::from(organizations.len()));
    structured(&json!({
        "count": count,
        "organizations": organizations,
        "nextPage": next_page(&answer, page),
    }))
}
