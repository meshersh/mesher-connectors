// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

/// A playlist as `playlists.list` answers it.
fn playlist_item() -> Value {
    json!({
        "id": PL,
        "snippet": {
            "title": "Tutorials",
            "description": "Every tutorial.",
            "defaultLanguage": "en",
            "publishedAt": "2025-02-01T10:00:00Z",
            "channelId": CH,
            "channelTitle": "Mesher Demo",
            "thumbnails": { "high": { "url": "https://i.ytimg.com/h.jpg" } }
        },
        "status": { "privacyStatus": "public" },
        "contentDetails": { "itemCount": 24 }
    })
}

fn playlists_answer() -> Value {
    json!({ "items": [playlist_item()], "nextPageToken": "N" })
}

#[test]
fn your_playlists_are_listed() {
    let (out, transport) = ok(
        "listPlaylists",
        &json!({ "limit": 3 }),
        &[playlists_answer()],
    );
    assert_eq!(sent(&transport, 0).0, format!("{DATA}/playlists"));
    assert_eq!(param(&transport, 0, "mine").as_deref(), Some("true"));
    assert_eq!(param(&transport, 0, "maxResults").as_deref(), Some("3"));
    assert_eq!(
        out,
        json!({
            "playlists": [{
                "id": PL,
                "title": "Tutorials",
                "description": "Every tutorial.",
                "publishedAt": "2025-02-01T10:00:00Z",
                "channelId": CH,
                "channelTitle": "Mesher Demo",
                "privacyStatus": "public",
                "itemCount": 24,
                "thumbnail": "https://i.ytimg.com/h.jpg",
                "url": format!("https://www.youtube.com/playlist?list={PL}"),
            }],
            "nextPageToken": "N",
            "quotaUnits": 1,
        })
    );
    let (_, transport) = ok("listPlaylists", &json!({ "channel": CH }), &[json!({})]);
    assert_eq!(param(&transport, 0, "channelId").as_deref(), Some(CH));
    assert_eq!(param(&transport, 0, "maxResults").as_deref(), Some("25"));
}

#[test]
fn one_playlist_comes_with_its_videos() {
    let items = json!({ "items": [{
        "id": "item1",
        "snippet": {
            "title": "Video",
            "position": 0,
            "publishedAt": "2026-12-10T15:05:12Z",
            "resourceId": { "kind": "youtube#video", "videoId": V1 },
            "videoOwnerChannelId": CH,
            "videoOwnerChannelTitle": "Mesher Demo"
        },
        "contentDetails": { "videoId": V1, "videoPublishedAt": "2026-12-10T15:00:00Z", "note": "Start here" },
        "status": { "privacyStatus": "public" }
    }] });
    let (out, transport) = ok(
        "listPlaylists",
        &json!({ "playlist": PL, "pageToken": "P" }),
        &[playlists_answer(), items],
    );
    assert_eq!(param(&transport, 1, "playlistId").as_deref(), Some(PL));
    assert_eq!(param(&transport, 1, "maxResults").as_deref(), Some("50"));
    assert_eq!(param(&transport, 1, "pageToken").as_deref(), Some("P"));
    assert_eq!(
        out["items"],
        json!([{
            "itemId": "item1",
            "videoId": V1,
            "title": "Video",
            "position": 0,
            "addedAt": "2026-12-10T15:05:12Z",
            "videoOwnerChannelId": CH,
            "videoOwnerChannelTitle": "Mesher Demo",
            "videoPublishedAt": "2026-12-10T15:00:00Z",
            "note": "Start here",
            "privacyStatus": "public",
        }])
    );
    assert_eq!(out["quotaUnits"], 2);
    assert_eq!(
        refused("listPlaylists", &json!({ "playlist": PL, "channel": CH })),
        "give playlist or channel, not both"
    );
    assert!(refused("listPlaylists", &json!({ "playlist": "x" })).contains("not a playlist"));
    for body in [
        json!({ "playlist": PL, "limit": 51 }),
        json!({ "limit": 0 }),
    ] {
        assert_eq!(refused("listPlaylists", &body), "limit is 1 to 50");
    }
}

