// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use super::{answering, fails_at_every_step, ok, pairs_of, path_of, refused};

fn summary() -> Value {
    json!({ "status": "success", "data": [{
        "test_id": "8f14e45f-ea7c-4a1b-9f3b-0c7c1a2b3d4e", "test_type": "headline",
        "winning_variant": "B", "ctr_mean": 0.064, "status": "archived"
    }] })
}

#[test]
fn finished_tests_are_summarised() {
    let mut transport = answering(&[summary()]);
    let body = json!({ "host": "example.com", "start": "2026-12-01", "end": "2026-12-18" });
    let answer = ok("getHeadlineTests", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "host": "example.com", "report": "tests", "start": "2026-12-01", "end": "2026-12-18",
            "count": 1, "tests": summary()["data"]
        })
    );
    assert_eq!(
        path_of(&transport, 0),
        "https://api.chartbeat.com/mab/htapi/v1/experiments/summary_report/"
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "start=2026-12-01",
            "end=2026-12-18",
            "tz=UTC"
        ]
    );
    fails_at_every_step("getHeadlineTests", &body, &[summary()]);
}

#[test]
fn variants_and_raw_data_take_their_options() {
    let variant =
        json!({ "status": "success", "data": { "test_id": "t", "views": 10, "clicks": 1 } });
    let mut transport = answering(&[variant]);
    let body = json!({ "report": "variants", "testType": "headline_and_image", "start": "30daysAgo", "timezone": "Europe/Madrid" });
    let answer = ok("getHeadlineTests", &body, &mut transport);
    assert_eq!(answer["report"], "variants");
    assert_eq!(
        answer["tests"],
        json!([{ "test_id": "t", "views": 10, "clicks": 1 }])
    );
    assert_eq!(answer["start"], "2026-11-19");
    assert_eq!(
        path_of(&transport, 0),
        "https://api.chartbeat.com/mab/htapi/v1/experiments/variant_report/"
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "start=2026-11-19",
            "end=2026-12-19",
            "tz=Europe/Madrid",
            "test_type=headline_and_image"
        ]
    );

    for (kind, status) in [
        ("all", "all"),
        ("headline", "active"),
        ("image", "archived"),
    ] {
        let mut transport = answering(&[json!({ "status": "success", "data": [] })]);
        let body = json!({ "report": "raw", "testType": kind, "status": status, "limit": 50 });
        let answer = ok("getHeadlineTests", &body, &mut transport);
        assert_eq!(answer["report"], "raw");
        assert_eq!(answer["count"], 0);
        assert_eq!(
            path_of(&transport, 0),
            "https://api.chartbeat.com/mab/htapi/v1/experiments/raw_data/"
        );
        let pairs = pairs_of(&transport, 0);
        assert_eq!(
            pairs[4..],
            [
                format!("test_type={kind}"),
                format!("status={status}"),
                "limit=50".to_owned()
            ]
        );
    }
}

#[test]
fn headline_test_input_is_checked_first() {
    let tool = "getHeadlineTests";
    refused(
        tool,
        &json!({ "status": "active" }),
        "status applies to the raw report only",
    );
    refused(
        tool,
        &json!({ "report": "variants", "status": "all" }),
        "raw report only",
    );
    refused(
        tool,
        &json!({ "start": "2026-12-10", "end": "2026-12-01" }),
        "comes before start",
    );
    refused(tool, &json!({ "end": "soon" }), "end \"soon\" is not a day");
    refused(tool, &json!({ "timezone": "" }), "not an Olson time zone");
    refused(
        tool,
        &json!({ "limit": 0 }),
        "limit must be from 1 to 10000",
    );
    refused(tool, &json!({ "testType": "video" }), "unknown variant");
}

fn top_articles() -> Value {
    json!({ "status": "success", "data": { "top_pages": [
        { "sort_value": 12, "event_types": { "paywall_complete": 12, "paywall_shown": 270 },
          "attribution_path": "example.com/2026/12/15/news/budget-vote.html" },
        { "sort_value": 7, "event_types": { "paywall_complete": 7, "paywall_shown": 198 },
          "attribution_path": "example.com/2026/12/17/sports/final-score.html" }
    ] } })
}

