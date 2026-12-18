// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `findMembers` and `manageRoles`.

use mesher_connectors_kit::{Failure, Transport, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};

use super::messages::User;
use crate::Api;
use crate::discord::{answer, fetch, invalid, snowflake};
use crate::lookup::{find_role, guild_id, roles};

/// The most members one search returns.
const MAX_MEMBERS: usize = 1000;
/// The members a search returns when the call names no limit.
const DEFAULT_MEMBERS: usize = 25;

/// `findMembers`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FindMembers {
    guild: String,
    query: String,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
struct ApiMember {
    #[serde(default)]
    user: User,
    #[serde(default)]
    nick: Option<String>,
    #[serde(default)]
    roles: Vec<String>,
    #[serde(default)]
    joined_at: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Member {
    id: String,
    username: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    global_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nick: Option<String>,
    bot: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    joined_at: Option<String>,
    roles: Vec<RoleName>,
}

#[derive(Debug, Clone, Serialize)]
struct RoleName {
    id: String,
    name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Members {
    guild_id: String,
    members: Vec<Member>,
}

/// The server's members whose username or nickname starts with `query`,
/// each with its roles by name.
pub fn find_members(
    api: &Api,
    transport: &mut impl Transport,
    input: &FindMembers,
) -> Result<ToolResponse, Failure> {
    let limit = input.limit.unwrap_or(DEFAULT_MEMBERS);
    if !(1..=MAX_MEMBERS).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_MEMBERS}")));
    }
    let query = input.query.trim().trim_start_matches('@');
    if query.is_empty() {
        return Err(invalid(
            "query must name the start of a username or nickname",
        ));
    }
    let guild = guild_id(api, transport, &input.guild)?;
    let path = with_query(
        &format!("/guilds/{guild}/members/search"),
        [
            ("query", Some(query.to_owned())),
            ("limit", Some(limit.to_string())),
        ],
    );
    let found: Vec<ApiMember> = fetch(transport, api.get(&path))?;
    let roles = roles(api, transport, &guild)?;
    let members = found
        .into_iter()
        .map(|member| Member {
            // The server's roles come highest first; a member's in that order.
            roles: roles
                .iter()
                .filter(|role| member.roles.contains(&role.id))
                .map(|role| RoleName {
                    id: role.id.clone(),
                    name: role.name.clone(),
                })
                .collect(),
            id: member.user.id,
            username: member.user.username,
            global_name: member.user.global_name,
            nick: member.nick,
            bot: member.user.bot,
            joined_at: member.joined_at,
        })
        .collect();
    structured(&Members {
        guild_id: guild,
        members,
    })
}

/// Whether to give a role or take it away.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Add,
    Remove,
}

/// `manageRoles`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ManageRoles {
    guild: String,
    user_id: String,
    role: String,
    action: Action,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Managed {
    guild_id: String,
    user_id: String,
    role: RoleName,
    action: Action,
}

/// Gives a member a role or takes it away, the role named by id or name.
pub fn manage_roles(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageRoles,
) -> Result<ToolResponse, Failure> {
    let user = snowflake("userId", input.user_id.trim())?;
    let guild = guild_id(api, transport, &input.guild)?;
    let roles = roles(api, transport, &guild)?;
    let role = find_role(&roles, &input.role)?;
    let path = format!("/guilds/{guild}/members/{user}/roles/{}", role.id);
    let method = match input.action {
        Action::Add => Method::Put,
        Action::Remove => Method::Delete,
    };
    answer(transport, api.request(method, &path))?;
    structured(&Managed {
        role: RoleName {
            id: role.id.clone(),
            name: role.name.clone(),
        },
        guild_id: guild,
        user_id: user.to_owned(),
        action: input.action,
    })
}
