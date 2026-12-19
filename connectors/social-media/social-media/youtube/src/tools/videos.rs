// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listVideos` and `updateVideo`: a channel's uploads, a playlist's
//! videos or videos by id, with their statistics; and editing a video's
//! title, description, tags, category, privacy and schedule.

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{
    checked, invalid, one_channel, page_size, playlist_id, video, video_id, video_ids, videos_by_id,
};
use crate::wire::{Client, items, next_page, text};

/// What `listVideos` reads of each video.
const LIST_PARTS: &str = "snippet,contentDetails,statistics,status";

/// `listVideos`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListVideos {
    #[serde(default)]
    videos: Vec<String>,
    channel: Option<String>,
    playlist: Option<String>,
    limit: Option<u32>,
    page_token: Option<String>,
}

/// Videos by id (1 unit per 50), else a playlist's (2 units), else a
/// channel's uploads, the user's own by default (3 units).
pub fn list<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListVideos,
) -> Result<ToolResponse, Failure> {
    let mut out = Map::new();
    if input.videos.is_empty() {
        from_playlist(client, input, &mut out)?;
    } else {
        if input.channel.is_some() || input.playlist.is_some() || input.page_token.is_some() {
            return Err(invalid(
                "videos lists videos by id: leave out channel, playlist and pageToken",
            ));
        }
        let ids = video_ids(&input.videos)?;
        let found = videos_by_id(client, &ids, LIST_PARTS)?;
        out.insert("videos".into(), found.iter().map(video).collect());
    }
    out.insert("quotaUnits".into(), client.units.into());
    structured(&out)
}

/// A page of a playlist's videos: the one named, else the uploads of the
/// channel named or of the user's own.
fn from_playlist<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListVideos,
    out: &mut Map<String, Value>,
) -> Result<(), Failure> {
    if input.channel.is_some() && input.playlist.is_some() {
        return Err(invalid("give channel or playlist, not both"));
    }
    let size = page_size(input.limit, 25, 50)?;
    let playlist = match &input.playlist {
        Some(raw) => playlist_id(raw)?,
        None => uploads(client, input.channel.as_deref())?,
    };
    let page = client.read(
        "playlistItems",
        [
            ("part", Some("contentDetails".to_owned())),
            ("playlistId", Some(playlist.clone())),
            ("maxResults", Some(size)),
            ("pageToken", input.page_token.clone()),
        ],
    )?;
    let ids: Vec<String> = items(&page)
        .iter()
        .map(|item| text(item, "/contentDetails/videoId").to_owned())
        .filter(|id| !id.is_empty())
        .collect();
    let found = videos_by_id(client, &ids, LIST_PARTS)?;
    out.insert("playlistId".into(), Value::String(playlist));
    out.insert("videos".into(), found.iter().map(video).collect());
    if let Some(total) = page.pointer("/pageInfo/totalResults") {
        out.insert("totalResults".into(), total.clone());
    }
    next_page(out, &page);
    Ok(())
}

/// The uploads playlist of the channel `raw` names, or the user's own.
fn uploads<T: Transport>(client: &mut Client<'_, T>, raw: Option<&str>) -> Result<String, Failure> {
    let found = one_channel(client, raw)?;
    let id = text(&found, "/contentDetails/relatedPlaylists/uploads");
    if id.is_empty() {
        return Err(invalid("this channel has no uploads playlist"));
    }
    Ok(id.to_owned())
}

/// A privacy status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Privacy {
    Public,
    Unlisted,
    Private,
}

impl Privacy {
    pub fn api_name(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Unlisted => "unlisted",
            Self::Private => "private",
        }
    }
}

/// A video license.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum License {
    Youtube,
    CreativeCommon,
}

/// `updateVideo`'s input: only the fields given change.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct UpdateVideo {
    video: String,
    title: Option<String>,
    description: Option<String>,
    tags: Option<Vec<String>>,
    category_id: Option<String>,
    default_language: Option<String>,
    privacy_status: Option<Privacy>,
    publish_at: Option<String>,
    made_for_kids: Option<bool>,
    embeddable: Option<bool>,
    public_stats_viewable: Option<bool>,
    license: Option<License>,
    contains_synthetic_media: Option<bool>,
}

/// The snippet fields `videos.update` clears or resets when left out.
const SNIPPET_KEPT: [&str; 6] = [
    "title",
    "description",
    "tags",
    "categoryId",
    "defaultLanguage",
    "defaultAudioLanguage",
];

/// The status fields `videos.update` resets when left out.
const STATUS_KEPT: [&str; 4] = [
    "privacyStatus",
    "license",
    "embeddable",
    "publicStatsViewable",
];