#[test]
fn top_converting_articles_are_read() {
    let mut transport = answering(&[top_articles()]);
    let body = json!({
        "host": "example.com", "eventType": "paywall_complete", "start": "yesterday",
        "end": "today", "limit": 2
    });
    let answer = ok("getTopConvertingArticles", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "host": "example.com", "eventType": "paywall_complete",
            "start": "2026-12-18T00:00:00Z", "end": "2026-12-19T00:00:00Z", "count": 2,
            "articles": [
                { "path": "example.com/2026/12/15/news/budget-vote.html", "count": 12,
                  "events": { "paywall_complete": 12, "paywall_shown": 270 } },
                { "path": "example.com/2026/12/17/sports/final-score.html", "count": 7,
                  "events": { "paywall_complete": 7, "paywall_shown": 198 } }
            ]
        })
    );
    assert_eq!(
        path_of(&transport, 0),
        "https://api.chartbeat.com/milkyway_dashboard/v1/top_articles_by_event_type"
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "start=2026-12-18T00:00:00Z",
            "end=2026-12-19T00:00:00Z",
            "sort_event_type=paywall_complete",
            "limit=2"
        ]
    );
    fails_at_every_step("getTopConvertingArticles", &body, &[top_articles()]);
}

#[test]
fn conversions_take_date_times_or_nothing() {
    let mut transport = answering(&[json!({ "status": "success", "data": {} })]);
    let body = json!({
        "eventType": " newsletter_signup_shown ",
        "start": "2026-12-18T08:00:00-05:00",
        "end": "2026-12-18T23:00:00Z"
    });
    let answer = ok("getTopConvertingArticles", &body, &mut transport);
    assert_eq!(answer["eventType"], "newsletter_signup_shown");
    assert_eq!(answer["start"], "2026-12-18T08:00:00-05:00");
    assert_eq!(answer["articles"], json!([]));

    let mut transport = answering(&[json!({ "data": { "top_pages": [{ "sort_value": 3 }] } })]);
    let body = json!({ "eventType": "donation_start" });
    let answer = ok("getTopConvertingArticles", &body, &mut transport);
    assert!(answer.get("start").is_none());
    assert!(answer.get("end").is_none());
    assert_eq!(
        answer["articles"],
        json!([{ "path": null, "count": 3, "events": null }])
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "sort_event_type=donation_start",
            "limit=10"
        ]
    );

    let mut transport = answering(&[json!({})]);
    let body = json!({ "eventType": "save_cancel", "end": "2026-12-18" });
    let answer = ok("getTopConvertingArticles", &body, &mut transport);
    assert_eq!(answer["end"], "2026-12-18T00:00:00Z");
}

#[test]
fn conversion_input_is_checked_first() {
    let tool = "getTopConvertingArticles";
    for (event, said) in [
        ("paywall", "is not a category and an action"),
        ("_complete", "is not a category"),
        ("Paywall_complete", "is not a category"),
        ("paywall-complete", "is not a category"),
        ("paywall_done", "actions: shown, start, complete, cancel"),
    ] {
        refused(tool, &json!({ "eventType": event }), said);
    }
    refused(
        tool,
        &json!({ "eventType": "paywall_shown", "limit": 1001 }),
        "limit must be from 1 to 1000",
    );
    refused(
        tool,
        &json!({ "eventType": "paywall_shown", "start": "soon" }),
        "start \"soon\" is not a moment",
    );
    refused(
        tool,
        &json!({ "eventType": "paywall_shown", "end": "T" }),
        "end \"T\" is not a moment",
    );
    refused(
        tool,
        &json!({ "eventType": "paywall_shown", "start": "today", "end": "2026-12-19T00:00:00Z" }),
        "end 2026-12-19T00:00:00Z must come after start 2026-12-19T00:00:00Z",
    );
    refused(tool, &json!({}), "missing field `eventType`");
}