#[test]
fn a_new_playlist_gets_its_videos_in_place() {
    let (out, transport) = ok(
        "managePlaylist",
        &json!({
            "create": { "title": " Best of ", "description": " Top ", "privacyStatus": "unlisted" },
            "addVideos": [V1, format!("https://www.youtube.com/watch?v={V2}")],
            "position": 3,
        }),
        &[
            json!({ "id": PL }),
            json!({}),
            json!({}),
            playlists_answer(),
        ],
    );
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        param(&transport, 0, "part").as_deref(),
        Some("snippet,status")
    );
    assert_eq!(
        transport.body(0),
        json!({ "snippet": { "title": "Best of", "description": "Top" }, "status": { "privacyStatus": "unlisted" } })
    );
    assert_eq!(sent(&transport, 1).0, format!("{DATA}/playlistItems"));
    assert_eq!(
        transport.body(1),
        json!({ "snippet": { "playlistId": PL, "resourceId": { "kind": "youtube#video", "videoId": V1 }, "position": 3 } })
    );
    assert_eq!(transport.body(2)["snippet"]["position"], 4);
    assert_eq!(transport.body(2)["snippet"]["resourceId"]["videoId"], V2);
    assert_eq!(out["playlist"]["id"], PL);
    assert_eq!(out["failed"], 0);
    assert_eq!(out["quotaUnits"], 151);
    assert_eq!(
        out["results"],
        json!([
            { "action": "created", "target": PL, "ok": true },
            { "action": "added", "target": V1, "ok": true },
            { "action": "added", "target": V2, "ok": true },
        ])
    );
    let (_, transport) = ok(
        "managePlaylist",
        &json!({ "create": { "title": "Plain" } }),
        &[json!({ "id": PL }), json!({ "items": [] })],
    );
    assert_eq!(
        transport.body(0),
        json!({ "snippet": { "title": "Plain" }, "status": { "privacyStatus": "private" } })
    );
    let refused_create = refusal(
        403,
        "The request is not properly authorized to create a playlist.",
    );
    let mut transport = FakeTransport::answering([(403, refused_create.as_str())]);
    let answer = call(
        "managePlaylist",
        &json!({ "create": { "title": "T" } }),
        &mut transport,
    )
    .unwrap();
    assert!(error_of(&answer).contains("not properly authorized"));
}

#[test]
fn an_update_writes_the_whole_snippet_and_removing_finds_the_items() {
    let (out, transport) = ok(
        "managePlaylist",
        &json!({
            "playlist": PL,
            "update": { "description": " New ", "privacyStatus": "unlisted" },
            "removeVideos": [V1, "UExtZXNoZXJEZW1vVHV0b3JpYWxzMDEuNTZC"],
        }),
        &[
            playlists_answer(),
            json!({}),
            json!({ "items": [{ "id": "itemA" }, { "id": "itemB" }] }),
            Value::Null,
            Value::Null,
            Value::Null,
            playlists_answer(),
        ],
    );
    assert_eq!(
        param(&transport, 1, "part").as_deref(),
        Some("snippet,status")
    );
    assert_eq!(
        transport.body(1),
        json!({
            "id": PL,
            "snippet": { "title": "Tutorials", "description": "New", "defaultLanguage": "en" },
            "status": { "privacyStatus": "unlisted" }
        })
    );
    assert_eq!(param(&transport, 2, "videoId").as_deref(), Some(V1));
    assert_eq!(transport.sent[3].method, Method::Delete);
    assert_eq!(param(&transport, 3, "id").as_deref(), Some("itemA"));
    assert_eq!(param(&transport, 4, "id").as_deref(), Some("itemB"));
    assert_eq!(
        param(&transport, 5, "id").as_deref(),
        Some("UExtZXNoZXJEZW1vVHV0b3JpYWxzMDEuNTZC")
    );
    assert_eq!(out["results"].as_array().unwrap().len(), 4);
    assert_eq!(out["quotaUnits"], 1 + 50 + 1 + 150 + 1);
    let (_, transport) = ok(
        "managePlaylist",
        &json!({ "playlist": PL, "update": { "title": "Renamed" } }),
        &[
            json!({ "items": [{ "id": PL, "snippet": {} }] }),
            json!({}),
            json!({}),
        ],
    );
    assert_eq!(param(&transport, 1, "part").as_deref(), Some("snippet"));
    assert_eq!(
        transport.body(1),
        json!({ "id": PL, "snippet": { "title": "Renamed" } })
    );
}

