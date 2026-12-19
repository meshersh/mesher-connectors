// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listPosts`, `publishPost` and `managePost`: a Page's posts with their
//! engagement, new text, link and photo posts (now or scheduled), and
//! editing or deleting a post.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{Api, Time, Token, call, change, collect, graph_id, invalid, limit};

/// The posts `listPosts` returns unless a call says, and at most.
const DEFAULT_LIMIT: usize = 25;
const MAX_LIMIT: usize = 500;

/// The most photos one post carries through `publishPost`.
const MAX_PHOTOS: usize = 10;

/// The fields of a published post, with its comment and reaction totals
/// (field expansion: a summary, no items).
const POST_FIELDS: &str = "id,message,story,created_time,updated_time,permalink_url,full_picture,status_type,is_published,shares,comments.summary(true).limit(0),reactions.summary(true).limit(0)";

/// The fields of a scheduled post, which has no engagement yet.
const SCHEDULED_FIELDS: &str = "id,message,created_time,updated_time,permalink_url,full_picture,is_published,scheduled_publish_time";

/// Which of a Page's posts to list.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Which {
    /// The Page's own published posts.
    #[default]
    Published,
    /// Posts waiting for their publish time.
    Scheduled,
    /// The Page's feed: its posts and posts by others on it.
    Feed,
}

impl Which {
    fn edge(self) -> &'static str {
        match self {
            Self::Published => "published_posts",
            Self::Scheduled => "scheduled_posts",
            Self::Feed => "feed",
        }
    }

    fn fields(self) -> &'static str {
        match self {
            Self::Scheduled => SCHEDULED_FIELDS,
            Self::Published | Self::Feed => POST_FIELDS,
        }
    }
}

/// `listPosts`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListPosts {
    page_id: String,
    which: Option<Which>,
    limit: Option<usize>,
    after: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawPost {
    id: String,
    message: Option<String>,
    story: Option<String>,
    created_time: Option<String>,
    updated_time: Option<String>,
    permalink_url: Option<String>,
    full_picture: Option<String>,
    status_type: Option<String>,
    is_published: Option<bool>,
    scheduled_publish_time: Option<f64>,
    shares: Option<Count>,
    comments: Option<Edge>,
    reactions: Option<Edge>,
}

#[derive(Debug, Deserialize)]
struct Count {
    count: Option<u64>,
}

/// An edge read for its summary alone.
#[derive(Debug, Deserialize)]
struct Edge {
    summary: Option<Total>,
}

#[derive(Debug, Deserialize)]
struct Total {
    total_count: Option<u64>,
}

