// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `readMessages`, `sendMessage`, `editMessage`, `deleteMessage` and
//! `react`.

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{FileInput, Mention, Parts};
use crate::Api;
use crate::discord::{answer, fetch, id_number, invalid, is_snowflake, snowflake};
use crate::lookup::{ChannelRef, link, resolve_channel};

/// The most messages one page holds.
const PAGE: usize = 100;
/// The most messages `readMessages` reads in one call.
const MAX_READ: usize = 500;
/// The messages `readMessages` reads when the call names no limit.
const DEFAULT_READ: usize = 50;
/// The message flag that sends without push notifications.
const SUPPRESS_NOTIFICATIONS: u32 = 1 << 12;
/// The message type of a reply.
const REPLY: u16 = 19;

/// A user as a message names its author.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
pub struct User {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global_name: Option<String>,
    #[serde(default)]
    pub bot: bool,
}

/// A message as the API describes it.
#[derive(Debug, Deserialize)]
pub struct ApiMessage {
    pub id: String,
    #[serde(default)]
    author: User,
    #[serde(default)]
    content: String,
    #[serde(default)]
    timestamp: String,
    #[serde(default)]
    edited_timestamp: Option<String>,
    #[serde(rename = "type", default)]
    kind: u16,
    #[serde(default)]
    attachments: Vec<Attachment>,
    #[serde(default)]
    embeds: Vec<Embed>,
    #[serde(default)]
    reactions: Vec<ApiReaction>,
    #[serde(default)]
    message_reference: Option<Reference>,
    #[serde(default)]
    thread: Option<Thread>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase"))]
struct Attachment {
    filename: String,
    url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    content_type: Option<String>,
    #[serde(default)]
    size: u64,
}

#[derive(Debug, Deserialize, Serialize)]
struct Embed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiReaction {
    #[serde(default)]
    count: u64,
    #[serde(default)]
    me: bool,
    emoji: ApiEmoji,
}

#[derive(Debug, Deserialize)]
struct ApiEmoji {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Reference {
    #[serde(default)]
    message_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Thread {
    id: String,
}

/// A message, flattened for the agent.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: String,
    author: User,
    content: String,
    timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    edited: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_to: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    attachments: Vec<Attachment>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    embeds: Vec<Embed>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    reactions: Vec<Reaction>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thread_id: Option<String>,
}

#[derive(Debug, Serialize)]
struct Reaction {
    emoji: String,
    count: u64,
    me: bool,
}

impl From<ApiMessage> for Message {
    fn from(message: ApiMessage) -> Self {
        let reply_to = if message.kind == REPLY {
            message.message_reference.and_then(|r| r.message_id)
        } else {
            None
        };
        Self {
            id: message.id,
            author: message.author,
            content: message.content,
            timestamp: message.timestamp,
            edited: message.edited_timestamp,
            reply_to,
            attachments: message.attachments,
            embeds: message.embeds,
            reactions: message
                .reactions
                .into_iter()
                .map(|reaction| Reaction {
                    emoji: emoji_text(reaction.emoji),
                    count: reaction.count,
                    me: reaction.me,
                })
                .collect(),
            thread_id: message.thread.map(|thread| thread.id),
        }
    }
}

/// An emoji as `react` takes it: the character, or `name:id` for a custom
/// one.
fn emoji_text(emoji: ApiEmoji) -> String {
    let name = emoji.name.unwrap_or_default();
    match emoji.id {
        Some(id) => format!("{name}:{id}"),
        None => name,
    }
}

/// Whether a message from someone else came back without its text, as
/// Discord sends it to a bot without the Message Content intent.
fn looks_hidden(message: &ApiMessage) -> bool {
    !message.author.bot
        && matches!(message.kind, 0 | REPLY)
        && message.content.is_empty()
        && message.attachments.is_empty()
        && message.embeds.is_empty()
}

/// `readMessages`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReadMessages {
    channel_id: Option<String>,
    channel: Option<String>,
    guild: Option<String>,
    limit: Option<usize>,
    before: Option<String>,
    after: Option<String>,
    around: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    channel_id: String,
    messages: Vec<Message>,
    more: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    oldest_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    newest_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// A channel's messages, newest first: the latest, those before or after
/// a message (following pages up to `limit`), or those around one.
pub fn read_messages(
    api: &Api,
    transport: &mut impl Transport,
    input: &ReadMessages,
) -> Result<ToolResponse, Failure> {
    let limit = input.limit.unwrap_or(DEFAULT_READ);
    if !(1..=MAX_READ).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_READ}")));
    }
    let (key, given) = match (&input.before, &input.after, &input.around) {
        (None, None, None) => ("before", None),
        (Some(id), None, None) => ("before", Some(id)),
        (None, Some(id), None) => ("after", Some(id)),
        (None, None, Some(id)) => ("around", Some(id)),
        _ => return Err(invalid("give at most one of before, after and around")),
    };
    let mut cursor = match given {
        Some(id) => Some(snowflake(key, id.trim())?.to_owned()),
        None => None,
    };
    if key == "around" && limit > PAGE {
        return Err(invalid(format!("with around, limit must be 1 to {PAGE}")));
    }
    let target = resolve_channel(api, transport, channel_ref(input))?;
    let mut read: Vec<ApiMessage> = Vec::new();
    let mut more = false;
    loop {
        let page_limit = (limit - read.len()).min(PAGE);
        let path = with_query(
            &format!("/channels/{}/messages", target.id),
            [
                ("limit", Some(page_limit.to_string())),
                (key, cursor.take()),
            ],
        );
        let page: Vec<ApiMessage> = fetch(transport, api.get(&path))?;
        let full = page.len() == page_limit;
        let next = if key == "after" {
            page.iter().max_by_key(|m| id_number(&m.id))
        } else {
            page.iter().min_by_key(|m| id_number(&m.id))
        }
        .map(|m| m.id.clone());
        read.extend(page);
        if key == "around" || !full {
            break;
        }
        if read.len() >= limit {
            more = true;
            break;
        }
        cursor = next;
    }
    read.sort_by_key(|m| std::cmp::Reverse(id_number(&m.id)));
    let note = read.iter().any(looks_hidden).then(|| {
        "Some messages came back without their text: Discord sends a bot message text only with \
         the Message Content intent (Developer Portal > the application > Bot > Privileged \
         Gateway Intents), except in DMs and messages that mention the bot."
            .to_owned()
    });
    let messages: Vec<Message> = read.into_iter().map(Message::from).collect();
    structured(&Page {
        channel_id: target.id,
        oldest_id: messages.last().map(|m| m.id.clone()),
        newest_id: messages.first().map(|m| m.id.clone()),
        messages,
        more,
        note,
    })
}

