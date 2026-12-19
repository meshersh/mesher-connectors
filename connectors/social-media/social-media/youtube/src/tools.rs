// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::{Failure, Transport};
use mesher_sdk::ConnectorError;
use serde_json::{Map, Value};

use crate::wire::{Client, counts, items, pick, text, thumbnail};

pub mod analytics;
pub mod channels;
pub mod comments;
pub mod playlists;
pub mod search;
pub mod videos;

/// The most ids one request takes (`videos.list`, `channels.list`,
/// moderation).
pub const MAX_IDS: usize = 50;

/// The most changes one call makes.
pub const MAX_CHANGES: usize = 20;

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// Whether `text` is made only of the characters YouTube ids use.
fn is_id(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(is_id_byte)
}

/// Whether `text` is shaped like a video id (11 characters).
pub fn looks_like_video(text: &str) -> bool {
    text.len() == 11 && is_id(text)
}

/// The value of the query parameter `key` in `url`.
fn query_value<'a>(url: &'a str, key: &str) -> Option<&'a str> {
    let (_, query) = url.split_once('?')?;
    query
        .split(['&', '#'])
        .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
}

/// A video id from an id or a YouTube link (`watch?v=`, `youtu.be/`,
/// `/shorts/`, `/live/`, `/embed/`).
pub fn video_id(raw: &str) -> Result<String, Failure> {
    let value = raw.trim();
    let id = query_value(value, "v").unwrap_or_else(|| {
        let path = value.split(['?', '#']).next().unwrap_or_default();
        ["youtu.be/", "/shorts/", "/live/", "/embed/"]
            .iter()
            .find_map(|marker| path.split_once(marker).map(|(_, rest)| rest))
            .map_or(value, |rest| rest.trim_end_matches('/'))
    });
    if looks_like_video(id) {
        return Ok(id.to_owned());
    }
    Err(invalid(format!(
        "{raw:?} is not a video: give its 11-character id (dQw4w9WgXcQ) or its link"
    )))
}

/// Video ids from ids or links, at most [`MAX_IDS`].
pub fn video_ids(raw: &[String]) -> Result<Vec<String>, Failure> {
    if raw.len() > MAX_IDS {
        return Err(invalid(format!("at most {MAX_IDS} videos a call")));
    }
    raw.iter().map(|id| video_id(id)).collect()
}

/// A playlist id from an id or a link with `list=`.
pub fn playlist_id(raw: &str) -> Result<String, Failure> {
    let value = raw.trim();
    let id = query_value(value, "list").unwrap_or(value);
    if id.len() >= 2 && is_id(id) {
        return Ok(id.to_owned());
    }
    Err(invalid(format!(
        "{raw:?} is not a playlist: give its id (PL…) or its link"
    )))
}

/// A channel as a call names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Channel {
    /// A channel id (`UC…`).
    Id(String),
    /// A handle, without its `@`.
    Handle(String),
}

/// A channel from its id (`UC…`), its handle (`@name`) or a link to
/// either (`youtube.com/channel/UC…`, `youtube.com/@name`).
pub fn channel(raw: &str) -> Result<Channel, Failure> {
    let value = raw.trim();
    let path = value.split(['?', '#']).next().unwrap_or_default();
    for segment in path.split('/') {
        if let Some(handle) = segment.strip_prefix('@')
            && !handle.is_empty()
            && handle.bytes().all(|b| is_id_byte(b) || b == b'.')
        {
            return Ok(Channel::Handle(handle.to_owned()));
        }
        if segment.len() == 24 && segment.starts_with("UC") && is_id(segment) {
            return Ok(Channel::Id(segment.to_owned()));
        }
    }
    Err(invalid(format!(
        "{raw:?} is not a channel: give its id (UC…), its @handle or its link"
    )))
}

fn is_id_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

/// The channels a `channels.list` call for `channel` answers (the
/// user's own when `None`): 1 unit.
pub fn channels<T: Transport>(
    client: &mut Client<'_, T>,
    channel: Option<&Channel>,
) -> Result<Vec<Value>, Failure> {
    let (key, value) = match channel {
        None => ("mine", "true".to_owned()),
        Some(Channel::Id(id)) => ("id", id.clone()),
        Some(Channel::Handle(handle)) => ("forHandle", handle.clone()),
    };
    let answer = client.read(
        "channels",
        [
            (
                "part",
                Some("snippet,statistics,contentDetails,status".into()),
            ),
            (key, Some(value)),
        ],
    )?;
    Ok(items(&answer).to_vec())
}

/// The one channel `raw` names, or the user's own when `None`: its
/// `channels.list` item.
pub fn one_channel<T: Transport>(
    client: &mut Client<'_, T>,
    raw: Option<&str>,
) -> Result<Value, Failure> {
    let wanted = raw.map(channel).transpose()?;
    let mut found = channels(client, wanted.as_ref())?;
    if found.is_empty() {
        return Err(invalid(match raw {
            Some(raw) => format!("no YouTube channel {raw:?}"),
            None => "this Google account has no YouTube channel: create one on youtube.com, or sign in with the account that owns it".to_owned(),
        }));
    }
    Ok(found.swap_remove(0))
}

