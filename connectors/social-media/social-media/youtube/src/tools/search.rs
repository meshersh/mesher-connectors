// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `search`: YouTube search for videos, channels or playlists (also the
//! user's own videos, private ones included), with each video's
//! statistics.

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Channel, channel, invalid, page_size, video, videos_by_id};
use crate::wire::{Client, items, next_page, pick, text, thumbnail};

/// What search finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Video,
    Channel,
    Playlist,
}

impl Kind {
    fn api_name(self) -> &'static str {
        match self {
            Self::Video => "video",
            Self::Channel => "channel",
            Self::Playlist => "playlist",
        }
    }
}

/// `search`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SearchYouTube {
    query: Option<String>,
    #[serde(rename = "type")]
    kind: Option<Kind>,
    #[serde(default)]
    mine: bool,
    channel: Option<String>,
    order: Option<String>,
    published_after: Option<String>,
    published_before: Option<String>,
    region_code: Option<String>,
    relevance_language: Option<String>,
    video_duration: Option<String>,
    event_type: Option<String>,
    safe_search: Option<String>,
    limit: Option<u32>,
    page_token: Option<String>,
}

/// `value` when it is one of `allowed`.
fn one_of(
    field: &str,
    value: Option<&String>,
    allowed: &[&str],
) -> Result<Option<String>, Failure> {
    match value {
        Some(value) if !allowed.contains(&value.as_str()) => {
            Err(invalid(format!("{field} is one of {}", allowed.join(", "))))
        }
        other => Ok(other.cloned()),
    }
}

/// An RFC 3339 time from a date or date-time (a date is its midnight
/// UTC).
fn moment(field: &str, value: Option<&String>) -> Result<Option<String>, Failure> {
    let Some(value) = value.map(|value| value.trim()) else {
        return Ok(None);
    };
    if value.len() < 10 || parse_time(value).is_none() {
        return Err(invalid(format!(
            "{field} {value:?} is not a date: give 2026-12-01 or 2026-12-01T09:00:00Z"
        )));
    }
    if value.len() == 10 {
        return Ok(Some(format!("{value}T00:00:00Z")));
    }
    Ok(Some(value.to_owned()))
}

/// A search result as the tools give it, its kind and id first.
fn result(item: &Value) -> Value {
    let kind = text(item, "/id/kind")
        .trim_start_matches("youtube#")
        .to_owned();
    let id = ["videoId", "channelId", "playlistId"]
        .iter()
        .map(|key| text(item, &format!("/id/{key}")))
        .find(|id| !id.is_empty())
        .unwrap_or_default();
    let mut out = Map::new();
    out.insert("kind".into(), json!(kind));
    out.insert("id".into(), json!(id));
    out.extend(pick(
        item,
        &[
            ("title", "/snippet/title"),
            ("description", "/snippet/description"),
            ("channelId", "/snippet/channelId"),
            ("channelTitle", "/snippet/channelTitle"),
            ("publishedAt", "/snippet/publishedAt"),
            ("liveBroadcastContent", "/snippet/liveBroadcastContent"),
        ],
    ));
    thumbnail(&mut out, item);
    let url = match kind.as_str() {
        "video" => format!("https://www.youtube.com/watch?v={id}"),
        "channel" => format!("https://www.youtube.com/channel/{id}"),
        _ => format!("https://www.youtube.com/playlist?list={id}"),
    };
    out.insert("url".into(), json!(url));
    Value::Object(out)
}

/// The duration, privacy and counts of each video in `results` (1 unit
/// per 50).
fn add_details<T: Transport>(
    client: &mut Client<'_, T>,
    results: &mut [Value],
) -> Result<(), Failure> {
    let ids: Vec<String> = results
        .iter()
        .filter(|found| found["kind"] == "video")
        .map(|found| found["id"].as_str().unwrap_or_default().to_owned())
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let details = videos_by_id(client, &ids, "contentDetails,statistics,status")?;
    for found in results {
        let Some(detail) = details.iter().find(|detail| detail["id"] == found["id"]) else {
            continue;
        };
        let detail = video(detail);
        for key in [
            "duration",
            "privacyStatus",
            "viewCount",
            "likeCount",
            "commentCount",
        ] {
            if let Some(value) = detail.get(key) {
                found[key] = value.clone();
            }
        }
    }
    Ok(())
}

/// One search call (from the 100 a day `search.list` has of its own),
/// then the statistics of the videos found (1 unit).
pub fn search<T: Transport>(
    client: &mut Client<'_, T>,
    input: &SearchYouTube,
) -> Result<ToolResponse, Failure> {
    let kind = input.kind.unwrap_or(Kind::Video);
    if input.mine && (kind != Kind::Video || input.channel.is_some()) {
        return Err(invalid(
            "mine searches your own videos: leave out channel and type",
        ));
    }
    let video_only = [&input.video_duration, &input.event_type]
        .iter()
        .any(|value| value.is_some());
    if video_only && kind != Kind::Video {
        return Err(invalid("videoDuration and eventType need type video"));
    }
    let channel_id = match input.channel.as_deref().map(channel).transpose()? {
        Some(Channel::Id(id)) => Some(id),
        Some(Channel::Handle(_)) => Some(super::channel_id(client, input.channel.as_deref())?),
        None => None,
    };
    let order = one_of(
        "order",
        input.order.as_ref(),
        &[
            "relevance",
            "date",
            "viewCount",
            "rating",
            "title",
            "videoCount",
        ],
    )?;
    let duration = one_of(
        "videoDuration",
        input.video_duration.as_ref(),
        &["any", "short", "medium", "long"],
    )?;
    let event = one_of(
        "eventType",
        input.event_type.as_ref(),
        &["live", "upcoming", "completed"],
    )?;
    let safe = one_of(
        "safeSearch",
        input.safe_search.as_ref(),
        &["none", "moderate", "strict"],
    )?;
    let after = moment("publishedAfter", input.published_after.as_ref())?;
    let before = moment("publishedBefore", input.published_before.as_ref())?;
    let size = page_size(input.limit, 10, 50)?;
    let searched_from = client.units;
    let page = client.read(
        "search",
        [
            ("part", Some("snippet".to_owned())),
            ("q", input.query.clone()),
            ("type", Some(kind.api_name().to_owned())),
            ("forMine", input.mine.then(|| "true".to_owned())),
            ("channelId", channel_id),
            ("order", order),
            ("publishedAfter", after),
            ("publishedBefore", before),
            ("regionCode", input.region_code.clone()),
            ("relevanceLanguage", input.relevance_language.clone()),
            ("videoDuration", duration),
            ("eventType", event),
            ("safeSearch", safe),
            ("maxResults", Some(size)),
            ("pageToken", input.page_token.clone()),
        ],
    )?;
    // search.list draws on its own bucket of calls, not on the units.
    client.units = searched_from;
    let mut results: Vec<Value> = items(&page).iter().map(result).collect();
    add_details(client, &mut results)?;
    let mut out = Map::new();
    out.insert("results".into(), Value::Array(results));
    if let Some(total) = page.pointer("/pageInfo/totalResults") {
        out.insert("totalResults".into(), total.clone());
    }
    next_page(&mut out, &page);
    out.insert("searchCalls".into(), json!(1));
    out.insert("quotaUnits".into(), client.units.into());
    structured(&out)
}