#[test]
fn refusals_and_missing_things_are_reported_and_the_rest_goes_on() {
    let gone = refusal(
        404,
        "The playlist item identified with the request's id parameter cannot be found.",
    );
    let mut transport = FakeTransport::answering([
        (200, r#"{"items":[]}"#),
        (200, r#"{"items":[]}"#),
        (404, gone.as_str()),
        (200, "{}"),
    ]);
    let answer = call(
        "managePlaylist",
        &json!({ "playlist": PL, "update": { "title": "T" }, "removeVideos": [V2, "UExtZXNoZXJEZW1vVHV0b3JpYWxz"] }),
        &mut transport,
    )
    .unwrap();
    let out = structured_of(&answer);
    assert_eq!(out["failed"], 3);
    assert_eq!(
        out["results"][0]["error"],
        format!("no playlist {PL} that this account can see")
    );
    assert_eq!(
        out["results"][1]["error"],
        format!("video {V2} is not in playlist {PL}")
    );
    assert!(
        out["results"][2]["error"]
            .as_str()
            .unwrap()
            .starts_with("YouTube answered 404")
    );
    assert_eq!(out.get("playlist"), None);
}

#[test]
fn a_playlist_is_deleted_alone() {
    let (out, transport) = ok(
        "managePlaylist",
        &json!({ "playlist": PL, "delete": true }),
        &[Value::Null],
    );
    assert_eq!(transport.sent[0].method, Method::Delete);
    assert_eq!(param(&transport, 0, "id").as_deref(), Some(PL));
    assert_eq!(
        out,
        json!({ "failed": 0, "results": [{ "action": "deleted", "target": PL, "ok": true }], "quotaUnits": 50 })
    );
}

#[test]
fn bad_changes_are_refused_before_anything_is_sent() {
    let many: Vec<&str> = (0..21).map(|_| V1).collect();
    let cases = [
        (json!({}), "give playlist"),
        (
            json!({ "playlist": PL, "create": { "title": "T" } }),
            "give playlist",
        ),
        (json!({ "playlist": PL }), "nothing to change"),
        (
            json!({ "playlist": PL, "delete": true, "addVideos": [V1] }),
            "alone",
        ),
        (
            json!({ "create": { "title": "T" }, "delete": true }),
            "alone",
        ),
        (
            json!({ "playlist": PL, "position": 1, "removeVideos": [V1] }),
            "position places",
        ),
        (json!({ "playlist": PL, "addVideos": many }), "at most 20"),
        (
            json!({ "create": { "title": "t".repeat(151) } }),
            "at most 150",
        ),
        (
            json!({ "create": { "title": "T", "description": "<b>" } }),
            "cannot hold",
        ),
        (
            json!({ "playlist": PL, "update": { "title": " " } }),
            "title is empty",
        ),
        (
            json!({ "playlist": PL, "update": { "description": "<i>" } }),
            "cannot hold",
        ),
        (
            json!({ "playlist": PL, "addVideos": ["nope"] }),
            "not a video",
        ),
        (
            json!({ "playlist": PL, "removeVideos": ["https://youtu.be/x"] }),
            "not a video",
        ),
        (json!({ "playlist": "x", "delete": true }), "not a playlist"),
    ];
    for (body, wanted) in cases {
        let message = refused("managePlaylist", &body);
        assert!(message.contains(wanted), "{body}: {message}");
    }
}
