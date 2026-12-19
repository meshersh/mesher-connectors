// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listPlaylists` and `managePlaylist`: a channel's playlists, or one
//! playlist with its videos; and creating, editing and deleting a
//! playlist, adding videos to it and taking them out.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::videos::Privacy;
use super::{
    MAX_CHANGES, channel_id, checked, failed, invalid, looks_like_video, outcome, page_size,
    playlist, playlist_id, playlist_item, video_id,
};
use crate::wire::{Client, items, next_page, text};

/// What the tools read of a playlist.
const PARTS: &str = "snippet,status,contentDetails";

/// `listPlaylists`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListPlaylists {
    playlist: Option<String>,
    channel: Option<String>,
    limit: Option<u32>,
    page_token: Option<String>,
}

/// One playlist and a page of its items (2 units), else a page of a
/// channel's playlists, the user's own by default (1 unit, 2 for another
/// channel named by handle).
pub fn list<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ListPlaylists,
) -> Result<ToolResponse, Failure> {
    let mut out = Map::new();
    if let Some(raw) = &input.playlist {
        if input.channel.is_some() {
            return Err(invalid("give playlist or channel, not both"));
        }
        let id = playlist_id(raw)?;
        let size = page_size(input.limit, 50, 50)?;
        let found = client.read(
            "playlists",
            [("part", Some(PARTS.into())), ("id", Some(id.clone()))],
        )?;
        out.insert(
            "playlists".into(),
            items(&found).iter().map(playlist).collect(),
        );
        let page = client.read(
            "playlistItems",
            [
                ("part", Some("snippet,contentDetails,status".into())),
                ("playlistId", Some(id)),
                ("maxResults", Some(size)),
                ("pageToken", input.page_token.clone()),
            ],
        )?;
        out.insert(
            "items".into(),
            items(&page).iter().map(playlist_item).collect(),
        );
        next_page(&mut out, &page);
    } else {
        let size = page_size(input.limit, 25, 50)?;
        let owner = match &input.channel {
            Some(raw) => ("channelId", channel_id(client, Some(raw))?),
            None => ("mine", "true".to_owned()),
        };
        let page = client.read(
            "playlists",
            [
                ("part", Some(PARTS.into())),
                (owner.0, Some(owner.1)),
                ("maxResults", Some(size)),
                ("pageToken", input.page_token.clone()),
            ],
        )?;
        out.insert(
            "playlists".into(),
            items(&page).iter().map(playlist).collect(),
        );
        next_page(&mut out, &page);
    }
    out.insert("quotaUnits".into(), client.units.into());
    structured(&out)
}

/// A new playlist.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct NewPlaylist {
    title: String,
    description: Option<String>,
    privacy_status: Option<Privacy>,
}

/// Changes to a playlist: only the fields given change.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PlaylistChanges {
    title: Option<String>,
    description: Option<String>,
    privacy_status: Option<Privacy>,
}

/// `managePlaylist`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ManagePlaylist {
    playlist: Option<String>,
    create: Option<NewPlaylist>,
    update: Option<PlaylistChanges>,
    #[serde(default)]
    add_videos: Vec<String>,
    position: Option<u32>,
    #[serde(default)]
    remove_videos: Vec<String>,
    #[serde(default)]
    delete: bool,
}

/// What a playlist is written with: `snippet` and `status`.
fn body(id: Option<&str>, snippet: Map<String, Value>, privacy: Option<&Value>) -> Value {
    let mut body = Map::new();
    if let Some(id) = id {
        body.insert("id".into(), Value::String(id.to_owned()));
    }
    body.insert("snippet".into(), Value::Object(snippet));
    if let Some(privacy) = privacy {
        body.insert("status".into(), json!({ "privacyStatus": privacy }));
    }
    Value::Object(body)
}

