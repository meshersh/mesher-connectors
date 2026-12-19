// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Live chat (Chat API, beta): the active or archived conversations, one
//! conversation with its messages, and answering, noting and archiving.
//! A chat's id is the person id of the visitor in it.

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    Client, Query, bounded, compact, invalid, items, next_offset, query, range, required, total,
};

/// `listChats`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListChats {
    site_token: Option<String>,
    archived: Option<bool>,
    from: Option<String>,
    to: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
}

/// The active (or archived) conversations, a page at a time.
pub(crate) fn list_chats(
    client: &mut Client<'_, impl Transport>,
    args: &ListChats,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let limit = bounded("limit", args.limit, 20, 1, 250)?;
    let offset = args.offset.unwrap_or(0);
    let mut params = range(args.from.as_deref(), args.to.as_deref(), today)?;
    params.push(("limit".to_owned(), format!("{offset},{limit}")));
    let archived = args.archived.unwrap_or(false);
    let path = if archived {
        "chat/v1/archivedChats"
    } else {
        "chat/v1/chats"
    };
    let site = client.site(args.site_token.as_deref())?;
    let body = client.get(path, Some(&site), &params)?;
    let chats: Vec<Value> = items(&body).into_iter().map(compact).collect();
    let total = total(&body);
    let next = next_offset(offset, limit, chats.len(), total);
    structured(&compact(json!({
        "siteToken": site,
        "archived": archived,
        "total": total,
        "count": chats.len(),
        "chats": chats,
        "nextOffset": next,
    })))
}

/// `getChat`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetChat {
    site_token: Option<String>,
    chat_id: String,
    messages: Option<u32>,
    events: Option<bool>,
}

/// A conversation with its latest messages (and events, such as who
/// joined).
pub(crate) fn get_chat(
    client: &mut Client<'_, impl Transport>,
    args: &GetChat,
) -> Result<ToolResponse, Failure> {
    let chat = required("chatId", &args.chat_id)?;
    let messages = bounded("messages", args.messages, 50, 1, 250)?;
    let site = client.site(args.site_token.as_deref())?;
    let base = format!("chat/v1/chats/{}", encode(&chat));
    let details = client.get(&base, Some(&site), &Query::new())?;
    let feed = if args.events == Some(true) {
        "feed"
    } else {
        "messages"
    };
    let list = client.get(
        &format!("{base}/{feed}"),
        Some(&site),
        &query([("limit", format!("0,{messages}"))]),
    )?;
    structured(&compact(json!({
        "siteToken": site,
        "chat": details,
        "messages": items(&list),
    })))
}

/// `replyToChat`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReplyToChat {
    site_token: Option<String>,
    chat_id: String,
    message: Option<String>,
    note: Option<String>,
    archive: Option<bool>,
}

/// Sends a message to the visitor as the key's owner, leaves a note for the
/// team, and archives or reopens the conversation, in that order.
pub(crate) fn reply_to_chat(
    client: &mut Client<'_, impl Transport>,
    args: &ReplyToChat,
) -> Result<ToolResponse, Failure> {
    let chat = required("chatId", &args.chat_id)?;
    let mut posts = Vec::new();
    for (key, text) in [("message", &args.message), ("note", &args.note)] {
        if let Some(text) = text {
            posts.push((key, required(key, text)?));
        }
    }
    if posts.is_empty() && args.archive.is_none() {
        return Err(invalid("give a message, a note or archive"));
    }
    let site = client.site(args.site_token.as_deref())?;
    let base = format!("chat/v1/chats/{}", encode(&chat));
    let mut out = Map::from_iter([
        ("siteToken".to_owned(), Value::String(site.clone())),
        ("chatId".to_owned(), Value::String(chat)),
    ]);
    for (key, content) in posts {
        let path = format!("{base}/{key}s");
        let body = json!({ "content": content });
        let answer = client.call(Method::Post, &path, Some(&site), &Query::new(), Some(&body))?;
        let sent = if answer.is_null() { body } else { answer };
        out.insert(key.to_owned(), sent);
    }
    if let Some(archive) = args.archive {
        let action = if archive { "archive" } else { "unarchive" };
        client.call(
            Method::Post,
            &format!("{base}/{action}"),
            Some(&site),
            &Query::new(),
            Some(&json!({})),
        )?;
        out.insert("archived".to_owned(), Value::Bool(archive));
    }
    structured(&compact(Value::Object(out)))
}
