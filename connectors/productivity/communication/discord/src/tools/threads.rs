// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createThread` (a thread from a message, a new thread or a forum post)
//! and `editChannel` (a channel's or thread's settings).

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::messages::post;
use super::{FileInput, Mention, Parts};
use crate::Api;
use crate::discord::{fetch, invalid, not_found, snowflake};
use crate::lookup::{self, Channel, ChannelRef, Tag, kind, kind_name, link, resolve_channel};

/// The minutes of inactivity after which Discord can archive a thread.
const ARCHIVE_MINUTES: [u32; 4] = [60, 1440, 4320, 10080];
/// The longest slowmode, in seconds.
const MAX_SLOWMODE: u32 = 21600;
/// The longest topic (a forum's; other channels take 1024).
const MAX_TOPIC: usize = 4096;
/// The most tags a forum post can carry.
const MAX_TAGS: usize = 5;

/// `createThread`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateThread {
    channel_id: Option<String>,
    channel: Option<String>,
    guild: Option<String>,
    name: String,
    message_id: Option<String>,
    #[serde(default)]
    private: bool,
    auto_archive_minutes: Option<u32>,
    content: Option<String>,
    embeds: Option<Vec<Value>>,
    files: Option<Vec<FileInput>>,
    mentions: Option<Vec<Mention>>,
    tags: Option<Vec<String>>,
}

/// A thread with the first message of a forum post.
#[derive(Debug, Deserialize)]
struct Post {
    #[serde(flatten)]
    channel: Channel,
    #[serde(default)]
    message: Option<FirstMessage>,
}