/// Checks the whole call before anything is sent: the add and remove
/// lists as ids.
fn check(input: &ManagePlaylist) -> Result<(Vec<String>, Vec<String>), Failure> {
    if input.playlist.is_some() == input.create.is_some() {
        return Err(invalid(
            "give playlist (to change one) or create (to make one)",
        ));
    }
    let nothing =
        input.update.is_none() && input.add_videos.is_empty() && input.remove_videos.is_empty();
    if input.delete && !(nothing && input.create.is_none()) {
        return Err(invalid(
            "delete removes the playlist: give it alone with playlist",
        ));
    }
    if input.playlist.is_some() && nothing && !input.delete {
        return Err(invalid(
            "nothing to change: give update, addVideos, removeVideos or delete",
        ));
    }
    if input.position.is_some() && input.add_videos.is_empty() {
        return Err(invalid("position places addVideos: give the videos to add"));
    }
    if input.add_videos.len() + input.remove_videos.len() > MAX_CHANGES {
        return Err(invalid(format!(
            "at most {MAX_CHANGES} videos added or removed a call: split the list"
        )));
    }
    if let Some(new) = &input.create {
        checked("title", &new.title, 150, true)?;
        checked(
            "description",
            new.description.as_deref().unwrap_or_default(),
            5000,
            true,
        )?;
    }
    if let Some(changes) = &input.update {
        if let Some(title) = &changes.title {
            checked("title", title, 150, true)?;
        }
        checked(
            "description",
            changes.description.as_deref().unwrap_or_default(),
            5000,
            true,
        )?;
    }
    let add = input
        .add_videos
        .iter()
        .map(|raw| video_id(raw))
        .collect::<Result<_, _>>()?;
    let remove = input
        .remove_videos
        .iter()
        .map(|raw| {
            let raw = raw.trim();
            if raw.len() > 11 && !raw.contains(['/', '?']) {
                return Ok(raw.to_owned());
            }
            video_id(raw)
        })
        .collect::<Result<_, _>>()?;
    Ok((add, remove))
}

/// Creates the playlist or names it, then makes each change one by one
/// (a refused one is reported and the rest go on), then reads the
/// playlist as it is now (1 unit). Every write costs 50 units.
pub fn manage<T: Transport>(
    client: &mut Client<'_, T>,
    input: &ManagePlaylist,
) -> Result<ToolResponse, Failure> {
    let (add, remove) = check(input)?;
    let mut results = Vec::new();
    let id = if let Some(new) = &input.create {
        let mut snippet = Map::new();
        snippet.insert("title".into(), json!(new.title.trim()));
        if let Some(description) = &new.description {
            snippet.insert("description".into(), json!(description.trim()));
        }
        let privacy = json!(new.privacy_status.unwrap_or(Privacy::Private).api_name());
        let answer = client.write(
            Method::Post,
            "playlists",
            [("part", Some("snippet,status".into()))],
            Some(&body(None, snippet, Some(&privacy))),
        )?;
        let created = answer.map_err(|error| Failure::Api(ToolResponse::error(error)))?;
        let id = text(&created, "/id").to_owned();
        results.push(outcome("created", &id, &Ok(Value::Null)));
        id
    } else {
        playlist_id(input.playlist.as_deref().unwrap_or_default())?
    };
    if input.delete {
        let answer = client.write(
            Method::Delete,
            "playlists",
            [("id", Some(id.clone()))],
            None,
        )?;
        results.push(outcome("deleted", &id, &answer));
        return finish(client, None, results);
    }
    if let Some(changes) = &input.update {
        let answer = update(client, &id, changes)?;
        results.push(outcome("updated", &id, &answer));
    }
    for (offset, video) in add.iter().enumerate() {
        let mut snippet = json!({
            "playlistId": id,
            "resourceId": { "kind": "youtube#video", "videoId": video },
        });
        if let Some(position) = input.position {
            let offset = u32::try_from(offset).unwrap_or_default();
            snippet["position"] = json!(position + offset);
        }
        let answer = client.write(
            Method::Post,
            "playlistItems",
            [("part", Some("snippet".into()))],
            Some(&json!({ "snippet": snippet })),
        )?;
        results.push(outcome("added", video, &answer));
    }
    for target in &remove {
        remove_one(client, &id, target, &mut results)?;
    }
    let found = client.read(
        "playlists",
        [("part", Some(PARTS.into())), ("id", Some(id))],
    )?;
    finish(client, items(&found).first(), results)
}

