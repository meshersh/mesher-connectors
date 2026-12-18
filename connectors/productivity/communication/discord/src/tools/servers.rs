// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listServers`: the servers the bot is in, each with its channels.

use std::collections::HashMap;

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use crate::Api;
use crate::discord::id_number;
use crate::lookup::{Role, find_guild, guild_channels, guilds, kind, kind_name, roles};

/// The most servers listed with their channels in one call.
const MAX_DETAILED: usize = 10;

/// `listServers`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListServers {
    guild: Option<String>,
    #[serde(default)]
    with_roles: bool,
    #[serde(default)]
    include_voice: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Server {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    member_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    channels: Option<Vec<ChannelOut>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    roles: Option<Vec<Role>>,
}

#[derive(Debug, Serialize)]
struct ChannelOut {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    topic: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
}

#[derive(Debug, Serialize)]
struct Servers {
    servers: Vec<Server>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// The servers the bot is in, each with the channels it can see (and its
/// roles when asked); one server when `guild` names it.
pub fn list_servers(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListServers,
) -> Result<ToolResponse, Failure> {
    let all = guilds(api, transport)?;
    let selected = match &input.guild {
        Some(guild) => vec![find_guild(&all, guild)?.clone()],
        None => all,
    };
    let detailed = selected.len() <= MAX_DETAILED;
    let note = (!detailed).then(|| {
        format!(
            "The bot is in {} servers: give guild to list one server's channels.",
            selected.len()
        )
    });
    let mut servers = Vec::with_capacity(selected.len());
    for guild in selected {
        let mut server = Server {
            id: guild.id,
            name: guild.name,
            member_count: guild.approximate_member_count,
            channels: None,
            roles: None,
        };
        if detailed {
            server.channels = Some(channels(api, transport, &server.id, input.include_voice)?);
            if input.with_roles {
                server.roles = Some(roles(api, transport, &server.id)?);
            }
        }
        servers.push(server);
    }
    structured(&Servers { servers, note })
}

/// A server's text, announcement, forum and media channels (and voice and
/// stage ones when asked), in the order Discord shows them, each with its
/// category's name.
fn channels(
    api: &Api,
    transport: &mut impl Transport,
    guild_id: &str,
    include_voice: bool,
) -> Result<Vec<ChannelOut>, Failure> {
    let all = guild_channels(api, transport, guild_id)?;
    let categories: HashMap<String, (i64, String)> = all
        .iter()
        .filter(|c| c.kind == kind::CATEGORY)
        .map(|c| {
            (
                c.id.clone(),
                (c.position, c.name.clone().unwrap_or_default()),
            )
        })
        .collect();
    let mut listed: Vec<((i64, u64, i64, u64), ChannelOut)> = all
        .into_iter()
        .filter(|c| {
            matches!(
                c.kind,
                kind::TEXT | kind::ANNOUNCEMENT | kind::FORUM | kind::MEDIA
            ) || (include_voice && matches!(c.kind, kind::VOICE | kind::STAGE))
        })
        .map(|c| {
            let parent = c.parent_id.as_ref().and_then(|id| categories.get(id));
            let key = (
                parent.map_or(-1, |(position, _)| *position),
                c.parent_id.as_deref().map_or(0, id_number),
                c.position,
                id_number(&c.id),
            );
            let channel = ChannelOut {
                kind: kind_name(c.kind),
                name: c.name.unwrap_or_default(),
                topic: c.topic.filter(|topic| !topic.is_empty()),
                category: parent.map(|(_, name)| name.clone()),
                id: c.id,
            };
            (key, channel)
        })
        .collect();
    listed.sort_by_key(|(key, _)| *key);
    Ok(listed.into_iter().map(|(_, channel)| channel).collect())
}