/// The changes `input` asks for, checked: `(part, field, value)`.
fn changes(input: &UpdateVideo) -> Result<Vec<(&'static str, &'static str, Value)>, Failure> {
    let mut changes = Vec::new();
    if let Some(title) = &input.title {
        let title = checked("title", title, 100, true)?;
        changes.push(("snippet", "title", json!(title)));
    }
    if let Some(description) = &input.description {
        let description = checked("description", description, 5000, true)?;
        changes.push(("snippet", "description", json!(description)));
    }
    if let Some(tags) = &input.tags {
        let tags: Vec<&str> = tags
            .iter()
            .map(|tag| tag.trim())
            .filter(|tag| !tag.is_empty())
            .collect();
        // A tag with a space counts with the quotes YouTube adds around it.
        let length: usize = tags
            .iter()
            .map(|tag| tag.chars().count() + if tag.contains(' ') { 2 } else { 0 })
            .sum::<usize>()
            + tags.len().saturating_sub(1);
        if length > 500 {
            return Err(invalid(format!(
                "tags add up to {length} characters: at most 500"
            )));
        }
        changes.push(("snippet", "tags", json!(tags)));
    }
    for (field, value) in [
        ("categoryId", &input.category_id),
        ("defaultLanguage", &input.default_language),
    ] {
        if let Some(value) = value {
            changes.push(("snippet", field, json!(value.trim())));
        }
    }
    if let Some(privacy) = input.privacy_status {
        changes.push(("status", "privacyStatus", json!(privacy.api_name())));
    }
    if let Some(at) = &input.publish_at {
        if parse_time(at.trim()).is_none() || at.trim().len() <= 10 {
            return Err(invalid(format!(
                "publishAt {at:?} is not a date-time: give one such as 2026-12-24T09:00:00Z"
            )));
        }
        if input
            .privacy_status
            .is_some_and(|privacy| privacy != Privacy::Private)
        {
            return Err(invalid(
                "a scheduled video stays private until publishAt: leave privacyStatus out or set it to private",
            ));
        }
        changes.push(("status", "publishAt", json!(at.trim())));
        if input.privacy_status.is_none() {
            changes.push(("status", "privacyStatus", json!("private")));
        }
    }
    for (field, value) in [
        ("selfDeclaredMadeForKids", input.made_for_kids),
        ("embeddable", input.embeddable),
        ("publicStatsViewable", input.public_stats_viewable),
        ("containsSyntheticMedia", input.contains_synthetic_media),
    ] {
        if let Some(value) = value {
            changes.push(("status", field, json!(value)));
        }
    }
    if let Some(license) = input.license {
        let name = match license {
            License::Youtube => "youtube",
            License::CreativeCommon => "creativeCommon",
        };
        changes.push(("status", "license", json!(name)));
    }
    if changes.is_empty() {
        return Err(invalid("nothing to change: give a field to set"));
    }
    Ok(changes)
}

/// The video as it is (1 unit), then the parts that change, written whole
/// so nothing left out is cleared (50 units).
pub fn update<T: Transport>(
    client: &mut Client<'_, T>,
    input: &UpdateVideo,
) -> Result<ToolResponse, Failure> {
    let id = video_id(&input.video)?;
    let changes = changes(input)?;
    let found = client.read(
        "videos",
        [
            ("part", Some("snippet,status".to_owned())),
            ("id", Some(id.clone())),
        ],
    )?;
    let Some(current) = items(&found).first() else {
        return Err(invalid(format!(
            "no video {id} on YouTube that this account can see"
        )));
    };
    let mut body = Map::new();
    body.insert("id".into(), Value::String(id.clone()));
    let mut parts = Vec::new();
    for (part, kept) in [("snippet", &SNIPPET_KEPT[..]), ("status", &STATUS_KEPT[..])] {
        if !changes.iter().any(|(changed, _, _)| *changed == part) {
            continue;
        }
        let mut fields = Map::new();
        for field in kept {
            if let Some(value) = current.pointer(&format!("/{part}/{field}")) {
                fields.insert((*field).to_owned(), value.clone());
            }
        }
        let scheduled = current.pointer("/status/publishAt").cloned();
        let goes_out = changes
            .iter()
            .any(|(_, field, value)| *field == "privacyStatus" && value != "private");
        if let Some(at) = scheduled.filter(|_| part == "status" && !goes_out) {
            fields.insert("publishAt".into(), at);
        }
        for (_, field, value) in changes.iter().filter(|(changed, _, _)| *changed == part) {
            fields.insert((*field).to_owned(), value.clone());
        }
        body.insert(part.into(), Value::Object(fields));
        parts.push(part);
    }
    let answer = client.write(
        Method::Put,
        "videos",
        [("part", Some(parts.join(",")))],
        Some(&Value::Object(body)),
    )?;
    let updated = answer.map_err(|error| Failure::Api(ToolResponse::error(error)))?;
    let fields: Vec<&str> = changes.iter().map(|(_, field, _)| *field).collect();
    structured(&json!({
        "video": video(&updated),
        "changed": fields,
        "quotaUnits": client.units,
    }))
}