impl Edge {
    fn total(edge: Option<Self>) -> Option<u64> {
        edge?.summary?.total_count
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Post {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    story: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated_time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permalink_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    picture: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    r#type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    published: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    scheduled_publish_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comments: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reactions: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    shares: Option<u64>,
}

impl From<RawPost> for Post {
    fn from(post: RawPost) -> Self {
        Self {
            id: post.id,
            message: post.message,
            story: post.story,
            created_time: post.created_time,
            updated_time: post.updated_time,
            permalink_url: post.permalink_url,
            picture: post.full_picture,
            r#type: post.status_type,
            published: post.is_published,
            scheduled_publish_time: post.scheduled_publish_time.map(whole_seconds),
            comments: Edge::total(post.comments),
            reactions: Edge::total(post.reactions),
            shares: post.shares.and_then(|shares| shares.count),
        }
    }
}

/// Graph's float Unix time as whole seconds.
#[expect(
    clippy::cast_possible_truncation,
    reason = "Unix seconds are far inside i64; Graph sends whole numbers as floats"
)]
fn whole_seconds(seconds: f64) -> i64 {
    seconds as i64
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PostList {
    page_id: String,
    which: Which,
    count: usize,
    posts: Vec<Post>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// A Page's published posts, scheduled posts or whole feed, newest first,
/// with comment, reaction and share totals.
pub fn list_posts(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListPosts,
) -> Result<ToolResponse, Failure> {
    let limit = limit(input.limit, DEFAULT_LIMIT, MAX_LIMIT, "limit")?;
    let which = input.which.unwrap_or_default();
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let token = api.page_token(transport, &page_id)?;
    let path = format!("{page_id}/{}", which.edge());
    let (raw, next) =
        collect::<RawPost>(transport, limit, input.after.as_deref(), |size, after| {
            let query = vec![
                ("fields", Some(which.fields().to_owned())),
                ("limit", Some(size.to_string())),
                ("after", after),
            ];
            api.get(&path, query, &token)
        })?;
    let posts: Vec<Post> = raw.into_iter().map(Post::from).collect();
    structured(&PostList {
        page_id,
        which,
        count: posts.len(),
        posts,
        next,
    })
}

/// `publishPost`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PublishPost {
    page_id: String,
    message: Option<String>,
    link: Option<String>,
    photo_urls: Option<Vec<String>>,
    scheduled_time: Option<Time>,
}

/// What a new post, `publishPost` checked, is made of.
struct Draft {
    message: Option<String>,
    link: Option<String>,
    photos: Vec<String>,
    scheduled: Option<i64>,
}

impl PublishPost {
    fn draft(&self) -> Result<Draft, Failure> {
        let message = self
            .message
            .as_deref()
            .map(str::trim)
            .filter(|message| !message.is_empty())
            .map(str::to_owned);
        let link = self
            .link
            .as_deref()
            .map(|link| web_url(link, "link"))
            .transpose()?;
        let photos = self
            .photo_urls
            .iter()
            .flatten()
            .map(|url| web_url(url, "photoUrls"))
            .collect::<Result<Vec<_>, _>>()?;
        if photos.len() > MAX_PHOTOS {
            return Err(invalid(format!(
                "photoUrls: at most {MAX_PHOTOS} photos in one post"
            )));
        }
        if link.is_some() && !photos.is_empty() {
            return Err(invalid(
                "a post has a link or photos, not both: put the link in the message",
            ));
        }
        if message.is_none() && link.is_none() && photos.is_empty() {
            return Err(invalid("give a message, a link or photoUrls"));
        }
        let scheduled = self
            .scheduled_time
            .as_ref()
            .map(|time| time.seconds("scheduledTime"))
            .transpose()?;
        Ok(Draft {
            message,
            link,
            photos,
            scheduled,
        })
    }
}

/// `url` trimmed when it is an http(s) URL, else an error naming `field`.
fn web_url(url: &str, field: &str) -> Result<String, Failure> {
    let url = url.trim();
    let scheme_ok = url.starts_with("https://") || url.starts_with("http://");
    if scheme_ok && !url.contains(char::is_whitespace) {
        Ok(url.to_owned())
    } else {
        Err(invalid(format!(
            "{field} {url:?}: use a public http(s) URL Facebook can fetch"
        )))
    }
}

#[derive(Debug, Deserialize)]
struct Created {
    id: String,
    post_id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Published {
    page_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    post_id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    photo_ids: Vec<String>,
    scheduled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    scheduled_publish_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permalink_url: Option<String>,
}

/// Publishes a text, link or photo post on a Page now, or schedules it: one
/// photo goes up with its caption, several go up unpublished and then
/// become one post.
pub fn publish_post(
    api: &Api,
    transport: &mut impl Transport,
    input: &PublishPost,
) -> Result<ToolResponse, Failure> {
    let draft = input.draft()?;
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let token = api.page_token(transport, &page_id)?;
    let mut when = Vec::new();
    if let Some(at) = draft.scheduled {
        when.push(("published", "false".to_owned()));
        when.push(("scheduled_publish_time", at.to_string()));
    }
    let (post_id, photo_ids) = if let [url] = draft.photos.as_slice() {
        let mut form = vec![("url", url.clone())];
        form.extend(draft.message.clone().map(|message| ("caption", message)));
        form.extend(when);
        let path = format!("{page_id}/photos");
        let photo: Created = call(transport, api.post(&path, &form, &token))?;
        (photo.post_id, vec![photo.id])
    } else {
        let photo_ids = upload_photos(api, transport, &page_id, &draft, &token)?;
        let media: Vec<String> = photo_ids
            .iter()
            .map(|id| json!({ "media_fbid": id }).to_string())
            .collect();
        let keys: Vec<String> = (0..media.len())
            .map(|at| format!("attached_media[{at}]"))
            .collect();
        let mut form: Vec<(&str, String)> = Vec::new();
        form.extend(draft.message.clone().map(|message| ("message", message)));
        form.extend(draft.link.clone().map(|link| ("link", link)));
        form.extend(keys.iter().map(String::as_str).zip(media));
        if draft.scheduled.is_some() && !photo_ids.is_empty() {
            form.push(("unpublished_content_type", "SCHEDULED".to_owned()));
        }
        form.extend(when);
        let path = format!("{page_id}/feed");
        let post: Created = call(transport, api.post(&path, &form, &token))?;
        (Some(post.id), photo_ids)
    };
    structured(&Published {
        permalink_url: post_id
            .as_ref()
            .filter(|_| draft.scheduled.is_none())
            .map(|id| format!("https://www.facebook.com/{id}")),
        page_id,
        post_id,
        photo_ids,
        scheduled: draft.scheduled.is_some(),
        scheduled_publish_time: draft.scheduled,
    })
}

/// Uploads a post's photos unpublished (temporary when the post is
/// scheduled, as Graph asks), for one post to carry them: their ids.
fn upload_photos(
    api: &Api,
    transport: &mut impl Transport,
    page_id: &str,
    draft: &Draft,
    token: &Token,
) -> Result<Vec<String>, Failure> {
    let path = format!("{page_id}/photos");
    let mut ids = Vec::with_capacity(draft.photos.len());
    for url in &draft.photos {
        let mut form = vec![("url", url.clone()), ("published", "false".to_owned())];
        if draft.scheduled.is_some() {
            form.push(("temporary", "true".to_owned()));
        }
        let photo: Created = call(transport, api.post(&path, &form, token))?;
        ids.push(photo.id);
    }
    Ok(ids)
}

/// What `managePost` does to a post.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum PostAction {
    Edit,
    Delete,
}

/// `managePost`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ManagePost {
    page_id: String,
    post_id: String,
    action: PostAction,
    message: Option<String>,
    is_ai_generated: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Managed {
    page_id: String,
    post_id: String,
    action: PostAction,
    success: bool,
}

/// Edits a post's text or AI disclosure, or deletes it, with the Page's
/// token.
pub fn manage_post(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManagePost,
) -> Result<ToolResponse, Failure> {
    let post_id = graph_id(&input.post_id, "postId")?.to_owned();
    let mut form = Vec::new();
    form.extend(input.message.clone().map(|message| ("message", message)));
    form.extend(
        input
            .is_ai_generated
            .map(|flag| ("is_ai_generated", flag.to_string())),
    );
    match input.action {
        PostAction::Edit if form.is_empty() => {
            return Err(invalid("edit needs a message or isAiGenerated"));
        }
        PostAction::Delete if !form.is_empty() => {
            return Err(invalid("delete takes no message or isAiGenerated"));
        }
        PostAction::Edit | PostAction::Delete => {}
    }
    let page_id = graph_id(&input.page_id, "pageId")?.to_owned();
    let token = api.page_token(transport, &page_id)?;
    let request = match input.action {
        PostAction::Edit => api.post(&post_id, &form, &token),
        PostAction::Delete => api.delete(&post_id, &token),
    };
    change(transport, request)?;
    structured(&Managed {
        page_id,
        post_id,
        action: input.action,
        success: true,
    })
}