/// Writes `changes` over the playlist as it is (1 + 50 units), so what is
/// left out is kept.
fn update<T: Transport>(
    client: &mut Client<'_, T>,
    id: &str,
    changes: &PlaylistChanges,
) -> Result<Result<Value, String>, Failure> {
    let current = client.try_read(
        "playlists",
        [
            ("part", Some("snippet,status".into())),
            ("id", Some(id.to_owned())),
        ],
    )?;
    let current = match current {
        Ok(found) => match items(&found).first() {
            Some(item) => item.clone(),
            None => return Ok(Err(format!("no playlist {id} that this account can see"))),
        },
        Err(error) => return Ok(Err(error)),
    };
    let mut snippet = Map::new();
    for field in ["title", "description", "defaultLanguage"] {
        if let Some(value) = current.pointer(&format!("/snippet/{field}")) {
            snippet.insert(field.into(), value.clone());
        }
    }
    if let Some(title) = &changes.title {
        snippet.insert("title".into(), json!(title.trim()));
    }
    if let Some(description) = &changes.description {
        snippet.insert("description".into(), json!(description.trim()));
    }
    let privacy = changes
        .privacy_status
        .map(|privacy| json!(privacy.api_name()));
    let part = if privacy.is_some() {
        "snippet,status"
    } else {
        "snippet"
    };
    client.write(
        Method::Put,
        "playlists",
        [("part", Some(part.into()))],
        Some(&body(Some(id), snippet, privacy.as_ref())),
    )
}

/// Takes `target` out of the playlist: a playlist item id directly, a
/// video by finding its items first (1 unit).
fn remove_one<T: Transport>(
    client: &mut Client<'_, T>,
    id: &str,
    target: &str,
    results: &mut Vec<Map<String, Value>>,
) -> Result<(), Failure> {
    let item_ids = if looks_like_video(target) {
        let found = client.try_read(
            "playlistItems",
            [
                ("part", Some("id".into())),
                ("playlistId", Some(id.to_owned())),
                ("videoId", Some(target.to_owned())),
                ("maxResults", Some("50".into())),
            ],
        )?;
        let found = match found {
            Ok(found) => found,
            Err(error) => {
                results.push(outcome("removed", target, &Err(error)));
                return Ok(());
            }
        };
        let ids: Vec<String> = items(&found)
            .iter()
            .map(|item| text(item, "/id").to_owned())
            .collect();
        if ids.is_empty() {
            let error = format!("video {target} is not in playlist {id}");
            results.push(outcome("removed", target, &Err(error)));
            return Ok(());
        }
        ids
    } else {
        vec![target.to_owned()]
    };
    for item in item_ids {
        let answer = client.write(Method::Delete, "playlistItems", [("id", Some(item))], None)?;
        results.push(outcome("removed", target, &answer));
    }
    Ok(())
}

/// The answer: the playlist as it is now, each change's result and the
/// units spent.
fn finish<T: Transport>(
    client: &Client<'_, T>,
    found: Option<&Value>,
    results: Vec<Map<String, Value>>,
) -> Result<ToolResponse, Failure> {
    let mut out = Map::new();
    if let Some(found) = found {
        out.insert("playlist".into(), playlist(found));
    }
    out.insert("failed".into(), failed(&results).into());
    out.insert(
        "results".into(),
        Value::Array(results.into_iter().map(Value::Object).collect()),
    );
    out.insert("quotaUnits".into(), client.units.into());
    structured(&out)
}