fn channel_ref(input: &ReadMessages) -> ChannelRef<'_> {
    ChannelRef {
        id: input.channel_id.as_deref(),
        name: input.channel.as_deref(),
        guild: input.guild.as_deref(),
    }
}

/// `sendMessage`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SendMessage {
    channel_id: Option<String>,
    channel: Option<String>,
    guild: Option<String>,
    user_id: Option<String>,
    content: Option<String>,
    embeds: Option<Vec<Value>>,
    files: Option<Vec<FileInput>>,
    reply_to: Option<String>,
    mentions: Option<Vec<Mention>>,
    #[serde(default)]
    ping_reply: bool,
    #[serde(default)]
    silent: bool,
}

#[derive(Debug, Deserialize)]
struct DmChannel {
    id: String,
}

/// What a message that was sent is.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Sent {
    id: String,
    channel_id: String,
    timestamp: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

/// Sends a message to a channel, or to a user in a direct message, as a
/// reply when `replyTo` names one.
pub fn send_message(
    api: &Api,
    transport: &mut impl Transport,
    input: SendMessage,
) -> Result<ToolResponse, Failure> {
    let mut content = Parts::new(input.content, input.embeds, input.files, input.mentions)?;
    content.ping_reply = input.ping_reply;
    if content.is_empty() {
        return Err(invalid(
            "give content, embeds or files: the message is empty",
        ));
    }
    let reply_to = match &input.reply_to {
        Some(id) => Some(snowflake("replyTo", id.trim())?.to_owned()),
        None => None,
    };
    let (channel_id, url_guild) = if let Some(user) = &input.user_id {
        if input.channel_id.is_some() || input.channel.is_some() {
            return Err(invalid("give userId or a channel, not both"));
        }
        let user = snowflake("userId", user.trim())?;
        let request = api.json(
            Method::Post,
            "/users/@me/channels",
            &json!({ "recipient_id": user }),
        );
        let dm: DmChannel = fetch(transport, request)?;
        (dm.id, Some(None))
    } else {
        let target = resolve_channel(
            api,
            transport,
            ChannelRef {
                id: input.channel_id.as_deref(),
                name: input.channel.as_deref(),
                guild: input.guild.as_deref(),
            },
        )?;
        (target.id, target.guild_id.map(Some))
    };
    let mut body = content.fields();
    if let Some(id) = reply_to {
        body.insert(
            "message_reference".into(),
            json!({ "message_id": id, "fail_if_not_exists": true }),
        );
    }
    if input.silent {
        body.insert("flags".into(), json!(SUPPRESS_NOTIFICATIONS));
    }
    let sent = post(api, transport, &content, &channel_id, body)?;
    structured(&Sent {
        url: url_guild.map(|guild| link(guild.as_deref(), &channel_id, Some(&sent.id))),
        id: sent.id,
        channel_id,
        timestamp: sent.timestamp,
    })
}

