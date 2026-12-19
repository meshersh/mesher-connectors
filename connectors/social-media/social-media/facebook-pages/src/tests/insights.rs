// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{PAGE, PAGE_TOKEN, POST, answer_of, param, refuses, sent};

#[test]
fn get_insights_reads_the_page_metrics_of_the_last_week_by_default() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (
            200,
            r#"{"data":[{"name":"page_media_view","period":"day","values":[{"value":1250,"end_time":"2026-12-16T08:00:00+0000"},{"value":1470,"end_time":"2026-12-17T08:00:00+0000"}],"title":"Daily Media Views","description":"Daily: The number of times your content was played or displayed.","id":"104729381234567/insights/page_media_view/day"},{"name":"page_views_total","period":"day","values":[{"value":3},{"end_time":"2026-12-17T08:00:00+0000"}]}],"paging":{"previous":"p","next":"n"}}"#,
        ),
    ]);
    let answer = answer_of("getInsights", &json!({ "pageId": PAGE }), &mut transport);
    assert_eq!(
        answer,
        json!({
            "pageId": PAGE,
            "count": 2,
            "metrics": [
                {
                    "name": "page_media_view",
                    "period": "day",
                    "title": "Daily Media Views",
                    "description": "Daily: The number of times your content was played or displayed.",
                    "sum": 2720,
                    "latest": 1470,
                    "values": [
                        { "endTime": "2026-12-16T08:00:00+0000", "value": 1250 },
                        { "endTime": "2026-12-17T08:00:00+0000", "value": 1470 }
                    ]
                },
                {
                    "name": "page_views_total",
                    "period": "day",
                    "latest": null,
                    "values": [
                        { "value": 3 },
                        { "endTime": "2026-12-17T08:00:00+0000", "value": null }
                    ]
                }
            ]
        })
    );
    assert_eq!(
        sent(&transport, 1),
        "Get https://graph.facebook.com/v27.0/104729381234567/insights"
    );
    assert_eq!(
        param(&transport, 1, "metric").as_deref(),
        Some(
            "page_media_view,page_total_media_view_unique,page_post_engagements,page_daily_follows_unique,page_views_total,page_video_views"
        )
    );
    assert_eq!(param(&transport, 1, "period").as_deref(), Some("day"));
    assert_eq!(
        param(&transport, 1, "date_preset").as_deref(),
        Some("last_7d")
    );
    assert_eq!(param(&transport, 1, "since"), None);
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
}

#[test]
fn get_insights_takes_metrics_a_period_and_dates() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (
            200,
            r#"{"data":[{"name":"page_media_view","period":"week","values":[{"value":9000}]}]}"#,
        ),
    ]);
    let body = json!({
        "pageId": PAGE,
        "metrics": [" page_media_view ", "page_follows"],
        "period": "week",
        "since": "2026-12-01",
        "until": 1_796_947_200
    });
    let answer = answer_of("getInsights", &body, &mut transport);
    assert_eq!(answer["metrics"][0].get("sum"), None);
    assert_eq!(answer["metrics"][0]["latest"], 9000);
    assert_eq!(
        param(&transport, 1, "metric").as_deref(),
        Some("page_media_view,page_follows")
    );
    assert_eq!(param(&transport, 1, "period").as_deref(), Some("week"));
    assert_eq!(param(&transport, 1, "since").as_deref(), Some("1796083200"));
    assert_eq!(param(&transport, 1, "until").as_deref(), Some("1796947200"));
    assert_eq!(param(&transport, 1, "date_preset"), None);

    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"data":[]}"#)]);
    let body = json!({ "pageId": PAGE, "datePreset": "last_28d", "period": "days_28" });
    answer_of("getInsights", &body, &mut transport);
    assert_eq!(
        param(&transport, 1, "date_preset").as_deref(),
        Some("last_28d")
    );
    assert_eq!(param(&transport, 1, "period").as_deref(), Some("days_28"));

    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"data":[]}"#)]);
    let body = json!({ "pageId": PAGE, "since": "2026-12-01" });
    answer_of("getInsights", &body, &mut transport);
    assert_eq!(param(&transport, 1, "date_preset"), None);
    assert_eq!(param(&transport, 1, "since").as_deref(), Some("1796083200"));
}

