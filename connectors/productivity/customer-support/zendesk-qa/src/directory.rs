// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Who and what the account has: its workspaces with their users and
//! scorecards, and its users found by name or email.

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Api;
use crate::qa::{Budget, Id, fetch, id_text, list_at, not_found, pick, text, workspaces};

/// A part of a workspace `listWorkspaces` can add.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Users,
    Scorecards,
}

/// `listWorkspaces`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct WorkspacesInput {
    #[serde(default)]
    workspace_id: Option<Id>,
    #[serde(default)]
    include: Vec<Part>,
}

/// One workspace in `listWorkspaces`'s answer.
#[derive(Debug, Serialize)]
struct WorkspaceOut {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    users: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scorecards: Option<Vec<Value>>,
}

/// `listWorkspaces`'s answer.
#[derive(Debug, Serialize)]
struct Workspaces {
    workspaces: Vec<WorkspaceOut>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// The keys of a scorecard kept in answers.
const SCORECARD_KEYS: [&str; 10] = [
    "id",
    "name",
    "scoringMode",
    "passThreshold",
    "basePoints",
    "minTotalPoints",
    "createdAt",
    "updatedAt",
    "groups",
    "categories",
];

/// The keys of a scorecard's category kept in answers.
const CATEGORY_KEYS: [&str; 7] = [
    "ratingCategoryId",
    "name",
    "position",
    "weight",
    "scale",
    "skippable",
    "ratingOptions",
];

/// `listWorkspaces`: the account's workspaces (or the one named), each
/// with its users and scorecards when asked.
pub fn list_workspaces(
    api: &Api,
    transport: &mut impl Transport,
    input: &WorkspacesInput,
) -> Result<ToolResponse, Failure> {
    let mut all = workspaces(api, transport)?;
    if let Some(Id(id)) = &input.workspace_id {
        if !all.iter().any(|workspace| workspace.id == *id) {
            let ids: Vec<String> = all
                .iter()
                .map(|w| format!("{} ({})", w.id, w.name.as_deref().unwrap_or_default()))
                .collect();
            return Err(not_found(format!(
                "no workspace {id}; the account has {}",
                if ids.is_empty() {
                    "none".to_owned()
                } else {
                    ids.join(", ")
                }
            )));
        }
        all.retain(|workspace| workspace.id == *id);
    }
    let mut budget = Budget::default();
    let mut skipped = 0;
    let mut out = Vec::with_capacity(all.len());
    for workspace in all {
        let mut entry = WorkspaceOut {
            name: workspace.name.unwrap_or_default(),
            users: None,
            scorecards: None,
            id: workspace.id,
        };
        for part in &input.include {
            if !budget.take() {
                skipped += 1;
                continue;
            }
            let path = format!("/export/workspace/{}", encode(&entry.id));
            match part {
                Part::Users => {
                    entry.users = Some(users_at(api, transport, &format!("{path}/users"))?);
                }
                Part::Scorecards => {
                    let body = fetch(transport, api.get(&format!("{path}/scorecards")))?;
                    entry.scorecards =
                        Some(list_at(&body, "data")?.iter().map(scorecard).collect());
                }
            }
        }
        out.push(entry);
    }
    structured(&Workspaces {
        workspaces: out,
        note: (skipped > 0).then(|| {
            format!(
                "{skipped} workspace parts were left out to keep the call short: name a \
                 workspace with workspaceId"
            )
        }),
    })
}

/// A scorecard with the keys answers keep.
fn scorecard(value: &Value) -> Value {
    let mut out = pick(value, &SCORECARD_KEYS);
    if let Some(categories) = value.get("categories").and_then(Value::as_array) {
        out["categories"] = categories
            .iter()
            .map(|category| pick(category, &CATEGORY_KEYS))
            .collect();
    }
    out
}

/// The users at `path`: id, name and email.
fn users_at(api: &Api, transport: &mut impl Transport, path: &str) -> Result<Vec<Value>, Failure> {
    let body = fetch(transport, api.get(path))?;
    Ok(list_at(&body, "users")?
        .iter()
        .map(|user| {
            serde_json::json!({
                "id": id_text(user.get("id")),
                "name": text(user, "name"),
                "email": text(user, "email"),
            })
        })
        .collect())
}

/// `findUsers`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UsersInput {
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    workspace_id: Option<Id>,
}

/// `findUsers`'s answer.
#[derive(Debug, Serialize)]
struct Users {
    users: Vec<Value>,
    count: usize,
}

/// `findUsers`: the account's users (or a workspace's) whose name or email
/// holds `query`, ignoring case.
pub fn find_users(
    api: &Api,
    transport: &mut impl Transport,
    input: &UsersInput,
) -> Result<ToolResponse, Failure> {
    let path = match &input.workspace_id {
        Some(Id(id)) => format!("/export/workspace/{}/users", encode(id)),
        None => "/export/users".to_owned(),
    };
    let query = input
        .query
        .as_deref()
        .map_or_default(str::trim)
        .to_lowercase();
    let users: Vec<Value> = users_at(api, transport, &path)?
        .into_iter()
        .filter(|user| {
            text(user, "name").to_lowercase().contains(&query)
                || text(user, "email").to_lowercase().contains(&query)
        })
        .collect();
    structured(&Users {
        count: users.len(),
        users,
    })
}
