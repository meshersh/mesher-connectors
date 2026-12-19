// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listComments` and `manageComment`: the comments (with their replies) on
//! one post or on an account's newest posts, and replying to, hiding,
//! unhiding or deleting one.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use crate::accounts::account_id;
use crate::{Api, Created, Data, Paging, call, change, collect, ig_id, invalid, items, limit};

/// The comments `listComments` returns per post unless a call says, and at
/// most for one post (paging) or for each of the newest posts (one page).
const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 500;
const MAX_PER_POST: usize = 50;

/// The newest posts `listComments` reads without a `mediaId`, unless a
/// call says, and at most.
const DEFAULT_POSTS: usize = 5;
const MAX_POSTS: usize = 25;

/// The longest comment Instagram takes, as a caption.
const MAX_MESSAGE: usize = 2200;

/// The fields of a comment, with its replies.
const COMMENT_FIELDS: &str = "id,text,timestamp,from{id,username},like_count,hidden,parent_id,replies{id,text,timestamp,from{id,username},like_count,hidden,parent_id}";

#[derive(Debug, Deserialize)]
struct RawComment {
    id: String,
    #[serde(default)]
    text: String,
    timestamp: Option<String>,
    from: Option<Author>,
    like_count: Option<u64>,
    hidden: Option<bool>,
    parent_id: Option<String>,
    replies: Option<Data<RawComment>>,
}

/// Who wrote a comment: their Instagram-scoped id and username.
#[derive(Debug, Deserialize, Serialize)]
struct Author {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_id: Option<String>,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    timestamp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<Author>,
    #[serde(skip_serializing_if = "Option::is_none")]
    likes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    replies: Vec<Comment>,
}

impl Comment {
    fn new(raw: RawComment, media_id: Option<&str>) -> Self {
        Self {
            id: raw.id,
            media_id: media_id.map(str::to_owned),
            text: raw.text,
            timestamp: raw.timestamp,
            from: raw.from,
            likes: raw.like_count,
            hidden: raw.hidden,
            parent_id: raw.parent_id,
            replies: raw
                .replies
                .map_or_default(|replies| replies.data)
                .into_iter()
                .map(|reply| Self::new(reply, None))
                .collect(),
        }
    }
}

/// `listComments`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListComments {
    media_id: Option<String>,
    account_id: Option<String>,
    posts: Option<usize>,
    limit: Option<usize>,
    after: Option<String>,
}

/// A post with the first page of its comments.
#[derive(Debug, Deserialize)]
struct RawPost {
    id: String,
    caption: Option<String>,
    permalink: Option<String>,
    timestamp: Option<String>,
    comments_count: Option<u64>,
    comments: Option<CommentsPage>,
}

#[derive(Debug, Deserialize)]
struct CommentsPage {
    #[serde(default)]
    data: Vec<RawComment>,
    paging: Option<Paging>,
}

