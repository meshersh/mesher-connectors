// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Finding servers (guilds), channels and roles by name, so a tool can take
//! `"guild": "Acme", "channel": "general"` as well as ids.

use mesher_connectors_kit::{Failure, Transport, with_query};
use serde::{Deserialize, Serialize};

use crate::Api;
use crate::discord::{fetch, is_snowflake, not_found, snowflake};

/// The most guilds one page of `/users/@me/guilds` holds.
const GUILD_PAGE: usize = 200;

/// The most pages of guilds read: 1000 servers.
const MAX_GUILD_PAGES: usize = 5;

/// The most servers searched for a channel named without its server.
pub const MAX_SEARCH_GUILDS: usize = 10;

/// The most names an error lists.
const MAX_NAMES: usize = 50;

/// Channel types, as Discord numbers them.
pub mod kind {
    /// A text channel in a server.
    pub const TEXT: u16 = 0;
    /// A direct message.
    pub const DM: u16 = 1;
    /// A voice channel.
    pub const VOICE: u16 = 2;
    /// A category, which holds channels.
    pub const CATEGORY: u16 = 4;
    /// An announcement channel.
    pub const ANNOUNCEMENT: u16 = 5;
    /// A thread in an announcement channel.
    pub const ANNOUNCEMENT_THREAD: u16 = 10;
    /// A public thread.
    pub const PUBLIC_THREAD: u16 = 11;
    /// A private thread.
    pub const PRIVATE_THREAD: u16 = 12;
    /// A stage channel.
    pub const STAGE: u16 = 13;
    /// A forum, which holds only threads (posts).
    pub const FORUM: u16 = 15;
    /// A media channel, which holds only threads (posts).
    pub const MEDIA: u16 = 16;
}

/// The name a tool gives a channel type.
pub fn kind_name(kind: u16) -> &'static str {
    match kind {
        kind::TEXT => "text",
        kind::DM => "dm",
        kind::VOICE => "voice",
        3 => "group-dm",
        kind::CATEGORY => "category",
        kind::ANNOUNCEMENT => "announcement",
        kind::ANNOUNCEMENT_THREAD => "announcement-thread",
        kind::PUBLIC_THREAD => "public-thread",
        kind::PRIVATE_THREAD => "private-thread",
        kind::STAGE => "stage",
        14 => "directory",
        kind::FORUM => "forum",
        kind::MEDIA => "media",
        _ => "other",
    }
}

/// A server the bot is in, as `/users/@me/guilds` lists it.
#[derive(Debug, Clone, Deserialize)]
pub struct Guild {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub approximate_member_count: Option<u64>,
}

/// Every server the bot is in, 200 a page, up to 1000.
pub fn guilds(api: &Api, transport: &mut impl Transport) -> Result<Vec<Guild>, Failure> {
    let mut all = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..MAX_GUILD_PAGES {
        let path = with_query(
            "/users/@me/guilds",
            [
                ("limit", Some(GUILD_PAGE.to_string())),
                ("after", after.take()),
                ("with_counts", Some("true".to_owned())),
            ],
        );
        let page: Vec<Guild> = fetch(transport, api.get(&path))?;
        let full = page.len() == GUILD_PAGE;
        after = page.last().map(|guild| guild.id.clone());
        all.extend(page);
        if !full {
            break;
        }
    }
    Ok(all)
}

/// The server in `list` that `guild` names, by id or by name (any case).
pub fn find_guild<'a>(list: &'a [Guild], guild: &str) -> Result<&'a Guild, Failure> {
    let wanted = guild.trim();
    let lower = wanted.to_lowercase();
    let found: Vec<&Guild> = list
        .iter()
        .filter(|g| g.id == wanted || g.name.to_lowercase() == lower)
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(not_found(format!(
            "the bot is in no server {wanted:?}; it is in: {}",
            names(list.iter().map(|g| format!("{} ({})", g.name, g.id)))
        ))),
        many => Err(not_found(format!(
            "several servers are named {wanted:?}: {}; give guild as an id",
            names(many.iter().map(|g| format!("{} ({})", g.name, g.id)))
        ))),
    }
}

/// The id of the server `guild` names: itself when it is an id, else the
/// id of the server of that name.
pub fn guild_id(api: &Api, transport: &mut impl Transport, guild: &str) -> Result<String, Failure> {
    let guild = guild.trim();
    if is_snowflake(guild) {
        return Ok(guild.to_owned());
    }
    let list = guilds(api, transport)?;
    Ok(find_guild(&list, guild)?.id.clone())
}

/// `items`, comma-separated, at most [`MAX_NAMES`] of them; "none" when
/// there are none.
fn names(items: impl Iterator<Item = String>) -> String {
    let mut items: Vec<String> = items.collect();
    if items.is_empty() {
        return "none".to_owned();
    }
    if items.len() > MAX_NAMES {
        let more = items.len() - MAX_NAMES;
        items.truncate(MAX_NAMES);
        items.push(format!("and {more} more"));
    }
    items.join(", ")
}

/// A forum's tag, which a post can carry.
#[derive(Debug, Clone, Deserialize)]
pub struct Tag {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// A thread's state.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ThreadMetadata {
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub locked: bool,
}

/// A channel, as the API describes one.
#[derive(Debug, Clone, Deserialize)]
pub struct Channel {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: u16,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub position: i64,
    #[serde(default)]
    pub guild_id: Option<String>,
    #[serde(default)]
    pub available_tags: Vec<Tag>,
    #[serde(default)]
    pub thread_metadata: Option<ThreadMetadata>,
}