/// The id of the channel `raw` names (an id is used as it is), or the
/// user's own.
pub fn channel_id<T: Transport>(
    client: &mut Client<'_, T>,
    raw: Option<&str>,
) -> Result<String, Failure> {
    if let Some(Channel::Id(id)) = raw.map(channel).transpose()? {
        return Ok(id);
    }
    let found = one_channel(client, raw)?;
    Ok(text(&found, "/id").to_owned())
}

/// The `videos.list` items for `ids`, 50 to a request (1 unit each), in
/// the order of `ids`; `part` names what they hold.
pub fn videos_by_id<T: Transport>(
    client: &mut Client<'_, T>,
    ids: &[String],
    part: &str,
) -> Result<Vec<Value>, Failure> {
    let mut found = Vec::new();
    for chunk in ids.chunks(MAX_IDS) {
        let answer = client.read(
            "videos",
            [
                ("part", Some(part.to_owned())),
                ("id", Some(chunk.join(","))),
            ],
        )?;
        found.extend(items(&answer).iter().cloned());
    }
    Ok(found)
}

/// A video as the tools give it: counts as numbers, its link and its
/// largest thumbnail.
pub fn video(item: &Value) -> Value {
    let mut out = pick(
        item,
        &[
            ("id", "/id"),
            ("title", "/snippet/title"),
            ("description", "/snippet/description"),
            ("publishedAt", "/snippet/publishedAt"),
            ("channelId", "/snippet/channelId"),
            ("channelTitle", "/snippet/channelTitle"),
            ("tags", "/snippet/tags"),
            ("categoryId", "/snippet/categoryId"),
            ("defaultLanguage", "/snippet/defaultLanguage"),
            ("liveBroadcastContent", "/snippet/liveBroadcastContent"),
            ("duration", "/contentDetails/duration"),
            ("definition", "/contentDetails/definition"),
            ("caption", "/contentDetails/caption"),
            ("privacyStatus", "/status/privacyStatus"),
            ("publishAt", "/status/publishAt"),
            ("uploadStatus", "/status/uploadStatus"),
            ("madeForKids", "/status/madeForKids"),
            ("embeddable", "/status/embeddable"),
            ("license", "/status/license"),
        ],
    );
    counts(
        &mut out,
        item,
        &[
            ("viewCount", "/statistics/viewCount"),
            ("likeCount", "/statistics/likeCount"),
            ("commentCount", "/statistics/commentCount"),
        ],
    );
    thumbnail(&mut out, item);
    link(&mut out, "https://www.youtube.com/watch?v=");
    Value::Object(out)
}

/// A channel as the tools give it.
pub fn channel_out(item: &Value) -> Value {
    let mut out = pick(
        item,
        &[
            ("id", "/id"),
            ("title", "/snippet/title"),
            ("handle", "/snippet/customUrl"),
            ("description", "/snippet/description"),
            ("country", "/snippet/country"),
            ("publishedAt", "/snippet/publishedAt"),
            ("hiddenSubscriberCount", "/statistics/hiddenSubscriberCount"),
            (
                "uploadsPlaylistId",
                "/contentDetails/relatedPlaylists/uploads",
            ),
            ("privacyStatus", "/status/privacyStatus"),
            ("madeForKids", "/status/madeForKids"),
        ],
    );
    counts(
        &mut out,
        item,
        &[
            ("subscriberCount", "/statistics/subscriberCount"),
            ("viewCount", "/statistics/viewCount"),
            ("videoCount", "/statistics/videoCount"),
        ],
    );
    thumbnail(&mut out, item);
    link(&mut out, "https://www.youtube.com/channel/");
    Value::Object(out)
}

/// A playlist as the tools give it.
pub fn playlist(item: &Value) -> Value {
    let mut out = pick(
        item,
        &[
            ("id", "/id"),
            ("title", "/snippet/title"),
            ("description", "/snippet/description"),
            ("publishedAt", "/snippet/publishedAt"),
            ("channelId", "/snippet/channelId"),
            ("channelTitle", "/snippet/channelTitle"),
            ("privacyStatus", "/status/privacyStatus"),
            ("itemCount", "/contentDetails/itemCount"),
        ],
    );
    thumbnail(&mut out, item);
    link(&mut out, "https://www.youtube.com/playlist?list=");
    Value::Object(out)
}

/// A playlist item as the tools give it.
pub fn playlist_item(item: &Value) -> Value {
    let mut out = pick(
        item,
        &[
            ("itemId", "/id"),
            ("videoId", "/snippet/resourceId/videoId"),
            ("title", "/snippet/title"),
            ("position", "/snippet/position"),
            ("addedAt", "/snippet/publishedAt"),
            ("videoOwnerChannelId", "/snippet/videoOwnerChannelId"),
            ("videoOwnerChannelTitle", "/snippet/videoOwnerChannelTitle"),
            ("videoPublishedAt", "/contentDetails/videoPublishedAt"),
            ("note", "/contentDetails/note"),
            ("privacyStatus", "/status/privacyStatus"),
        ],
    );
    thumbnail(&mut out, item);
    Value::Object(out)
}

