// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listComments` and `manageComment`: the comments on a post (or the
//! replies to a comment), or on a Page's newest posts at once, and replying
//! to, hiding, unhiding or deleting one.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use crate::{Api, List, PAGE_SIZE, Paging, Token, call, change, collect, graph_id, invalid, limit};

/// The comments `listComments` returns unless a call says, and at most.
const DEFAULT_LIMIT: usize = 50;
const MAX_LIMIT: usize = 500;

/// The newest posts `listComments` reads without an `objectId`, unless a
/// call says, and at most.
const DEFAULT_POSTS: usize = 5;
const MAX_POSTS: usize = 25;

/// The fields of a comment.
const COMMENT_FIELDS: &str = "id,message,created_time,from{id,name},like_count,comment_count,is_hidden,can_hide,can_remove,can_reply_privately,permalink_url,parent{id},attachment{type,url}";

/// The fields of a post `listComments` reads comments of.
const POST_FIELDS: &str = "id,message,created_time,permalink_url";

/// Which comments to read.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Filter {
    /// Comments and replies alike, as moderation wants them.
    #[default]
    Stream,
    /// Comments made on the object itself.
    Toplevel,
}

impl Filter {
    fn name(self) -> &'static str {
        match self {
            Self::Stream => "stream",
            Self::Toplevel => "toplevel",
        }
    }
}

/// The order comments come in.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Order {
    /// Newest first.
    #[default]
    ReverseChronological,
    /// Oldest first.
    Chronological,
}

impl Order {
    fn name(self) -> &'static str {
        match self {
            Self::ReverseChronological => "reverse_chronological",
            Self::Chronological => "chronological",
        }
    }
}

/// `listComments`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListComments {
    page_id: String,
    object_id: Option<String>,
    posts: Option<usize>,
    filter: Option<Filter>,
    order: Option<Order>,
    limit: Option<usize>,
    after: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawComment {
    id: String,
    #[serde(default)]
    message: String,
    created_time: Option<String>,
    from: Option<Author>,
    like_count: Option<u64>,
    comment_count: Option<u64>,
    is_hidden: Option<bool>,
    can_hide: Option<bool>,
    can_remove: Option<bool>,
    can_reply_privately: Option<bool>,
    permalink_url: Option<String>,
    parent: Option<Parent>,
    attachment: Option<Attachment>,
}

/// Who wrote a comment or a message: a person (by their Page-scoped id)
/// or a Page.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Author {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Parent {
    id: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct Attachment {
    #[serde(skip_serializing_if = "Option::is_none")]
    r#type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Comment {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    post_id: Option<String>,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<Author>,
    #[serde(skip_serializing_if = "Option::is_none")]
    likes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    replies: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_hide: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_remove: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_reply_privately: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    parent_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attachment: Option<Attachment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permalink_url: Option<String>,
}