/// The channels of a server the bot can see (no threads).
pub fn guild_channels(
    api: &Api,
    transport: &mut impl Transport,
    guild_id: &str,
) -> Result<Vec<Channel>, Failure> {
    fetch(transport, api.get(&format!("/guilds/{guild_id}/channels")))
}

/// One channel, by id.
pub fn channel(
    api: &Api,
    transport: &mut impl Transport,
    channel_id: &str,
) -> Result<Channel, Failure> {
    fetch(transport, api.get(&format!("/channels/{channel_id}")))
}

/// How a tool names a channel: by id, or by name with its server.
#[derive(Debug, Clone, Copy, Default)]
pub struct ChannelRef<'a> {
    pub id: Option<&'a str>,
    pub name: Option<&'a str>,
    pub guild: Option<&'a str>,
}

/// A channel a tool named, with what is known of it.
#[derive(Debug, Clone)]
pub struct Target {
    pub id: String,
    /// Its server, when known: the guild given as an id, or the server the
    /// name was found in.
    pub guild_id: Option<String>,
    /// The channel, when it was looked up by name.
    pub channel: Option<Channel>,
}

/// The channel `named` names.
///
/// # Errors
///
/// [`Failure::Connector`] when it names none or two ways, or an id is not
/// one; [`Failure::Api`] when no channel or several have the name.
pub fn resolve_channel(
    api: &Api,
    transport: &mut impl Transport,
    named: ChannelRef<'_>,
) -> Result<Target, Failure> {
    match (named.id, named.name) {
        (Some(id), None) => Ok(Target {
            id: snowflake("channelId", id.trim())?.to_owned(),
            guild_id: named
                .guild
                .map(str::trim)
                .filter(|guild| is_snowflake(guild))
                .map(str::to_owned),
            channel: None,
        }),
        (None, Some(name)) => by_name(api, transport, name, named.guild),
        _ => Err(crate::discord::invalid(
            "give channelId, or channel (its name) with guild, not both",
        )),
    }
}

/// The channel called `name` in `guild`, or in any server the bot is in
/// when there are few.
fn by_name(
    api: &Api,
    transport: &mut impl Transport,
    name: &str,
    guild: Option<&str>,
) -> Result<Target, Failure> {
    let wanted = name.trim().trim_start_matches('#').to_lowercase();
    let servers: Vec<String> = match guild.map(str::trim) {
        Some(guild) if is_snowflake(guild) => vec![guild.to_owned()],
        Some(guild) => vec![find_guild(&guilds(api, transport)?, guild)?.id.clone()],
        None => {
            let list = guilds(api, transport)?;
            if list.len() > MAX_SEARCH_GUILDS {
                return Err(not_found(format!(
                    "the bot is in {} servers: give guild (its id or name) with channel",
                    list.len()
                )));
            }
            list.into_iter().map(|g| g.id).collect()
        }
    };
    let mut found = Vec::new();
    let mut others = Vec::new();
    for guild_id in &servers {
        for channel in guild_channels(api, transport, guild_id)? {
            let Some(channel_name) = channel.name.clone() else {
                continue;
            };
            if channel.kind == kind::CATEGORY {
                continue;
            }
            if channel_name.to_lowercase() == wanted {
                found.push((guild_id.clone(), channel));
            } else {
                others.push(channel_name);
            }
        }
    }
    if found.len() > 1 {
        return Err(not_found(format!(
            "several channels are named #{wanted}: {}; give channelId or guild",
            names(found.iter().map(|(g, c)| format!("{} in server {g}", c.id)))
        )));
    }
    let Some((guild_id, channel)) = found.pop() else {
        return Err(not_found(format!(
            "no channel #{wanted} the bot can see; channels: {}",
            names(others.into_iter())
        )));
    };
    Ok(Target {
        id: channel.id.clone(),
        guild_id: Some(guild_id),
        channel: Some(channel),
    })
}

/// A role in a server.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Role {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing)]
    pub position: i64,
    #[serde(default)]
    pub mentionable: bool,
    #[serde(default)]
    pub managed: bool,
}

/// A server's roles, highest first.
pub fn roles(
    api: &Api,
    transport: &mut impl Transport,
    guild_id: &str,
) -> Result<Vec<Role>, Failure> {
    let mut roles: Vec<Role> = fetch(transport, api.get(&format!("/guilds/{guild_id}/roles")))?;
    roles.sort_by_key(|role| std::cmp::Reverse(role.position));
    Ok(roles)
}

/// The role in `list` that `role` names, by id or by name (any case).
pub fn find_role<'a>(list: &'a [Role], role: &str) -> Result<&'a Role, Failure> {
    let wanted = role.trim().trim_start_matches('@');
    let lower = wanted.to_lowercase();
    let found: Vec<&Role> = list
        .iter()
        .filter(|r| r.id == wanted || r.name.to_lowercase() == lower)
        .collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(not_found(format!(
            "no role {wanted:?} in the server; roles: {}",
            names(list.iter().map(|r| r.name.clone()))
        ))),
        many => Err(not_found(format!(
            "several roles are named {wanted:?}: {}; give the role's id",
            names(many.iter().map(|r| r.id.clone()))
        ))),
    }
}

/// The link that opens a channel, or a message in it, in Discord: under
/// `@me` for a direct message.
pub fn link(guild_id: Option<&str>, channel_id: &str, message_id: Option<&str>) -> String {
    let guild = guild_id.unwrap_or("@me");
    match message_id {
        Some(message) => format!("https://discord.com/channels/{guild}/{channel_id}/{message}"),
        None => format!("https://discord.com/channels/{guild}/{channel_id}"),
    }
}