/// A post whose comments `listComments` read.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PostComments {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    caption: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permalink: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    timestamp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_comments: Option<u64>,
    more_comments: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommentList {
    #[serde(skip_serializing_if = "Option::is_none")]
    account_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_id: Option<String>,
    count: usize,
    comments: Vec<Comment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media: Option<Vec<PostComments>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// The comments on one post (following its cursor up to `limit`), or,
/// without `mediaId`, on each of the account's newest posts (one request
/// for all of them).
pub fn list_comments(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListComments,
) -> Result<ToolResponse, Failure> {
    let Some(media_id) = input.media_id.as_deref() else {
        return newest_comments(api, transport, input);
    };
    if input.posts.is_some() {
        return Err(invalid(
            "posts reads the account's newest posts: leave it out with mediaId",
        ));
    }
    let media_id = ig_id(media_id, "mediaId")?;
    let limit = limit(input.limit, DEFAULT_LIMIT, MAX_LIMIT, "limit")?;
    let path = format!("{media_id}/comments");
    let (values, next) = collect(transport, limit, input.after.as_deref(), &|size, after| {
        api.get(
            &path,
            vec![
                ("fields", Some(COMMENT_FIELDS.to_owned())),
                ("limit", Some(size.to_string())),
                ("after", after),
            ],
        )
    })?;
    let comments: Vec<Comment> = items::<RawComment>(values)?
        .into_iter()
        .map(|comment| Comment::new(comment, Some(media_id)))
        .collect();
    structured(&CommentList {
        account_id: None,
        media_id: Some(media_id.to_owned()),
        count: comments.len(),
        comments,
        media: None,
        next,
    })
}

/// The comments on the account's `posts` newest posts.
fn newest_comments(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListComments,
) -> Result<ToolResponse, Failure> {
    if input.after.is_some() {
        return Err(invalid(
            "after reads on through one post's comments: pass its mediaId",
        ));
    }
    let posts = limit(input.posts, DEFAULT_POSTS, MAX_POSTS, "posts")?;
    let per_post = limit(input.limit, DEFAULT_LIMIT, MAX_PER_POST, "limit")?;
    let account_id = account_id(api, transport, input.account_id.as_deref())?;
    let fields = format!(
        "id,caption,permalink,timestamp,comments_count,comments.limit({per_post}){{{COMMENT_FIELDS}}}"
    );
    let found: Data<RawPost> = call(
        transport,
        api.get(
            &format!("{account_id}/media"),
            vec![("fields", Some(fields)), ("limit", Some(posts.to_string()))],
        ),
    )?;
    let mut comments = Vec::new();
    let mut media = Vec::new();
    for post in found.data {
        let page = post.comments.unwrap_or(CommentsPage {
            data: Vec::new(),
            paging: None,
        });
        comments.extend(
            page.data
                .into_iter()
                .map(|comment| Comment::new(comment, Some(&post.id))),
        );
        media.push(PostComments {
            id: post.id,
            caption: post.caption,
            permalink: post.permalink,
            timestamp: post.timestamp,
            total_comments: post.comments_count,
            more_comments: Paging::after(page.paging, false).is_some(),
        });
    }
    structured(&CommentList {
        account_id: Some(account_id),
        media_id: None,
        count: comments.len(),
        comments,
        media: Some(media),
        next: None,
    })
}

/// What `manageComment` does.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum CommentAction {
    Reply,
    Hide,
    Unhide,
    Delete,
}

/// `manageComment`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ManageComment {
    action: CommentAction,
    comment_id: Option<String>,
    media_id: Option<String>,
    message: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Managed {
    action: CommentAction,
    #[serde(skip_serializing_if = "Option::is_none")]
    comment_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_id: Option<String>,
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_id: Option<String>,
}

/// Replies to a comment or comments on a post, or hides, unhides or
/// deletes a comment.
pub fn manage_comment(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageComment,
) -> Result<ToolResponse, Failure> {
    let message = input
        .message
        .as_deref()
        .map(str::trim)
        .filter(|message| !message.is_empty());
    let comment_id = input
        .comment_id
        .as_deref()
        .map(|id| ig_id(id, "commentId"))
        .transpose()?;
    let media_id = input
        .media_id
        .as_deref()
        .map(|id| ig_id(id, "mediaId"))
        .transpose()?;
    if let CommentAction::Reply = input.action {
        return reply(api, transport, comment_id, media_id, message);
    }
    let (Some(comment_id), None, None) = (comment_id, media_id, message) else {
        return Err(invalid("hide, unhide and delete take a commentId alone"));
    };
    let request = match input.action {
        CommentAction::Hide => api.post(comment_id, &[("hide", "true".into())]),
        CommentAction::Unhide => api.post(comment_id, &[("hide", "false".into())]),
        CommentAction::Reply | CommentAction::Delete => api.delete(comment_id),
    };
    change(transport, request)?;
    structured(&Managed {
        action: input.action,
        comment_id: Some(comment_id.to_owned()),
        media_id: None,
        success: true,
        reply_id: None,
    })
}

/// Replies to comment `comment_id`, or comments on post `media_id`.
fn reply(
    api: &Api,
    transport: &mut impl Transport,
    comment_id: Option<&str>,
    media_id: Option<&str>,
    message: Option<&str>,
) -> Result<ToolResponse, Failure> {
    let Some(message) = message else {
        return Err(invalid("reply needs a message"));
    };
    if message.chars().count() > MAX_MESSAGE {
        return Err(invalid(format!(
            "message is too long: Instagram takes {MAX_MESSAGE} characters"
        )));
    }
    let path = match (comment_id, media_id) {
        (Some(comment_id), None) => format!("{comment_id}/replies"),
        (None, Some(media_id)) => format!("{media_id}/comments"),
        _ => {
            return Err(invalid(
                "reply takes a commentId (to answer a comment) or a mediaId (to comment on a post), not both",
            ));
        }
    };
    let created: Created = call(
        transport,
        api.post(&path, &[("message", message.to_owned())]),
    )?;
    structured(&Managed {
        action: CommentAction::Reply,
        comment_id: comment_id.map(str::to_owned),
        media_id: media_id.map(str::to_owned),
        success: true,
        reply_id: Some(created.id),
    })
}
