// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listComments` and `manageComments`: comment threads on a video or
//! across a channel (also those held for review), one thread with all its
//! replies; and replying, commenting, editing, deleting and moderating.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    MAX_CHANGES, MAX_IDS, channel_id, checked, comment, failed, invalid, outcome, page_size,
    video_id,
};
use crate::wire::{Client, items, next_page};

/// The longest comment YouTube takes, in characters.
const MAX_TEXT: usize = 10_000;

/// A moderation status to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Published,
    HeldForReview,
    LikelySpam,
}

/// An order of threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Order {
    Time,
    Relevance,
}

/// `listComments`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListComments {
    video: Option<String>,
    thread: Option<String>,
    channel: Option<String>,
    status: Option<Status>,
    search: Option<String>,
    order: Option<Order>,
    limit: Option<u32>,
    page_token: Option<String>,
}

/// A thread as the tools give it: its top-level comment, then its
/// replies.
fn thread(item: &Value) -> Value {
    let mut out = Map::new();
    out.insert(
        "threadId".into(),
        item.get("id").cloned().unwrap_or_default(),
    );
    let top = item
        .pointer("/snippet/topLevelComment")
        .cloned()
        .unwrap_or_default();
    out.extend(comment(&top));
    for (name, pointer) in [
        ("videoId", "/snippet/videoId"),
        ("replyCount", "/snippet/totalReplyCount"),
        ("canReply", "/snippet/canReply"),
    ] {
        if let Some(value) = item.pointer(pointer) {
            out.insert(name.into(), value.clone());
        }
    }
    let replies: Vec<Value> = item
        .pointer("/replies/comments")
        .and_then(Value::as_array)
        .map_or_default(|replies| {
            replies
                .iter()
                .map(|reply| Value::Object(comment(reply)))
                .collect()
        });
    out.insert("replies".into(), Value::Array(replies));
    Value::Object(out)
}

/// One thread with a page of up to 100 of its replies (2 units), else a
/// page of threads on a video (1 unit) or across a channel, the user's
/// own by default (2 units).
pub fn list<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListComments,
) -> Result<ToolResponse, Failure> {
    let given = [
        input.video.is_some(),
        input.thread.is_some(),
        input.channel.is_some(),
    ];
    if given.iter().filter(|given| **given).count() > 1 {
        return Err(invalid("give one of video, thread and channel"));
    }
    let mut out = Map::new();
    if let Some(id) = &input.thread {
        if input.status.is_some() || input.search.is_some() || input.order.is_some() {
            return Err(invalid(
                "a thread is read whole: leave out status, search and order",
            ));
        }
        let size = page_size(input.limit, 100, 100)?;
        let found = client.read(
            "commentThreads",
            [
                ("part", Some("snippet".into())),
                ("id", Some(id.trim().to_owned())),
                ("textFormat", Some("plainText".into())),
            ],
        )?;
        let Some(top) = items(&found).first() else {
            return Err(invalid(format!("no comment thread {:?}", id.trim())));
        };
        let mut top = thread(top);
        let page = client.read(
            "comments",
            [
                ("part", Some("snippet".into())),
                ("parentId", Some(id.trim().to_owned())),
                ("maxResults", Some(size)),
                ("pageToken", input.page_token.clone()),
                ("textFormat", Some("plainText".into())),
            ],
        )?;
        top["replies"] = items(&page)
            .iter()
            .map(|reply| Value::Object(comment(reply)))
            .collect();
        out.insert("threads".into(), json!([top]));
        next_page(&mut out, &page);
    } else {
        if input.order == Some(Order::Relevance) && input.search.is_some() {
            return Err(invalid(
                "search lists threads by time: leave out order relevance",
            ));
        }
        let size = page_size(input.limit, 20, 100)?;
        let filter = match &input.video {
            Some(raw) => ("videoId", video_id(raw)?),
            None => (
                "allThreadsRelatedToChannelId",
                channel_id(client, input.channel.as_deref())?,
            ),
        };
        let status = input.status.map(|status| {
            match status {
                Status::Published => "published",
                Status::HeldForReview => "heldForReview",
                Status::LikelySpam => "likelySpam",
            }
            .to_owned()
        });
        let order = input.order.map(|order| {
            match order {
                Order::Time => "time",
                Order::Relevance => "relevance",
            }
            .to_owned()
        });
        let page = client.read(
            "commentThreads",
            [
                ("part", Some("snippet,replies".into())),
                (filter.0, Some(filter.1)),
                ("moderationStatus", status),
                ("searchTerms", input.search.clone()),
                ("order", order),
                ("maxResults", Some(size)),
                ("pageToken", input.page_token.clone()),
                ("textFormat", Some("plainText".into())),
            ],
        )?;
        out.insert("threads".into(), items(&page).iter().map(thread).collect());
        next_page(&mut out, &page);
    }
    out.insert("quotaUnits".into(), client.units.into());
    structured(&out)
}