#[derive(Debug, Deserialize)]
struct FirstMessage {
    id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Created {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

/// Starts a thread: from a message, as a new thread in a text or
/// announcement channel (with a first message when given), or as a post in
/// a forum or media channel.
pub fn create_thread(
    api: &Api,
    transport: &mut impl Transport,
    input: CreateThread,
) -> Result<ToolResponse, Failure> {
    let name = thread_name(&input.name)?;
    let archive = archive_minutes(input.auto_archive_minutes)?;
    let message_id = match &input.message_id {
        Some(id) => Some(snowflake("messageId", id.trim())?.to_owned()),
        None => None,
    };
    let content = Parts::new(input.content, input.embeds, input.files, input.mentions)?;
    let tags = input.tags.unwrap_or_default();
    if tags.len() > MAX_TAGS {
        return Err(invalid(format!("a post takes at most {MAX_TAGS} tags")));
    }
    let target = resolve_channel(
        api,
        transport,
        ChannelRef {
            id: input.channel_id.as_deref(),
            name: input.channel.as_deref(),
            guild: input.guild.as_deref(),
        },
    )?;
    let mut body = Map::new();
    body.insert("name".into(), json!(name));
    if let Some(minutes) = archive {
        body.insert("auto_archive_duration".into(), json!(minutes));
    }
    // `handled`: the first message, when the thread's creation posted it.
    let (thread, handled) = if let Some(message) = message_id {
        if input.private || !tags.is_empty() {
            return Err(invalid(
                "a thread from a message is public and has no tags: leave out private and tags",
            ));
        }
        let path = format!("/channels/{}/messages/{message}/threads", target.id);
        let thread: Channel = fetch(transport, api.json(Method::Post, &path, &body))?;
        (thread, None)
    } else {
        let channel = match target.channel {
            Some(channel) => channel,
            None => lookup::channel(api, transport, &target.id)?,
        };
        let path = format!("/channels/{}/threads", target.id);
        if matches!(channel.kind, kind::FORUM | kind::MEDIA) {
            if input.private {
                return Err(invalid("a forum post is public: leave out private"));
            }
            if content.is_empty() {
                return Err(invalid(
                    "a forum post needs its first message: give content, embeds or files",
                ));
            }
            if !tags.is_empty() {
                body.insert(
                    "applied_tags".into(),
                    json!(tag_ids(&channel.available_tags, &tags)?),
                );
            }
            body.insert("message".into(), Value::Object(content.fields()));
            let post: Post = fetch(
                transport,
                content.request(api, Method::Post, &path, &Value::Object(body)),
            )?;
            (post.channel, Some(post.message.map(|message| message.id)))
        } else {
            if !tags.is_empty() {
                return Err(invalid("tags are for posts in a forum or media channel"));
            }
            let thread_kind = match (channel.kind, input.private) {
                (kind::ANNOUNCEMENT, false) => kind::ANNOUNCEMENT_THREAD,
                (kind::ANNOUNCEMENT, true) => {
                    return Err(invalid(
                        "a thread in an announcement channel cannot be private",
                    ));
                }
                (_, true) => kind::PRIVATE_THREAD,
                (_, false) => kind::PUBLIC_THREAD,
            };
            body.insert("type".into(), json!(thread_kind));
            let thread: Channel = fetch(transport, api.json(Method::Post, &path, &body))?;
            (thread, None)
        }
    };
    let first = match handled {
        Some(first) => first,
        None if !content.is_empty() => {
            Some(post(api, transport, &content, &thread.id, content.fields())?.id)
        }
        None => None,
    };
    let guild = thread.guild_id.or(target.guild_id);
    structured(&Created {
        url: guild.map(|guild| link(Some(&guild), &thread.id, None)),
        name: thread.name.unwrap_or(name),
        kind: kind_name(thread.kind),
        parent_id: thread.parent_id,
        message_id: first,
        id: thread.id,
    })
}

/// The thread's name, trimmed, of 1 to 100 characters.
fn thread_name(name: &str) -> Result<String, Failure> {
    let name = name.trim();
    let length = name.chars().count();
    if (1..=100).contains(&length) {
        Ok(name.to_owned())
    } else {
        Err(invalid("name must have 1 to 100 characters"))
    }
}

/// The archive duration, if given, when Discord takes it.
fn archive_minutes(minutes: Option<u32>) -> Result<Option<u32>, Failure> {
    match minutes {
        Some(minutes) if !ARCHIVE_MINUTES.contains(&minutes) => Err(invalid(
            "autoArchiveMinutes must be 60, 1440, 4320 or 10080",
        )),
        other => Ok(other),
    }
}

/// The ids of the forum's tags that `wanted` names, by id or name.
fn tag_ids(available: &[Tag], wanted: &[String]) -> Result<Vec<String>, Failure> {
    wanted
        .iter()
        .map(|tag| {
            let tag = tag.trim();
            let lower = tag.to_lowercase();
            available
                .iter()
                .find(|t| t.id == tag || t.name.to_lowercase() == lower)
                .map(|t| t.id.clone())
                .ok_or_else(|| {
                    let names: Vec<&str> = available.iter().map(|t| t.name.as_str()).collect();
                    not_found(format!(
                        "the forum has no tag {tag:?}; its tags: {}",
                        if names.is_empty() {
                            "none".to_owned()
                        } else {
                            names.join(", ")
                        }
                    ))
                })
        })
        .collect()
}

/// `editChannel`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct EditChannel {
    channel_id: Option<String>,
    channel: Option<String>,
    guild: Option<String>,
    name: Option<String>,
    topic: Option<String>,
    slowmode_seconds: Option<u32>,
    archived: Option<bool>,
    locked: Option<bool>,
    auto_archive_minutes: Option<u32>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChannelState {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    topic: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    archived: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

/// Changes a channel's name, topic or slowmode, or archives, locks or
/// reopens a thread.
pub fn edit_channel(
    api: &Api,
    transport: &mut impl Transport,
    input: &EditChannel,
) -> Result<ToolResponse, Failure> {
    let mut body = Map::new();
    if let Some(name) = &input.name {
        body.insert("name".into(), json!(thread_name(name)?));
    }
    if let Some(topic) = &input.topic {
        if topic.chars().count() > MAX_TOPIC {
            return Err(invalid(format!(
                "topic must have at most {MAX_TOPIC} characters"
            )));
        }
        body.insert("topic".into(), json!(topic));
    }
    if let Some(seconds) = input.slowmode_seconds {
        if seconds > MAX_SLOWMODE {
            return Err(invalid(format!(
                "slowmodeSeconds must be 0 to {MAX_SLOWMODE}"
            )));
        }
        body.insert("rate_limit_per_user".into(), json!(seconds));
    }
    if let Some(archived) = input.archived {
        body.insert("archived".into(), json!(archived));
    }
    if let Some(locked) = input.locked {
        body.insert("locked".into(), json!(locked));
    }
    if let Some(minutes) = archive_minutes(input.auto_archive_minutes)? {
        body.insert("auto_archive_duration".into(), json!(minutes));
    }
    if body.is_empty() {
        return Err(invalid(
            "give what to change: name, topic, slowmodeSeconds, archived, locked or autoArchiveMinutes",
        ));
    }
    let target = resolve_channel(
        api,
        transport,
        ChannelRef {
            id: input.channel_id.as_deref(),
            name: input.channel.as_deref(),
            guild: input.guild.as_deref(),
        },
    )?;
    let path = format!("/channels/{}", target.id);
    let channel: Channel = fetch(transport, api.json(Method::Patch, &path, &body))?;
    let metadata = channel.thread_metadata.unwrap_or_default();
    let thread = matches!(
        channel.kind,
        kind::ANNOUNCEMENT_THREAD | kind::PUBLIC_THREAD | kind::PRIVATE_THREAD
    );
    let guild = channel.guild_id.or(target.guild_id);
    structured(&ChannelState {
        url: guild.map(|guild| link(Some(&guild), &channel.id, None)),
        name: channel.name.unwrap_or_default(),
        kind: kind_name(channel.kind),
        topic: channel.topic,
        archived: thread.then_some(metadata.archived),
        locked: thread.then_some(metadata.locked),
        id: channel.id,
    })
}
