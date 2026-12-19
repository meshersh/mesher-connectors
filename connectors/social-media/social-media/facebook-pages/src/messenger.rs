// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listConversations` and `sendMessage`: a Page's Messenger inbox with the
//! newest messages of each conversation, and a reply as the Page, to a
//! person or privately to a comment or a visitor post.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::comments::Author;
use crate::{Api, call, collect, graph_id, invalid, limit};

/// The conversations `listConversations` returns unless a call says, and
/// at most.
const DEFAULT_LIMIT: usize = 20;
const MAX_LIMIT: usize = 100;

/// The newest messages per conversation unless a call says, and at most:
/// Graph details only a conversation's 20 newest messages.
const DEFAULT_MESSAGES: usize = 5;
const MAX_MESSAGES: usize = 20;

/// The fields of a conversation, before its messages.
const CONVERSATION_FIELDS: &str =
    "id,updated_time,link,snippet,message_count,unread_count,can_reply,participants";

/// `listConversations`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListConversations {
    page_id: String,
    user_id: Option<String>,
    messages: Option<usize>,
    limit: Option<usize>,
    after: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawConversation {
    id: String,
    updated_time: Option<String>,
    link: Option<String>,
    snippet: Option<String>,
    message_count: Option<u64>,
    unread_count: Option<u64>,
    can_reply: Option<bool>,
    participants: Option<Items<Author>>,
    messages: Option<Items<RawMessage>>,
}

#[derive(Debug, Deserialize)]
#[serde(bound = "T: Deserialize<'de>")]
struct Items<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct RawMessage {
    id: String,
    #[serde(default)]
    message: String,
    created_time: Option<String>,
    from: Option<Author>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Message {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<Author>,
    from_page: bool,
    text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Conversation {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    customer: Option<Author>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    snippet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    message_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unread_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_reply: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    messages: Vec<Message>,
}

impl Conversation {
    fn new(raw: RawConversation, page_id: &str) -> Self {
        let customer = raw
            .participants
            .into_iter()
            .flat_map(|items| items.data)
            .find(|person| person.id != page_id);
        let messages = raw
            .messages
            .into_iter()
            .flat_map(|items| items.data)
            .map(|message| Message {
                from_page: message.from.as_ref().is_some_and(|from| from.id == page_id),
                id: message.id,
                created_time: message.created_time,
                from: message.from,
                text: message.message,
            })
            .collect();
        Self {
            id: raw.id,
            customer,
            updated_time: raw.updated_time,
            snippet: raw.snippet,
            message_count: raw.message_count,
            unread_count: raw.unread_count,
            can_reply: raw.can_reply,
            link: raw.link,
            messages,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConversationList {
    page_id: String,
    count: usize,
    conversations: Vec<Conversation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// The Page's Messenger conversations, most recently active first, each
/// with the person in it and their newest messages (one request a page of
/// conversations, through field expansion).
pub fn list_conversations(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListConversations,
) -> Result<ToolResponse, Failure> {
    let limit = limit(input.limit, DEFAULT_LIMIT, MAX_LIMIT, "limit")?;
    let messages = input.messages.unwrap_or(DEFAULT_MESSAGES);
    if messages > MAX_MESSAGES {
        return Err(invalid(format!("messages must be 0 to {MAX_MESSAGES}")));
    }
    let user_id = input
        .user_id
        .as_deref()
        .map(|id| graph_id(id, "userId").map(str::to_owned))
        .transpose()?;
    let fields = if messages > 0 {
        format!("{CONVERSATION_FIELDS},messages.limit({messages}){{id,message,created_time,from}}")
    } else {
        CONVERSATION_FIELDS.to_owned()
    };
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let token = api.page_token(transport, &page_id)?;
    let path = format!("{page_id}/conversations");
    let (raw, next) =
        collect::<RawConversation>(transport, limit, input.after.as_deref(), |size, after| {
            let query = vec![
                ("platform", Some("messenger".to_owned())),
                ("fields", Some(fields.clone())),
                ("user_id", user_id.clone()),
                ("limit", Some(size.to_string())),
                ("after", after),
            ];
            api.get(&path, query, &token)
        })?;
    let conversations: Vec<Conversation> = raw
        .into_iter()
        .map(|conversation| Conversation::new(conversation, &page_id))
        .collect();
    structured(&ConversationList {
        page_id,
        count: conversations.len(),
        conversations,
        next,
    })
}

/// `sendMessage`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SendMessage {
    page_id: String,
    recipient_id: Option<String>,
    comment_id: Option<String>,
    post_id: Option<String>,
    text: String,
    human_agent: Option<bool>,
}

impl SendMessage {
    /// The Send API's `recipient`: exactly one of a person, a comment or a
    /// post.
    fn recipient(&self) -> Result<Value, Failure> {
        let named = [
            ("id", self.recipient_id.as_deref(), "recipientId"),
            ("comment_id", self.comment_id.as_deref(), "commentId"),
            ("post_id", self.post_id.as_deref(), "postId"),
        ];
        let mut recipient = Map::new();
        for (key, value, field) in named {
            if let Some(value) = value {
                recipient.insert(key.to_owned(), graph_id(value, field)?.into());
            }
        }
        if recipient.len() == 1 {
            Ok(Value::Object(recipient))
        } else {
            Err(invalid(
                "name one recipient: recipientId (a person's id from listConversations), commentId or postId (a private reply)",
            ))
        }
    }
}

#[derive(Debug, Deserialize)]
struct Sent {
    recipient_id: Option<String>,
    message_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SentMessage {
    page_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    recipient_id: Option<String>,
    message_id: String,
    messaging_type: &'static str,
}

/// Sends a text message as the Page: a reply in a conversation (within 24
/// hours of the person's last message, or 7 days as a human agent), or a
/// private reply to a comment or a visitor post.
pub fn send_message(
    api: &Api,
    transport: &mut impl Transport,
    input: &SendMessage,
) -> Result<ToolResponse, Failure> {
    let recipient = input.recipient()?;
    let text = input.text.trim();
    if text.is_empty() {
        return Err(invalid("text is empty"));
    }
    let mut body = json!({ "recipient": recipient, "messaging_type": "RESPONSE" });
    if input.human_agent == Some(true) {
        body["messaging_type"] = "MESSAGE_TAG".into();
        body["tag"] = "HUMAN_AGENT".into();
    }
    body["message"] = json!({ "text": text });
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let token = api.page_token(transport, &page_id)?;
    let path = format!("{page_id}/messages");
    let sent: Sent = call(transport, api.post_json(&path, &body, &token))?;
    structured(&SentMessage {
        page_id,
        recipient_id: sent.recipient_id,
        message_id: sent.message_id,
        messaging_type: if input.human_agent == Some(true) {
            "MESSAGE_TAG"
        } else {
            "RESPONSE"
        },
    })
}
