// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

#[test]
fn your_channel_comes_with_numbers_as_numbers() {
    let (out, transport) = ok("listChannels", &json!({}), &[channels_answer()]);
    let (path, _) = sent(&transport, 0);
    assert_eq!(path, format!("{DATA}/channels"));
    assert_eq!(param(&transport, 0, "mine").as_deref(), Some("true"));
    assert_eq!(
        param(&transport, 0, "part").as_deref(),
        Some("snippet,statistics,contentDetails,status")
    );
    assert_eq!(
        out,
        json!({
            "channels": [{
                "id": CH,
                "title": "Mesher Demo",
                "handle": "@mesherdemo",
                "description": "Tutorials.",
                "country": "US",
                "publishedAt": "2021-03-14T09:26:53Z",
                "hiddenSubscriberCount": false,
                "uploadsPlaylistId": UP,
                "privacyStatus": "public",
                "madeForKids": false,
                "subscriberCount": 12400,
                "viewCount": 1_830_554,
                "videoCount": 87,
                "thumbnail": "https://yt3/h",
                "url": format!("https://www.youtube.com/channel/{CH}"),
            }],
            "quotaUnits": 1,
        })
    );
}

#[test]
fn a_channel_is_found_by_id_handle_or_link() {
    let (_, transport) = ok("listChannels", &json!({ "channel": CH }), &[json!({})]);
    assert_eq!(param(&transport, 0, "id").as_deref(), Some(CH));
    let (out, transport) = ok(
        "listChannels",
        &json!({ "channel": "https://www.youtube.com/@mesherdemo/videos" }),
        &[json!({ "items": [] })],
    );
    assert_eq!(
        param(&transport, 0, "forHandle").as_deref(),
        Some("mesherdemo")
    );
    assert_eq!(out["channels"], json!([]));
    assert!(refused("listChannels", &json!({ "channel": "mesher" })).contains("not a channel"));
    let (out, _) = ok("listChannels", &json!({}), &[json!({ "items": [{}] })]);
    assert_eq!(out["channels"], json!([{}]));
    for (tool, body) in [
        ("listVideos", json!({ "channel": "mesher" })),
        ("listPlaylists", json!({ "channel": "mesher" })),
        ("listComments", json!({ "channel": "mesher" })),
    ] {
        assert!(refused(tool, &body).contains("not a channel"), "{tool}");
    }
}
