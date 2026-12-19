// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

fn found(kind: &str, key: &str, id: &str) -> Value {
    json!({
        "id": { "kind": format!("youtube#{kind}"), key: id },
        "snippet": {
            "title": format!("A {kind}"),
            "description": "…",
            "channelId": CH,
            "channelTitle": "Mesher Demo",
            "publishedAt": "2026-11-02T16:00:00Z",
            "liveBroadcastContent": "none",
            "thumbnails": { "default": { "url": "https://i.ytimg.com/d.jpg" } }
        }
    })
}

#[test]
fn videos_found_come_with_their_statistics() {
    let page = json!({
        "items": [found("video", "videoId", V1), found("video", "videoId", V2)],
        "pageInfo": { "totalResults": 1_000_000 },
        "nextPageToken": "CAEQAA",
    });
    let (out, transport) = ok(
        "searchYouTube",
        &json!({
            "query": "ai agents",
            "order": "viewCount",
            "publishedAfter": "2026-11-01",
            "publishedBefore": "2026-12-01T00:00:00+01:00",
            "regionCode": "US",
            "relevanceLanguage": "en",
            "videoDuration": "medium",
            "eventType": "completed",
            "safeSearch": "strict",
            "limit": 2,
            "pageToken": "P",
        }),
        &[page, {
            let mut details = videos_answer(&[V1]);
            details["items"][0]["statistics"]
                .as_object_mut()
                .unwrap()
                .remove("commentCount");
            details
        }],
    );
    let (path, pairs) = sent(&transport, 0);
    assert_eq!(path, format!("{DATA}/search"));
    assert_eq!(
        pairs,
        [
            ("part", "snippet"),
            ("q", "ai agents"),
            ("type", "video"),
            ("order", "viewCount"),
            ("publishedAfter", "2026-11-01T00:00:00Z"),
            ("publishedBefore", "2026-12-01T00:00:00+01:00"),
            ("regionCode", "US"),
            ("relevanceLanguage", "en"),
            ("videoDuration", "medium"),
            ("eventType", "completed"),
            ("safeSearch", "strict"),
            ("maxResults", "2"),
            ("pageToken", "P"),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
    );
    assert_eq!(
        param(&transport, 1, "id").as_deref(),
        Some(format!("{V1},{V2}").as_str())
    );
    assert_eq!(
        param(&transport, 1, "part").as_deref(),
        Some("contentDetails,statistics,status")
    );
    assert_eq!(
        out["results"][0],
        json!({
            "kind": "video",
            "id": V1,
            "title": "A video",
            "description": "…",
            "channelId": CH,
            "channelTitle": "Mesher Demo",
            "publishedAt": "2026-11-02T16:00:00Z",
            "liveBroadcastContent": "none",
            "thumbnail": "https://i.ytimg.com/d.jpg",
            "url": format!("https://www.youtube.com/watch?v={V1}"),
            "duration": "PT6M41S",
            "privacyStatus": "public",
            "viewCount": 15230,
            "likeCount": 841,
        })
    );
    assert_eq!(out["results"][1].get("viewCount"), None);
    assert_eq!(out["totalResults"], 1_000_000);
    assert_eq!(out["nextPageToken"], "CAEQAA");
    assert_eq!(out["searchCalls"], 1);
    assert_eq!(out["quotaUnits"], 1);
}

#[test]
fn channels_and_playlists_need_no_details() {
    let page = json!({ "items": [
        found("channel", "channelId", CH),
        found("playlist", "playlistId", PL),
    ] });
    let (out, transport) = ok(
        "searchYouTube",
        &json!({ "query": "mesher", "type": "channel", "channel": CH }),
        &[page],
    );
    assert_eq!(param(&transport, 0, "type").as_deref(), Some("channel"));
    assert_eq!(param(&transport, 0, "channelId").as_deref(), Some(CH));
    assert_eq!(
        out["results"][0]["url"],
        format!("https://www.youtube.com/channel/{CH}")
    );
    assert_eq!(
        out["results"][1]["url"],
        format!("https://www.youtube.com/playlist?list={PL}")
    );
    assert_eq!(out["quotaUnits"], 0);
    let (_, transport) = ok(
        "searchYouTube",
        &json!({ "type": "playlist" }),
        &[json!({})],
    );
    assert_eq!(param(&transport, 0, "type").as_deref(), Some("playlist"));
}

#[test]
fn your_own_videos_are_searched_with_mine() {
    let (_, transport) = ok(
        "searchYouTube",
        &json!({ "query": "sheets", "mine": true }),
        &[json!({ "items": [] })],
    );
    assert_eq!(param(&transport, 0, "forMine").as_deref(), Some("true"));
    assert_eq!(param(&transport, 0, "type").as_deref(), Some("video"));
    assert_eq!(param(&transport, 0, "maxResults").as_deref(), Some("10"));
}

#[test]
fn bad_searches_are_refused_before_anything_is_sent() {
    let cases = [
        (json!({ "mine": true, "channel": CH }), "mine searches"),
        (json!({ "mine": true, "type": "channel" }), "mine searches"),
        (
            json!({ "type": "channel", "videoDuration": "short" }),
            "need type video",
        ),
        (json!({ "order": "newest" }), "order is one of"),
        (
            json!({ "videoDuration": "tiny" }),
            "videoDuration is one of",
        ),
        (json!({ "eventType": "past" }), "eventType is one of"),
        (json!({ "safeSearch": "off" }), "safeSearch is one of"),
        (json!({ "publishedAfter": "2026-13-01" }), "not a date"),
        (json!({ "publishedBefore": "2026" }), "not a date"),
        (json!({ "limit": 51 }), "limit is 1 to 50"),
        (json!({ "channel": "nobody" }), "not a channel"),
    ];
    for (body, wanted) in cases {
        let message = refused("searchYouTube", &body);
        assert!(message.contains(wanted), "{body}: {message}");
    }
}
