// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What the account is made of: the signed-in user, its users, pipelines
//! with their stages, loss reasons and call outcomes. Also finding a user
//! by `me`, email, name or id, for the tools that take an owner.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Api;
use crate::sell::{MAX_PER_PAGE, Query, id_of, invalid, list, not_found, one, str_of};

/// The most pages a full list follows: 1000 records.
const MAX_PAGES: u32 = 10;

/// A part of the account `getAccount` can list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Users,
    Pipelines,
    LossReasons,
    CallOutcomes,
}

/// `getAccount`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AccountInput {
    #[serde(default)]
    include: Option<Vec<Part>>,
}

/// `getAccount`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Account {
    me: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    users: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pipelines: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    loss_reasons: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    call_outcomes: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// `getAccount`: the signed-in user and the parts asked for (all by
/// default).
pub fn get_account(
    api: &Api,
    transport: &mut impl Transport,
    input: &AccountInput,
) -> Result<ToolResponse, Failure> {
    let parts = input.include.clone().unwrap_or_else(|| {
        vec![
            Part::Users,
            Part::Pipelines,
            Part::LossReasons,
            Part::CallOutcomes,
        ]
    });
    let me = user(&one(transport, api.get("/users/self"))?);
    let mut account = Account {
        me,
        users: None,
        pipelines: None,
        loss_reasons: None,
        call_outcomes: None,
        note: None,
    };
    let mut cut = Vec::new();
    if parts.contains(&Part::Users) {
        let (users, all) = list_all(
            api,
            transport,
            "/users",
            &Query::new().with("sort_by", "name"),
        )?;
        if !all {
            cut.push("users");
        }
        account.users = Some(users.iter().map(user).collect());
    }
    if parts.contains(&Part::Pipelines) {
        account.pipelines = Some(pipelines(api, transport)?);
    }
    if parts.contains(&Part::LossReasons) {
        let (reasons, _) = list_all(api, transport, "/loss_reasons", &Query::new())?;
        account.loss_reasons = Some(reasons.iter().map(named).collect());
    }
    if parts.contains(&Part::CallOutcomes) {
        let (outcomes, _) = list_all(api, transport, "/call_outcomes", &Query::new())?;
        account.call_outcomes = Some(outcomes.iter().map(named).collect());
    }
    if !cut.is_empty() {
        account.note = Some(format!(
            "only the first {} {} are listed",
            MAX_PAGES * MAX_PER_PAGE,
            cut.join(" and ")
        ));
    }
    structured(&account)
}

/// Every pipeline, each with its stages in position order.
fn pipelines(api: &Api, transport: &mut impl Transport) -> Result<Vec<Value>, Failure> {
    let (pipelines, _) = list_all(
        api,
        transport,
        "/pipelines",
        &Query::new().with("sort_by", "id"),
    )?;
    let (stages, _) = list_all(
        api,
        transport,
        "/stages",
        &Query::new().with("sort_by", "pipeline_id,position"),
    )?;
    Ok(pipelines
        .iter()
        .map(|pipeline| {
            let id = id_of(pipeline);
            let mut of_pipeline: Vec<&Value> = stages
                .iter()
                .filter(|stage| stage.get("pipeline_id").and_then(Value::as_u64) == Some(id))
                .collect();
            of_pipeline.sort_by_key(|stage| stage.get("position").and_then(Value::as_i64));
            json!({
                "id": id,
                "name": str_of(pipeline, "name"),
                "disabled": pipeline.get("disabled").and_then(Value::as_bool).unwrap_or(false),
                "stages": of_pipeline.into_iter().map(stage).collect::<Vec<_>>(),
            })
        })
        .collect())
}

/// A stage as the tools give it: id, name, category, position,
/// likelihood, whether it is active and its pipeline.
pub fn stage(stage: &Value) -> Value {
    let mut out = json!({
        "id": id_of(stage),
        "name": str_of(stage, "name"),
        "category": str_of(stage, "category"),
        "pipelineId": stage.get("pipeline_id").and_then(Value::as_u64).unwrap_or_default(),
    });
    for (from, to) in [
        ("position", "position"),
        ("likelihood", "likelihood"),
        ("active", "active"),
    ] {
        if let Some(value) = stage.get(from).filter(|value| !value.is_null()) {
            out[to] = value.clone();
        }
    }
    out
}

/// A user as the tools give it: id, name, email, role and status.
fn user(user: &Value) -> Value {
    json!({
        "id": id_of(user),
        "name": str_of(user, "name"),
        "email": str_of(user, "email"),
        "role": str_of(user, "role"),
        "status": str_of(user, "status"),
    })
}

/// A resource as its id and name.
pub fn named(value: &Value) -> Value {
    json!({ "id": id_of(value), "name": str_of(value, "name") })
}

/// Every item of the list at `path` with `query`, 100 a page, up to
/// [`MAX_PAGES`] pages; and whether that was all of them.
pub fn list_all(
    api: &Api,
    transport: &mut impl Transport,
    path: &str,
    query: &Query,
) -> Result<(Vec<Value>, bool), Failure> {
    let mut items = Vec::new();
    for page in 1..=MAX_PAGES {
        let query = query
            .clone()
            .with("per_page", MAX_PER_PAGE)
            .with("page", page);
        let found = list(transport, api.get(&query.on(path)))?;
        items.extend(found.items);
        if !found.more {
            return Ok((items, true));
        }
    }
    Ok((items, false))
}

/// The id of the user `owner` names: `me`, an id, an email or a name.
///
/// # Errors
///
/// [`Failure::Api`] when no user, or more than one, has that email or
/// name; [`Failure::Connector`] for a blank `owner`.
pub fn owner_id(api: &Api, transport: &mut impl Transport, owner: &str) -> Result<u64, Failure> {
    let owner = owner.trim();
    if owner.is_empty() {
        return Err(invalid(
            "owner is empty: give me, a user id, an email or a name",
        ));
    }
    if owner.eq_ignore_ascii_case("me") {
        return Ok(id_of(&one(transport, api.get("/users/self"))?));
    }
    if let Ok(id) = owner.parse::<u64>() {
        return Ok(id);
    }
    let key = if owner.contains('@') { "email" } else { "name" };
    let found = list(
        transport,
        api.get(
            &Query::new()
                .with(key, owner)
                .with("per_page", 2)
                .on("/users"),
        ),
    )?;
    match found.items.as_slice() {
        [one] => Ok(id_of(one)),
        [] => Err(not_found(format!(
            "no Sell user has the {key} {owner:?}: getAccount lists the users"
        ))),
        _ => Err(not_found(format!(
            "several Sell users have the {key} {owner:?}: give the user's id (getAccount lists them)"
        ))),
    }
}
