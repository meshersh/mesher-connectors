// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{answering, call, fails_at_every_step, ok, pairs_of, path_of, refused};

/// Quickstats as the docs show them, cut.
fn quickstats() -> Value {
    json!({
        "data": {
            "metrics": {},
            "host_metadata": { "subdomain_handling": true },
            "stats": {
                "people": 180292,
                "read": 41159,
                "engaged_time": {
                    "breaks": [0, 15, 30],
                    "num_values": 180292,
                    "median": 30,
                    "hist": [42734, 43671, 20854],
                    "avg": 61.403,
                    "sum": 11070442
                },
                "platform": { "a": 0, "d": 143512, "m": 34354, "t": 0 },
                "toppages": [{ "path": "example.com/", "visitors": 43984 }]
            }
        }
    })
}

fn referrers() -> Value {
    json!({ "referrers": { "Twitter": 3, "Google Search": 3120, "Facebook": 1240 } })
}

fn geo() -> Value {
    json!({
        "geo": {
            "regions": { "US-NY": 288, "ES-29": 188 },
            "countries": { "ES": 265, "US": 1696 },
            "cities": { "Madrid": 162, "London": 175 },
            "metro_codes": { "511": 157, "501": 334 }
        }
    })
}

#[test]
fn the_overview_fetches_every_part_in_order() {
    let mut transport = answering(&[quickstats(), referrers(), geo()]);
    let answer = ok("getLiveOverview", &json!({ "limit": 2 }), &mut transport);
    assert_eq!(
        answer,
        json!({
            "host": "example.com",
            "overview": {
                "people": 180292,
                "read": 41159,
                "engaged_time": { "median": 30, "avg": 61.403, "sum": 11070442, "count": 180292 },
                "platform": { "a": 0, "d": 143512, "m": 34354, "t": 0 },
                "toppages": [{ "path": "example.com/", "visitors": 43984 }]
            },
            "referrers": [
                { "referrer": "Google Search", "concurrents": 3120 },
                { "referrer": "Facebook", "concurrents": 1240 },
                { "referrer": "Twitter", "concurrents": 3 }
            ],
            "geo": {
                "countries": [
                    { "name": "US", "concurrents": 1696 },
                    { "name": "ES", "concurrents": 265 }
                ],
                "regions": [
                    { "name": "US-NY", "concurrents": 288 },
                    { "name": "ES-29", "concurrents": 188 }
                ],
                "cities": [
                    { "name": "London", "concurrents": 175 },
                    { "name": "Madrid", "concurrents": 162 }
                ],
                "metroCodes": [
                    { "name": "501", "concurrents": 334 },
                    { "name": "511", "concurrents": 157 }
                ]
            }
        })
    );
    assert_eq!(
        path_of(&transport, 0),
        "https://api.chartbeat.com/live/quickstats/v4/"
    );
    assert_eq!(
        pairs_of(&transport, 0),
        ["host=example.com", "all_platforms=1", "loyalty=1"]
    );
    assert_eq!(
        path_of(&transport, 1),
        "https://api.chartbeat.com/live/referrers/v3/"
    );
    assert_eq!(pairs_of(&transport, 1), ["host=example.com", "limit=2"]);
    assert_eq!(
        path_of(&transport, 2),
        "https://api.chartbeat.com/live/top_geo/v1/"
    );
    assert_eq!(pairs_of(&transport, 2), ["host=example.com", "limit=2"]);
}

#[test]
fn a_page_or_section_narrows_the_parts_that_take_it() {
    let mut transport = answering(&[quickstats(), referrers()]);
    let body = json!({
        "host": "example.com",
        "path": " example.com/news/a.html ",
        "section": "news",
        "sections": ["referrers", "overview", "overview"]
    });
    let answer = ok("getLiveOverview", &body, &mut transport);
    assert_eq!(transport.sent.len(), 2);
    assert!(answer.get("geo").is_none());
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "path=example.com/news/a.html",
            "section=news",
            "all_platforms=1",
            "loyalty=1"
        ]
    );
    assert_eq!(
        pairs_of(&transport, 1),
        [
            "host=example.com",
            "path=example.com/news/a.html",
            "limit=10"
        ]
    );
}

#[test]
fn odd_live_answers_still_read() {
    let mut transport = answering(&[json!({ "people": 4 }), json!({}), json!({ "geo": null })]);
    let answer = ok("getLiveOverview", &json!({}), &mut transport);
    assert_eq!(answer["overview"], json!({ "people": 4 }));
    assert_eq!(answer["referrers"], json!([]));
    assert_eq!(answer["geo"]["countries"], json!([]));
}