/// One change to comments.
#[derive(Debug, Deserialize)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Action {
    /// Replies to a top-level comment.
    Reply { comment_id: String, text: String },
    /// Posts a top-level comment on a video.
    Comment { video: String, text: String },
    /// Changes the text of the user's own comment.
    Edit { comment_id: String, text: String },
    /// Deletes the user's own comment.
    Delete { comment_id: String },
    /// Makes held comments public.
    Publish { comment_ids: Vec<String> },
    /// Holds comments for review.
    Hold { comment_ids: Vec<String> },
    /// Hides comments, and with `ban_author` every later one by their
    /// authors.
    Reject {
        comment_ids: Vec<String>,
        #[serde(default)]
        ban_author: bool,
    },
}

/// `manageComments`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManageComments {
    actions: Vec<Action>,
}

/// Checks every action before anything is sent: the video id of each
/// `comment` action, in order.
fn check(actions: &[Action]) -> Result<Vec<String>, Failure> {
    if actions.is_empty() {
        return Err(invalid("nothing to do: give actions"));
    }
    if actions.len() > MAX_CHANGES {
        return Err(invalid(format!(
            "at most {MAX_CHANGES} actions a call: split the list"
        )));
    }
    let mut videos = Vec::new();
    for action in actions {
        match action {
            Action::Reply { text, .. } | Action::Edit { text, .. } => {
                checked("text", text, MAX_TEXT, false)?;
            }
            Action::Comment { video, text } => {
                videos.push(video_id(video)?);
                checked("text", text, MAX_TEXT, false)?;
            }
            Action::Delete { .. } => {}
            Action::Publish { comment_ids }
            | Action::Hold { comment_ids }
            | Action::Reject { comment_ids, .. } => {
                if comment_ids.is_empty() || comment_ids.len() > MAX_IDS {
                    return Err(invalid(format!("commentIds lists 1 to {MAX_IDS} comments")));
                }
            }
        }
    }
    Ok(videos)
}

/// Each action in turn (50 units each; a refused one is reported and the
/// rest go on).
pub fn manage<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ManageComments,
) -> Result<ToolResponse, Failure> {
    let mut videos = check(&input.actions)?.into_iter();
    let mut results = Vec::new();
    for action in &input.actions {
        let (name, target, answer) = match action {
            Action::Reply { comment_id, text } => {
                let body = json!({ "snippet": { "parentId": comment_id.trim(), "textOriginal": text.trim() } });
                let answer = client.write(
                    Method::Post,
                    "comments",
                    [("part", Some("snippet".into()))],
                    Some(&body),
                )?;
                ("reply", comment_id.trim().to_owned(), answer)
            }
            Action::Comment { text, .. } => {
                let video = videos.next().unwrap_or_default();
                let body = json!({ "snippet": {
                    "videoId": video,
                    "topLevelComment": { "snippet": { "textOriginal": text.trim() } },
                } });
                let answer = client.write(
                    Method::Post,
                    "commentThreads",
                    [("part", Some("snippet".into()))],
                    Some(&body),
                )?;
                let answer = answer.map(|created| {
                    created
                        .pointer("/snippet/topLevelComment")
                        .cloned()
                        .unwrap_or(created)
                });
                ("comment", video, answer)
            }
            Action::Edit { comment_id, text } => {
                let body =
                    json!({ "id": comment_id.trim(), "snippet": { "textOriginal": text.trim() } });
                let answer = client.write(
                    Method::Put,
                    "comments",
                    [("part", Some("snippet".into()))],
                    Some(&body),
                )?;
                ("edit", comment_id.trim().to_owned(), answer)
            }
            Action::Delete { comment_id } => {
                let answer = client.write(
                    Method::Delete,
                    "comments",
                    [("id", Some(comment_id.trim().to_owned()))],
                    None,
                )?;
                ("delete", comment_id.trim().to_owned(), answer)
            }
            Action::Publish { comment_ids } => {
                moderate(client, "publish", "published", comment_ids, false)?
            }
            Action::Hold { comment_ids } => {
                moderate(client, "hold", "heldForReview", comment_ids, false)?
            }
            Action::Reject {
                comment_ids,
                ban_author,
            } => moderate(client, "reject", "rejected", comment_ids, *ban_author)?,
        };
        let mut result = outcome(name, &target, &answer);
        if let Ok(created) = &answer
            && created.get("snippet").is_some()
        {
            result.insert("comment".into(), Value::Object(comment(created)));
        }
        results.push(result);
    }
    let failed = failed(&results);
    structured(&json!({ "results": results, "failed": failed, "quotaUnits": client.units }))
}

/// Sets the moderation status of `ids` in one request.
fn moderate<T: Transport>(
    client: &mut Client<'_, T>,
    name: &'static str,
    status: &str,
    ids: &[String],
    ban_author: bool,
) -> Result<(&'static str, String, Result<Value, String>), Failure> {
    let ids: Vec<&str> = ids.iter().map(|id| id.trim()).collect();
    let answer = client.write(
        Method::Post,
        "comments/setModerationStatus",
        [
            ("id", Some(ids.join(","))),
            ("moderationStatus", Some(status.to_owned())),
            ("banAuthor", ban_author.then(|| "true".to_owned())),
        ],
        None,
    )?;
    Ok((name, ids.join(","), answer))
}