/// A comment as the tools give it.
pub fn comment(item: &Value) -> Map<String, Value> {
    pick(
        item,
        &[
            ("commentId", "/id"),
            ("author", "/snippet/authorDisplayName"),
            ("authorChannelId", "/snippet/authorChannelId/value"),
            ("text", "/snippet/textDisplay"),
            ("likeCount", "/snippet/likeCount"),
            ("publishedAt", "/snippet/publishedAt"),
            ("updatedAt", "/snippet/updatedAt"),
            ("moderationStatus", "/snippet/moderationStatus"),
            ("parentId", "/snippet/parentId"),
            ("videoId", "/snippet/videoId"),
        ],
    )
}

/// `out` with a `url` of `prefix` and its id.
fn link(out: &mut Map<String, Value>, prefix: &str) {
    if let Some(id) = out.get("id").and_then(Value::as_str) {
        let url = format!("{prefix}{id}");
        out.insert("url".into(), Value::String(url));
    }
}

/// One change's result: `target` names what changed, `action` what was
/// done to it, `ok` whether it was, and `error` what a refusal said.
pub fn outcome(action: &str, target: &str, answer: &Result<Value, String>) -> Map<String, Value> {
    let mut result = Map::new();
    result.insert("action".into(), Value::String(action.into()));
    result.insert("target".into(), Value::String(target.into()));
    result.insert("ok".into(), Value::Bool(answer.is_ok()));
    if let Err(error) = answer {
        result.insert("error".into(), Value::String(error.clone()));
    }
    result
}

/// How many of `results` failed.
pub fn failed(results: &[Map<String, Value>]) -> usize {
    results
        .iter()
        .filter(|result| result["ok"] == false)
        .count()
}

/// A page size within `1..=max`, `default` when not given.
pub fn page_size(limit: Option<u32>, default: u32, max: u32) -> Result<String, Failure> {
    let size = limit.unwrap_or(default);
    if size == 0 || size > max {
        return Err(invalid(format!("limit is 1 to {max}")));
    }
    Ok(size.to_string())
}

/// `text` trimmed, refused when empty or longer than `max` characters, or
/// (`angle`) holding `<` or `>`, as YouTube refuses in titles and
/// descriptions.
pub fn checked<'a>(
    field: &str,
    text: &'a str,
    max: usize,
    angle: bool,
) -> Result<&'a str, Failure> {
    let text = text.trim();
    if text.is_empty() && field != "description" {
        return Err(invalid(format!("{field} is empty")));
    }
    let length = text.chars().count();
    if length > max {
        return Err(invalid(format!(
            "{field} is {length} characters: at most {max}"
        )));
    }
    if angle && text.contains(['<', '>']) {
        return Err(invalid(format!("{field} cannot hold < or >")));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_ids_come_from_ids_and_links() {
        for raw in [
            "dQw4w9WgXcQ",
            " https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s ",
            "https://youtu.be/dQw4w9WgXcQ?si=x",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/live/dQw4w9WgXcQ/",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "https://www.youtube.com/watch?feature=share&v=dQw4w9WgXcQ",
        ] {
            assert_eq!(video_id(raw).unwrap(), "dQw4w9WgXcQ", "{raw}");
        }
        for raw in [
            "",
            "dQw4w9WgXc",
            "dQw4w9WgXcQ!",
            "https://example.com/watch?x=1",
        ] {
            assert!(video_id(raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn playlists_and_channels_come_from_ids_and_links() {
        assert_eq!(
            playlist_id("https://www.youtube.com/playlist?list=PLabc_-1").unwrap(),
            "PLabc_-1"
        );
        assert_eq!(playlist_id("PLx").unwrap(), "PLx");
        assert!(playlist_id("P").is_err());
        assert!(playlist_id("PL x").is_err());
        let id = "UCxxxxxxxxxxxxxxxxxxxxxx";
        assert_eq!(channel(id).unwrap(), Channel::Id(id.into()));
        assert_eq!(
            channel(&format!("https://www.youtube.com/channel/{id}/")).unwrap(),
            Channel::Id(id.into())
        );
        assert_eq!(
            channel("https://www.youtube.com/@Mesher.Dev?x=1").unwrap(),
            Channel::Handle("Mesher.Dev".into())
        );
        for raw in ["@", "@a b", "UCshort", "mesher", "XCxxxxxxxxxxxxxxxxxxxxxx"] {
            assert!(channel(raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn text_is_checked() {
        assert_eq!(checked("title", " Hi ", 5, true).unwrap(), "Hi");
        assert_eq!(checked("description", "", 5, true).unwrap(), "");
        assert!(checked("title", " ", 5, true).is_err());
        assert!(checked("title", "toolong", 5, true).is_err());
        assert!(checked("title", "a<b", 5, true).is_err());
        assert_eq!(checked("text", "a<b", 5, false).unwrap(), "a<b");
        assert!(page_size(Some(0), 5, 50).is_err());
        assert!(page_size(Some(51), 5, 50).is_err());
        assert_eq!(page_size(None, 5, 50).unwrap(), "5");
    }
}