#[test]
fn overview_input_is_checked_first() {
    refused(
        "getLiveOverview",
        &json!({ "sections": [] }),
        "sections is empty",
    );
    refused(
        "getLiveOverview",
        &json!({ "limit": 0 }),
        "limit must be from 1 to 100",
    );
    refused("getLiveOverview", &json!({ "path": " " }), "path is empty");
    refused(
        "getLiveOverview",
        &json!({ "section": "" }),
        "section is empty",
    );
    refused(
        "getLiveOverview",
        &json!({ "sections": ["pages"] }),
        "unknown variant",
    );
}

#[test]
fn the_overview_stops_where_chartbeat_does() {
    fails_at_every_step(
        "getLiveOverview",
        &json!({}),
        &[quickstats(), referrers(), geo()],
    );
}

/// A top page as the docs show it, cut.
fn top_page() -> Value {
    json!({
        "stats": {
            "people": 6523,
            "engaged_time": {
                "breaks": [0, 15],
                "num_values": 6523,
                "median": 45,
                "hist": [1, 2],
                "avg": 71.2,
                "sum": 464438
            },
            "toprefs": [{ "visitors": 2210, "domain": "Google Search" }]
        },
        "title": "Storm warning issued for the coast",
        "host": "example.com",
        "authors": ["kim lee"],
        "path": "example.com/2026/12/19/news/storm-warning.html",
        "sections": ["news", "weather"]
    })
}

#[test]
fn top_pages_carry_their_concurrents_and_summaries() {
    let mut transport = answering(&[json!({ "pages": [top_page(), "odd", { "title": "x" }] })]);
    let body = json!({ "limit": 1, "sections": ["news", " politics "] });
    let answer = ok("getLiveTopPages", &body, &mut transport);
    assert_eq!(
        answer["pages"][0],
        json!({
            "stats": {
                "people": 6523,
                "engaged_time": { "median": 45, "avg": 71.2, "sum": 464438, "count": 6523 },
                "toprefs": [{ "visitors": 2210, "domain": "Google Search" }]
            },
            "title": "Storm warning issued for the coast",
            "host": "example.com",
            "authors": ["kim lee"],
            "path": "example.com/2026/12/19/news/storm-warning.html",
            "sections": ["news", "weather"],
            "concurrents": 6523
        })
    );
    assert_eq!(answer["pages"][1], "odd");
    assert_eq!(
        answer["pages"][2],
        json!({ "title": "x", "concurrents": null })
    );
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "limit=1",
            "section=news,politics",
            "all_platforms=1",
            "loyalty=1",
            "types=1"
        ]
    );
}

#[test]
fn top_pages_take_every_option() {
    let mut transport = answering(&[json!({ "pages": [] })]);
    let body = json!({
        "host": "example.com",
        "limit": 500,
        "sortBy": "engaged_time",
        "authors": ["kim lee", "joe"],
        "minConcurrents": 50,
        "recirculation": true
    });
    ok("getLiveTopPages", &body, &mut transport);
    assert_eq!(
        pairs_of(&transport, 0),
        [
            "host=example.com",
            "limit=500",
            "author=kim lee,joe",
            "exclude_people=50",
            "sort_by=engaged_time",
            "now_on=1",
            "all_platforms=1",
            "loyalty=1",
            "types=1"
        ]
    );
    for (sort, param) in [
        ("concurrents", None),
        ("new", Some("new")),
        ("returning", Some("returning")),
        ("social", Some("social")),
        ("links", Some("links")),
        ("internal", Some("internal")),
        ("direct", Some("direct")),
        ("search", Some("search")),
    ] {
        let mut transport = answering(&[json!({ "pages": [] })]);
        let body = json!({ "sortBy": sort, "recirculation": false });
        ok("getLiveTopPages", &body, &mut transport);
        let pairs = pairs_of(&transport, 0);
        let sent = pairs.iter().find_map(|pair| pair.strip_prefix("sort_by="));
        assert_eq!(sent, param, "{sort}");
        assert!(!pairs.contains(&"now_on=1".to_owned()));
    }
}

#[test]
fn top_pages_input_is_checked_first() {
    refused(
        "getLiveTopPages",
        &json!({ "limit": 501 }),
        "limit must be from 1 to 500",
    );
    refused(
        "getLiveTopPages",
        &json!({ "sections": [" "] }),
        "sections is empty",
    );
    refused(
        "getLiveTopPages",
        &json!({ "authors": [""] }),
        "authors is empty",
    );
    refused(
        "getLiveTopPages",
        &json!({ "minConcurrents": 0 }),
        "minConcurrents must be from 1",
    );
    refused(
        "getLiveTopPages",
        &json!({ "sortBy": "views" }),
        "unknown variant",
    );
    let mut transport = FakeTransport::default();
    assert!(call("getLiveTopPages", &json!({ "limit": -1 }), &mut transport).is_err());
}
