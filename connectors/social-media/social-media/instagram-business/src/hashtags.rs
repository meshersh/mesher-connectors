// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `searchHashtag`: the top or most recent public posts tagged with a
//! hashtag, found by name (the hashtag's id comes from `ig_hashtag_search`
//! in the same call).

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use crate::accounts::account_id;
use crate::media::{Media, media_list};
use crate::{Api, Created, Data, call, collect, invalid, limit, tool_error};

/// The posts `searchHashtag` returns unless a call says, and at most.
const DEFAULT_LIMIT: usize = 25;
const MAX_LIMIT: usize = 200;

/// The fields hashtag media may be read with (`username` is refused).
const FIELDS: &str =
    "id,caption,media_type,media_url,permalink,timestamp,like_count,comments_count";

/// Which posts to read.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Sort {
    /// The most popular.
    #[default]
    Top,
    /// Posted in the last 24 hours.
    Recent,
}

/// `searchHashtag`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SearchHashtag {
    hashtag: String,
    account_id: Option<String>,
    sort: Option<Sort>,
    limit: Option<usize>,
    after: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    account_id: String,
    hashtag: String,
    hashtag_id: String,
    sort: Sort,
    count: usize,
    media: Vec<Media>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
}

/// A hashtag without its `#`: letters (of any script), digits and `_`,
/// at most 100; Instagram refuses emoji.
fn hashtag(value: &str) -> Result<String, Failure> {
    let tag = value.trim().trim_start_matches('#');
    let ok = (1..=100).contains(&tag.chars().count())
        && tag.chars().all(|c| c.is_alphanumeric() || c == '_');
    if ok {
        Ok(tag.to_owned())
    } else {
        Err(invalid(format!(
            "hashtag {value:?}: use letters, digits and _, such as stollen"
        )))
    }
}

/// The top or recent public posts with a hashtag.
pub fn search_hashtag(
    api: &Api,
    transport: &mut impl Transport,
    input: &SearchHashtag,
) -> Result<ToolResponse, Failure> {
    let tag = hashtag(&input.hashtag)?;
    let limit = limit(input.limit, DEFAULT_LIMIT, MAX_LIMIT, "limit")?;
    let sort = input.sort.unwrap_or_default();
    let account_id = account_id(api, transport, input.account_id.as_deref())?;
    let found: Data<Created> = call(
        transport,
        api.get(
            "ig_hashtag_search",
            vec![
                ("user_id", Some(account_id.clone())),
                ("q", Some(tag.clone())),
            ],
        ),
    )?;
    let Some(hashtag) = found.data.into_iter().next() else {
        return Err(tool_error(format!("Instagram found no hashtag #{tag}")));
    };
    let edge = match sort {
        Sort::Top => "top_media",
        Sort::Recent => "recent_media",
    };
    let path = format!("{}/{edge}", hashtag.id);
    let (values, next) = collect(transport, limit, input.after.as_deref(), &|size, after| {
        api.get(
            &path,
            vec![
                ("user_id", Some(account_id.clone())),
                ("fields", Some(FIELDS.to_owned())),
                ("limit", Some(size.to_string())),
                ("after", after),
            ],
        )
    })?;
    let media = media_list(values)?;
    structured(&Found {
        account_id,
        hashtag: tag,
        hashtag_id: hashtag.id,
        sort,
        count: media.len(),
        media,
        next,
    })
}
