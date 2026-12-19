// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::json;

use super::*;

const REPORTS: &str = "https://youtubeanalytics.googleapis.com/v2/reports";

fn header(name: &str, kind: &str, data: &str) -> Value {
    json!({ "name": name, "columnType": kind, "dataType": data })
}

#[test]
fn the_default_report_covers_the_last_28_days() {
    let report = json!({
        "kind": "youtubeAnalytics#resultTable",
        "columnHeaders": [header("views", "METRIC", "INTEGER"), header("averageViewDuration", "METRIC", "INTEGER")],
        "rows": [[120, 95]],
    });
    let (out, transport) = ok("queryAnalytics", &json!({}), &[report]);
    let (path, pairs) = sent(&transport, 0);
    assert_eq!(path, REPORTS);
    assert_eq!(
        pairs,
        [
            ("ids", "channel==MINE"),
            ("startDate", "2026-11-21"),
            ("endDate", "2026-12-19"),
            (
                "metrics",
                "views,estimatedMinutesWatched,averageViewDuration,subscribersGained,subscribersLost"
            ),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
    );
    assert_eq!(
        out,
        json!({
            "startDate": "2026-11-21",
            "endDate": "2026-12-19",
            "columns": [header("views", "METRIC", "INTEGER"), header("averageViewDuration", "METRIC", "INTEGER")],
            "rows": [{ "views": 120, "averageViewDuration": 95 }],
            "quotaUnits": 0,
        })
    );
    let (out, _) = ok(
        "queryAnalytics",
        &json!({}),
        &[json!({ "rows": [[1], "odd"] })],
    );
    assert_eq!(out["rows"], json!([{}, {}]));
    assert_eq!(out["columns"], json!([]));
}

#[test]
fn top_videos_are_sorted_and_titled() {
    let report = json!({
        "columnHeaders": [header("video", "DIMENSION", "STRING"), header("day", "DIMENSION", "STRING"), header("views", "METRIC", "INTEGER")],
        "rows": [[V2, "2026-12-01", 9], [V1, "2026-12-01", 7], [V2, "2026-12-02", 5], ["gone0000000", "2026-12-02", 1]],
    });
    let (out, transport) = ok(
        "queryAnalytics",
        &json!({
            "metrics": [" views "],
            "dimensions": ["video", "day"],
            "startDate": "2026-12-01",
            "endDate": "yesterday",
            "filters": { "video": [V1, format!("https://youtu.be/{V2}")], "country": " US " },
        }),
        &[report, videos_answer(&[V1, V2])],
    );
    assert_eq!(
        param(&transport, 0, "dimensions").as_deref(),
        Some("video,day")
    );
    assert_eq!(
        param(&transport, 0, "endDate").as_deref(),
        Some("2026-12-18")
    );
    assert_eq!(param(&transport, 0, "sort").as_deref(), Some("-views"));
    assert_eq!(param(&transport, 0, "maxResults").as_deref(), Some("10"));
    assert_eq!(
        param(&transport, 0, "filters").as_deref(),
        Some(format!("video=={V1},{V2};country==US").as_str())
    );
    assert_eq!(
        param(&transport, 1, "id").as_deref(),
        Some(format!("{V1},gone0000000,{V2}").as_str())
    );
    assert_eq!(param(&transport, 1, "part").as_deref(), Some("snippet"));
    assert_eq!(out["rows"][0]["videoTitle"], format!("Video {V2}"));
    assert_eq!(out["rows"][1]["videoTitle"], format!("Video {V1}"));
    assert_eq!(out["rows"][3].get("videoTitle"), None);
    assert_eq!(out["quotaUnits"], 1);
}

#[test]
fn details_months_and_every_other_parameter_reach_the_api() {
    let (_, transport) = ok(
        "queryAnalytics",
        &json!({
            "metrics": ["views"],
            "dimensions": ["insightTrafficSourceDetail"],
            "filters": { "insightTrafficSourceType": "YT_SEARCH" },
            "sort": ["-views"],
            "limit": 25,
        }),
        &[json!({})],
    );
    assert_eq!(param(&transport, 0, "maxResults").as_deref(), Some("25"));
    assert_eq!(param(&transport, 0, "sort").as_deref(), Some("-views"));
    let (out, transport) = ok(
        "queryAnalytics",
        &json!({
            "dimensions": ["month"],
            "startDate": "2026-01-15",
            "endDate": "2026-12-19",
            "startIndex": 11,
            "limit": 500,
            "currency": "EUR",
        }),
        &[json!({})],
    );
    assert_eq!(
        param(&transport, 0, "startDate").as_deref(),
        Some("2026-01-01")
    );
    assert_eq!(
        param(&transport, 0, "endDate").as_deref(),
        Some("2026-12-01")
    );
    assert_eq!(param(&transport, 0, "startIndex").as_deref(), Some("11"));
    assert_eq!(param(&transport, 0, "maxResults").as_deref(), Some("500"));
    assert_eq!(param(&transport, 0, "currency").as_deref(), Some("EUR"));
    assert_eq!(param(&transport, 0, "sort"), None);
    assert_eq!(out["startDate"], "2026-01-01");
    assert_eq!(out["rows"], json!([]));
}

#[test]
fn bad_reports_are_refused_before_anything_is_sent() {
    let cases = [
        (json!({ "metrics": ["views,likes"] }), "not a metric"),
        (json!({ "dimensions": [""] }), "not a metric"),
        (
            json!({ "startDate": "last week" }),
            "startDate \"last week\" is not a date",
        ),
        (json!({ "endDate": "2026-02-30" }), "endDate"),
        (
            json!({ "startDate": "today", "endDate": "yesterday" }),
            "after endDate",
        ),
        (json!({ "filters": { "bad key": "x" } }), "not a dimension"),
        (json!({ "filters": { "country": [] } }), "takes a value"),
        (json!({ "filters": { "country": 1 } }), "takes a value"),
        (json!({ "filters": { "country": "US,FR" } }), "bad value"),
        (json!({ "filters": { "country": " " } }), "bad value"),
        (json!({ "filters": { "video": ["nope"] } }), "not a video"),
        (
            json!({ "dimensions": ["video"], "limit": 201 }),
            "at most 200",
        ),
        (
            json!({ "dimensions": ["insightPlaybackLocationDetail"], "limit": 26 }),
            "at most 25",
        ),
        (json!({ "currency": "eur" }), "ISO 4217"),
        (json!({ "currency": "EURO" }), "ISO 4217"),
    ];
    for (body, wanted) in cases {
        let message = refused("queryAnalytics", &body);
        assert!(message.contains(wanted), "{body}: {message}");
    }
}
