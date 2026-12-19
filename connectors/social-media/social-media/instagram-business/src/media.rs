// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listMedia` and `manageMedia`: an account's posts and reels, its live
//! stories or the media others tagged it in; turning comments on or off and
//! deleting media.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use crate::accounts::account_id;
use crate::{Api, Data, Time, change, collect, ig_id, invalid, items, limit, range};

/// The items `listMedia` returns unless a call says, and at most.
const DEFAULT_LIMIT: usize = 25;
const MAX_LIMIT: usize = 500;

/// The fields of the account's own posts and reels.
const OWN_FIELDS: &str = "id,caption,media_type,media_product_type,media_url,thumbnail_url,permalink,timestamp,like_count,comments_count,is_comment_enabled,children{id,media_type,media_url,thumbnail_url}";

/// The fields of the account's stories.
const STORY_FIELDS: &str =
    "id,caption,media_type,media_product_type,media_url,thumbnail_url,permalink,timestamp";

/// The fields of media others tagged the account in.
const TAGGED_FIELDS: &str = "id,caption,media_type,media_url,thumbnail_url,permalink,timestamp,like_count,comments_count,username";

/// A media object as Graph sends it.
#[derive(Debug, Deserialize)]
pub struct RawMedia {
    id: String,
    caption: Option<String>,
    media_type: Option<String>,
    media_product_type: Option<String>,
    media_url: Option<String>,
    thumbnail_url: Option<String>,
    permalink: Option<String>,
    timestamp: Option<String>,
    username: Option<String>,
    like_count: Option<u64>,
    comments_count: Option<u64>,
    view_count: Option<u64>,
    is_comment_enabled: Option<bool>,
    children: Option<Data<RawChild>>,
}

#[derive(Debug, Deserialize)]
struct RawChild {
    id: String,
    media_type: Option<String>,
    media_url: Option<String>,
    thumbnail_url: Option<String>,
}

/// An image or video of a carousel.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Child {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thumbnail_url: Option<String>,
}

/// A post, reel or story.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Media {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    caption: Option<String>,
    #[serde(rename = "mediaType", skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    product_type: Option<String>,
    #[serde(rename = "mediaUrl", skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thumbnail_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    permalink: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    timestamp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    likes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comments: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    views: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    comments_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<Child>,
}

impl From<RawMedia> for Media {
    fn from(raw: RawMedia) -> Self {
        Self {
            id: raw.id,
            caption: raw.caption,
            kind: raw.media_type,
            product_type: raw.media_product_type,
            url: raw.media_url,
            thumbnail_url: raw.thumbnail_url,
            permalink: raw.permalink,
            timestamp: raw.timestamp,
            username: raw.username,
            likes: raw.like_count,
            comments: raw.comments_count,
            views: raw.view_count,
            comments_enabled: raw.is_comment_enabled,
            children: raw
                .children
                .map_or_default(|children| children.data)
                .into_iter()
                .map(|child| Child {
                    id: child.id,
                    media_type: child.media_type,
                    media_url: child.media_url,
                    thumbnail_url: child.thumbnail_url,
                })
                .collect(),
        }
    }
}

/// The media of a list, read.
pub fn media_list(values: Vec<serde_json::Value>) -> Result<Vec<Media>, Failure> {
    Ok(items::<RawMedia>(values)?
        .into_iter()
        .map(Media::from)
        .collect())
}

/// Which media `listMedia` reads.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    /// Posts and reels, newest first.
    #[default]
    Media,
    /// Stories of the last 24 hours.
    Stories,
    /// Media others tagged the account in.
    Tagged,
}

/// `listMedia`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListMedia {
    account_id: Option<String>,
    source: Option<Source>,
    since: Option<Time>,
    until: Option<Time>,
    limit: Option<usize>,
    after: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaList {
    account_id: String,
    source: Source,
    count: usize,
    media: Vec<Media>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// An account's posts and reels, its stories, or the media it was tagged in.
pub fn list_media(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListMedia,
) -> Result<ToolResponse, Failure> {
    let limit = limit(input.limit, DEFAULT_LIMIT, MAX_LIMIT, "limit")?;
    let source = input.source.unwrap_or_default();
    let (since, until) = range(input.since.as_ref(), input.until.as_ref())?;
    if source != Source::Media && (since.is_some() || until.is_some()) {
        return Err(invalid(
            "since and until narrow source media only: leave them out for stories and tagged",
        ));
    }
    let account_id = account_id(api, transport, input.account_id.as_deref())?;
    let (edge, fields) = match source {
        Source::Media => ("media", OWN_FIELDS),
        Source::Stories => ("stories", STORY_FIELDS),
        Source::Tagged => ("tags", TAGGED_FIELDS),
    };
    let path = format!("{account_id}/{edge}");
    let (values, next) = collect(transport, limit, input.after.as_deref(), &|size, after| {
        api.get(
            &path,
            vec![
                ("fields", Some(fields.to_owned())),
                ("limit", Some(size.to_string())),
                ("since", since.map(|since| since.to_string())),
                ("until", until.map(|until| until.to_string())),
                ("after", after),
            ],
        )
    })?;
    let media = media_list(values)?;
    structured(&MediaList {
        account_id,
        source,
        count: media.len(),
        media,
        next,
    })
}

/// What `manageMedia` does.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
enum MediaAction {
    EnableComments,
    DisableComments,
    Delete,
}

/// `manageMedia`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ManageMedia {
    media_id: String,
    action: MediaAction,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Managed<'a> {
    media_id: &'a str,
    action: MediaAction,
    success: bool,
}

/// Turns comments on or off on a post or reel, or deletes media.
pub fn manage_media(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageMedia,
) -> Result<ToolResponse, Failure> {
    let media_id = ig_id(&input.media_id, "mediaId")?;
    let request = match input.action {
        MediaAction::EnableComments => api.post(media_id, &[("comment_enabled", "true".into())]),
        MediaAction::DisableComments => api.post(media_id, &[("comment_enabled", "false".into())]),
        MediaAction::Delete => api.delete(media_id),
    };
    change(transport, request)?;
    structured(&Managed {
        media_id,
        action: input.action,
        success: true,
    })
}