/// Posts `content` to a channel, with `body` holding its fields and more.
pub fn post(
    api: &Api,
    transport: &mut impl Transport,
    content: &Parts,
    channel_id: &str,
    body: Map<String, Value>,
) -> Result<ApiMessage, Failure> {
    let path = format!("/channels/{channel_id}/messages");
    fetch(
        transport,
        content.request(api, Method::Post, &path, &Value::Object(body)),
    )
}

/// `editMessage`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct EditMessage {
    channel_id: String,
    message_id: String,
    content: Option<String>,
    embeds: Option<Vec<Value>>,
    mentions: Option<Vec<Mention>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EditedMessage {
    id: String,
    channel_id: String,
    content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    edited: Option<String>,
}

/// Replaces the text or embeds of a message the bot sent.
pub fn edit_message(
    api: &Api,
    transport: &mut impl Transport,
    input: &EditMessage,
) -> Result<ToolResponse, Failure> {
    let channel = snowflake("channelId", input.channel_id.trim())?;
    let message = snowflake("messageId", input.message_id.trim())?;
    if input.content.is_none() && input.embeds.is_none() {
        return Err(invalid("give content or embeds to change"));
    }
    let content = Parts::new(
        input.content.clone(),
        input.embeds.clone(),
        None,
        input.mentions.clone(),
    )?;
    let path = format!("/channels/{channel}/messages/{message}");
    let request = content.request(api, Method::Patch, &path, &Value::Object(content.fields()));
    let edited: ApiMessage = fetch(transport, request)?;
    structured(&EditedMessage {
        id: edited.id,
        channel_id: channel.to_owned(),
        content: edited.content,
        edited: edited.edited_timestamp,
    })
}

/// `deleteMessage`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DeleteMessage {
    channel_id: String,
    message_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Deleted {
    deleted: String,
    channel_id: String,
}

/// Deletes a message: the bot's own, or another's with Manage Messages.
pub fn delete_message(
    api: &Api,
    transport: &mut impl Transport,
    input: &DeleteMessage,
) -> Result<ToolResponse, Failure> {
    let channel = snowflake("channelId", input.channel_id.trim())?;
    let message = snowflake("messageId", input.message_id.trim())?;
    let path = format!("/channels/{channel}/messages/{message}");
    answer(transport, api.request(Method::Delete, &path))?;
    structured(&Deleted {
        deleted: message.to_owned(),
        channel_id: channel.to_owned(),
    })
}

/// `react`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct React {
    channel_id: String,
    message_id: String,
    emoji: String,
    #[serde(default)]
    remove: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReactionDone {
    channel_id: String,
    message_id: String,
    emoji: String,
    reacted: bool,
}

/// Adds the bot's reaction to a message, or removes it.
pub fn react(
    api: &Api,
    transport: &mut impl Transport,
    input: &React,
) -> Result<ToolResponse, Failure> {
    let channel = snowflake("channelId", input.channel_id.trim())?;
    let message = snowflake("messageId", input.message_id.trim())?;
    let emoji = emoji(&input.emoji)?;
    let path = format!(
        "/channels/{channel}/messages/{message}/reactions/{}/@me",
        encode(&emoji)
    );
    let method = if input.remove {
        Method::Delete
    } else {
        Method::Put
    };
    answer(transport, api.request(method, &path))?;
    structured(&ReactionDone {
        channel_id: channel.to_owned(),
        message_id: message.to_owned(),
        emoji,
        reacted: !input.remove,
    })
}

/// The emoji as the API takes it: a Unicode emoji as it is, a custom one
/// as `name:id` (also from `<:name:id>` or `<a:name:id>`).
fn emoji(text: &str) -> Result<String, Failure> {
    let text = text.trim();
    let text = text
        .strip_prefix('<')
        .and_then(|inner| inner.strip_suffix('>'))
        .map_or(text, |inner| {
            inner
                .strip_prefix("a:")
                .unwrap_or(inner)
                .trim_start_matches(':')
        });
    let refused = || {
        invalid(format!(
            "emoji must be the emoji itself (such as 👍) or name:id for a custom one, not {text:?}"
        ))
    };
    match text.split_once(':') {
        None if !text.is_empty() => Ok(text.to_owned()),
        Some((name, id)) if !name.is_empty() && is_snowflake(id) => Ok(format!("{name}:{id}")),
        _ => Err(refused()),
    }
}