impl Comment {
    fn new(comment: RawComment, post_id: Option<&str>) -> Self {
        Self {
            id: comment.id,
            post_id: post_id.map(str::to_owned),
            message: comment.message,
            created_time: comment.created_time,
            from: comment.from,
            likes: comment.like_count,
            replies: comment.comment_count,
            hidden: comment.is_hidden,
            can_hide: comment.can_hide,
            can_remove: comment.can_remove,
            can_reply_privately: comment.can_reply_privately,
            parent_id: comment.parent.map(|parent| parent.id),
            attachment: comment.attachment,
            permalink_url: comment.permalink_url,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawPost {
    id: String,
    message: Option<String>,
    created_time: Option<String>,
    permalink_url: Option<String>,
}

/// A post whose comments `listComments` read.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PostComments {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permalink_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_comments: Option<u64>,
    more_comments: bool,
}

/// One page of comments with the edge's summary.
#[derive(Debug, Deserialize)]
struct CommentsPage {
    #[serde(default)]
    data: Vec<RawComment>,
    paging: Option<Paging>,
    summary: Option<Summary>,
}

#[derive(Debug, Deserialize)]
struct Summary {
    total_count: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CommentList {
    page_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    object_id: Option<String>,
    filter: Filter,
    order: Order,
    count: usize,
    comments: Vec<Comment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    posts: Option<Vec<PostComments>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// The comments on one post or comment (following its cursor up to
/// `limit`), or, without `objectId`, on each of the Page's newest posts
/// (up to `limit` per post, one request each).
pub fn list_comments(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListComments,
) -> Result<ToolResponse, Failure> {
    let limit = limit(input.limit, DEFAULT_LIMIT, MAX_LIMIT, "limit")?;
    let filter = input.filter.unwrap_or_default();
    let order = input.order.unwrap_or_default();
    let object_id = input
        .object_id
        .as_deref()
        .map(|id| graph_id(id, "objectId").map(str::to_owned))
        .transpose()?;
    if object_id.is_some() && input.posts.is_some() {
        return Err(invalid(
            "posts reads the Page's newest posts: leave it out with objectId",
        ));
    }
    let posts = crate::limit(input.posts, DEFAULT_POSTS, MAX_POSTS, "posts")?;
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let token = api.page_token(transport, &page_id)?;
    let query = |size: usize, after: Option<String>| {
        vec![
            ("fields", Some(COMMENT_FIELDS.to_owned())),
            ("filter", Some(filter.name().to_owned())),
            ("order", Some(order.name().to_owned())),
            ("limit", Some(size.to_string())),
            ("after", after),
        ]
    };
    let mut list = CommentList {
        page_id,
        object_id,
        filter,
        order,
        count: 0,
        comments: Vec::new(),
        posts: None,
        next: None,
    };
    if let Some(object_id) = &list.object_id {
        let path = format!("{object_id}/comments");
        let (raw, next) =
            collect::<RawComment>(transport, limit, input.after.as_deref(), |size, after| {
                api.get(&path, query(size, after), &token)
            })?;
        list.comments = raw.into_iter().map(|c| Comment::new(c, None)).collect();
        list.next = next;
    } else {
        let read = newest_posts(api, transport, &list.page_id, posts, &token)?;
        let mut summaries = Vec::with_capacity(read.len());
        for post in read {
            let mut ask = query(limit.min(PAGE_SIZE), None);
            ask.push(("summary", Some("true".to_owned())));
            let path = format!("{}/comments", post.id);
            let page: CommentsPage = call(transport, api.get(&path, ask, &token))?;
            let summary = PostComments {
                more_comments: Paging::after(page.paging).is_some(),
                total_comments: page.summary.and_then(|summary| summary.total_count),
                id: post.id,
                message: post.message,
                created_time: post.created_time,
                permalink_url: post.permalink_url,
            };
            let at = Some(summary.id.as_str());
            list.comments
                .extend(page.data.into_iter().map(|c| Comment::new(c, at)));
            summaries.push(summary);
        }
        list.posts = Some(summaries);
    }
    list.count = list.comments.len();
    structured(&list)
}

/// The Page's `count` newest published posts.
fn newest_posts(
    api: &Api,
    transport: &mut impl Transport,
    page_id: &str,
    count: usize,
    token: &Token,
) -> Result<Vec<RawPost>, Failure> {
    let query = vec![
        ("fields", Some(POST_FIELDS.to_owned())),
        ("limit", Some(count.to_string())),
    ];
    let path = format!("{page_id}/published_posts");
    let posts: List<RawPost> = call(transport, api.get(&path, query, token))?;
    Ok(posts.data)
}

/// What `manageComment` does to a comment.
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
    page_id: String,
    comment_id: String,
    action: CommentAction,
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Created {
    id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Managed {
    page_id: String,
    comment_id: String,
    action: CommentAction,
    success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    reply_id: Option<String>,
}

/// Replies to a comment (or comments on a post) as the Page, or hides,
/// unhides or deletes a comment.
pub fn manage_comment(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageComment,
) -> Result<ToolResponse, Failure> {
    let comment_id = graph_id(&input.comment_id, "commentId")?.to_owned();
    let message = input
        .message
        .as_deref()
        .map(str::trim)
        .filter(|message| !message.is_empty());
    match (input.action, message) {
        (CommentAction::Reply, None) => return Err(invalid("reply needs a message")),
        (CommentAction::Hide | CommentAction::Unhide | CommentAction::Delete, Some(_)) => {
            return Err(invalid("only reply takes a message"));
        }
        _ => {}
    }
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let token = api.page_token(transport, &page_id)?;
    let mut reply_id = None;
    match input.action {
        CommentAction::Reply => {
            let form = [("message", message.unwrap_or_default().to_owned())];
            let path = format!("{comment_id}/comments");
            let reply: Created = call(transport, api.post(&path, &form, &token))?;
            reply_id = Some(reply.id);
        }
        CommentAction::Hide | CommentAction::Unhide => {
            let hidden = matches!(input.action, CommentAction::Hide);
            let form = [("is_hidden", hidden.to_string())];
            change(transport, api.post(&comment_id, &form, &token))?;
        }
        CommentAction::Delete => change(transport, api.delete(&comment_id, &token))?,
    }
    structured(&Managed {
        page_id,
        comment_id,
        action: input.action,
        success: true,
        reply_id,
    })
}
