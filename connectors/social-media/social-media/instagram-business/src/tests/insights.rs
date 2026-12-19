// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use crate::tests::{ACCOUNT, MEDIA, answer_of, param, refuses, sent};

#[test]
fn get_insights_reads_an_accounts_totals_and_breakdowns() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"name":"views","period":"day","title":"Views","description":"…","total_value":{"value":48211},"id":"17841405822304914/insights/views/day"},{"name":"reach","period":"day","title":"Accounts reached","total_value":{"value":9310,"breakdowns":[{"dimension_keys":["media_product_type"],"results":[{"dimension_values":["POST"],"value":5120},{"dimension_values":["REEL"],"value":4190}]}]}}],"paging":{"previous":"p","next":"n"}}"#,
    )]);
    let answer = answer_of(
        "getInsights",
        &json!({
            "accountId": ACCOUNT,
            "metrics": ["views", "reach"],
            "breakdown": ["media_product_type"],
            "since": "2026-12-11",
            "until": "2026-12-18"
        }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({
            "accountId": ACCOUNT,
            "metrics": [
                { "name": "views", "period": "day", "title": "Views", "total": 48211 },
                {
                    "name": "reach",
                    "period": "day",
                    "title": "Accounts reached",
                    "total": 9310,
                    "breakdowns": [{
                        "dimensions": ["media_product_type"],
                        "results": [
                            { "dimensions": { "media_product_type": "POST" }, "value": 5120 },
                            { "dimensions": { "media_product_type": "REEL" }, "value": 4190 }
                        ]
                    }]
                }
            ]
        })
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/17841405822304914/insights"
    );
    for (key, value) in [
        ("metric", "views,reach"),
        ("period", "day"),
        ("metric_type", "total_value"),
        ("breakdown", "media_product_type"),
        ("since", "1796947200"),
        ("until", "1797552000"),
    ] {
        assert_eq!(param(&transport, 0, key).as_deref(), Some(value), "{key}");
    }
    assert_eq!(param(&transport, 0, "timeframe"), None);
}

#[test]
fn get_insights_reads_time_series_and_demographics() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"name":"follower_count","period":"day","values":[{"value":12,"end_time":"2026-12-16T08:00:00+0000"},{"value":17,"end_time":"2026-12-17T08:00:00+0000"}]}]}"#,
    )]);
    let answer = answer_of(
        "getInsights",
        &json!({ "accountId": ACCOUNT, "metrics": ["follower_count"], "metricType": "time_series" }),
        &mut transport,
    );
    assert_eq!(
        answer["metrics"][0]["values"],
        json!([
            { "value": 12, "endTime": "2026-12-16T08:00:00+0000" },
            { "value": 17, "endTime": "2026-12-17T08:00:00+0000" }
        ])
    );
    assert_eq!(answer["metrics"][0].get("total"), None);
    assert_eq!(
        param(&transport, 0, "metric_type").as_deref(),
        Some("time_series")
    );

    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"name":"follower_demographics","period":"lifetime","total_value":{"breakdowns":[{"dimension_keys":["timeframe","country"],"results":[{"dimension_values":["THIS_MONTH","DE"],"value":7120}]}]}}]}"#,
    )]);
    let answer = answer_of(
        "getInsights",
        &json!({
            "accountId": ACCOUNT,
            "metrics": ["follower_demographics"],
            "period": "lifetime",
            "timeframe": "this_month",
            "breakdown": ["country"]
        }),
        &mut transport,
    );
    assert_eq!(
        answer["metrics"][0]["breakdowns"][0]["results"][0],
        json!({ "dimensions": { "timeframe": "THIS_MONTH", "country": "DE" }, "value": 7120 })
    );
    assert_eq!(param(&transport, 0, "period").as_deref(), Some("lifetime"));
    assert_eq!(
        param(&transport, 0, "timeframe").as_deref(),
        Some("this_month")
    );
}

#[test]
fn get_insights_reads_the_default_metrics() {
    let mut transport = FakeTransport::answering([(200, r#"{"data":[{"name":"views"}]}"#)]);
    let answer = answer_of(
        "getInsights",
        &json!({ "accountId": ACCOUNT }),
        &mut transport,
    );
    assert_eq!(answer["metrics"], json!([{ "name": "views" }]));
    assert_eq!(
        param(&transport, 0, "metric").as_deref(),
        Some("views,reach,accounts_engaged,total_interactions,profile_views,website_clicks")
    );
}

#[test]
fn get_insights_reads_one_posts_metrics() {
    let mut transport = FakeTransport::answering([(
        200,
        r#"{"data":[{"name":"views","period":"lifetime","values":[{"value":3120}],"title":"Views"},{"name":"profile_activity","period":"lifetime","total_value":{"value":14,"breakdowns":[{"dimension_keys":["action_type"],"results":[{"dimension_values":["BIO_LINK_CLICKED"],"value":9}]}]}}]}"#,
    )]);
    let answer = answer_of("getInsights", &json!({ "mediaId": MEDIA }), &mut transport);
    assert_eq!(
        answer["metrics"][0],
        json!({ "name": "views", "period": "lifetime", "title": "Views", "total": 3120 })
    );
    assert_eq!(answer["mediaId"], MEDIA);
    assert_eq!(answer.get("accountId"), None);
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/17918920912340654/insights"
    );
    assert_eq!(
        param(&transport, 0, "metric").as_deref(),
        Some("views,reach,total_interactions,shares")
    );
    assert_eq!(param(&transport, 0, "period"), None);

    let mut transport = FakeTransport::answering([(200, r#"{"data":[]}"#)]);
    answer_of(
        "getInsights",
        &json!({ "mediaId": MEDIA, "metrics": ["navigation"], "breakdown": ["story_navigation_action_type"], "period": "lifetime" }),
        &mut transport,
    );
    assert_eq!(
        param(&transport, 0, "metric").as_deref(),
        Some("navigation")
    );
    assert_eq!(
        param(&transport, 0, "breakdown").as_deref(),
        Some("story_navigation_action_type")
    );
}

#[test]
fn get_insights_checks_its_input() {
    let many: Vec<String> = (0..31).map(|n| format!("m{n}")).collect();
    for (body, needle) in [
        (json!({ "metrics": [] }), "metrics: name 1 to 30"),
        (json!({ "metrics": many }), "metrics: name 1 to 30"),
        (json!({ "metrics": ["Views"] }), "metrics"),
        (json!({ "metrics": [""] }), "metrics"),
        (json!({ "breakdown": ["age;"] }), "breakdown"),
        (
            json!({ "period": "year" }),
            "period \"year\": use one of day",
        ),
        (json!({ "metricType": "sum" }), "metricType"),
        (json!({ "timeframe": "last_year" }), "timeframe"),
        (
            json!({ "mediaId": MEDIA, "since": "2026-12-01" }),
            "for account insights",
        ),
        (
            json!({ "mediaId": MEDIA, "accountId": ACCOUNT }),
            "for account insights",
        ),
        (
            json!({ "mediaId": MEDIA, "metricType": "time_series" }),
            "for account insights",
        ),
        (
            json!({ "mediaId": MEDIA, "timeframe": "this_week" }),
            "for account insights",
        ),
        (
            json!({ "mediaId": MEDIA, "until": "2026-12-01" }),
            "for account insights",
        ),
        (json!({ "mediaId": "x" }), "mediaId"),
        (json!({ "since": "soon" }), "since"),
    ] {
        refuses("getInsights", &body, needle);
    }
}