#[test]
fn get_insights_reads_a_posts_lifetime_metrics() {
    let mut transport = FakeTransport::answering([
        (200, PAGE_TOKEN),
        (
            200,
            r#"{"data":[{"name":"post_reactions_by_type_total","period":"lifetime","values":[{"value":{"like":180,"love":32}}]},{"name":"post_clicks","period":"lifetime","values":[]}]}"#,
        ),
    ]);
    let answer = answer_of(
        "getInsights",
        &json!({ "pageId": PAGE, "postId": POST }),
        &mut transport,
    );
    assert_eq!(answer["postId"], POST);
    assert_eq!(
        answer["metrics"][0]["latest"],
        json!({ "like": 180, "love": 32 })
    );
    assert_eq!(answer["metrics"][1].get("latest"), None);
    assert_eq!(
        sent(&transport, 1),
        format!("Get https://graph.facebook.com/v27.0/{POST}/insights")
    );
    assert_eq!(
        param(&transport, 1, "metric").as_deref(),
        Some(
            "post_media_view,post_total_media_view_unique,post_clicks,post_reactions_by_type_total"
        )
    );
    assert_eq!(param(&transport, 1, "period"), None);
    assert_eq!(param(&transport, 1, "date_preset"), None);

    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"data":[]}"#)]);
    let body = json!({ "pageId": PAGE, "postId": POST, "period": "lifetime" });
    answer_of("getInsights", &body, &mut transport);
    assert_eq!(param(&transport, 1, "period").as_deref(), Some("lifetime"));
}

#[test]
fn get_insights_checks_its_input() {
    let many: Vec<String> = (0..26).map(|n| format!("m{n}")).collect();
    let cases = [
        (
            json!({ "pageId": PAGE, "metrics": [] }),
            "name 1 to 25 metrics",
        ),
        (
            json!({ "pageId": PAGE, "metrics": many }),
            "name 1 to 25 metrics",
        ),
        (
            json!({ "pageId": PAGE, "metrics": ["Page Views"] }),
            "metrics \"Page Views\"",
        ),
        (json!({ "pageId": PAGE, "metrics": [" "] }), "metrics \"\""),
        (
            json!({ "pageId": PAGE, "since": "2026-12-02", "until": "2026-12-01" }),
            "since must be before until",
        ),
        (
            json!({ "pageId": PAGE, "since": "2026-08-01", "until": "2026-12-01" }),
            "at most 90 days",
        ),
        (
            json!({ "pageId": PAGE, "until": "2026-12-01", "datePreset": "last_7d" }),
            "not both",
        ),
        (
            json!({ "pageId": PAGE, "datePreset": "last_8d" }),
            "datePreset \"last_8d\"",
        ),
        (json!({ "pageId": PAGE, "since": "yesterday" }), "since"),
        (json!({ "pageId": PAGE, "until": "tomorrow" }), "until"),
        (json!({ "pageId": PAGE, "period": "hour" }), "hour"),
        (json!({ "pageId": PAGE, "postId": "x" }), "postId"),
        (json!({ "pageId": "x" }), "pageId"),
    ];
    for (body, needle) in cases {
        refuses("getInsights", &body, needle);
    }
}

#[test]
fn every_period_has_its_graph_name() {
    for period in [
        "day",
        "week",
        "days_28",
        "month",
        "lifetime",
        "total_over_range",
    ] {
        let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"data":[]}"#)]);
        let body = json!({ "pageId": PAGE, "period": period });
        answer_of("getInsights", &body, &mut transport);
        assert_eq!(param(&transport, 1, "period").as_deref(), Some(period));
    }
}
