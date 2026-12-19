// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use super::{
    answering, call, error_of, fails_at_every_step, ok, path_of, query_text, refused, upstream_of,
};

fn ranks() -> Value {
    json!({
        "start_date": "2026-12-15T00:00:00", "end_date": "2026-12-17T00:00:00",
        "dates": ["2026-12-15T00:00:00", "2026-12-16T00:00:00", "2026-12-17T00:00:00"],
        "data": [
            {
                "country": "US", "product_id": 280402920612_u64,
                "category": { "store": "apple", "store_id": 1, "device": "handheld", "device_id": 1, "name": "Productivity", "subtype": "free", "id": 6007, "parent_id": 25204 },
                "positions": [42, 35, null], "deltas": [-3, 7]
            },
            { "country": "GB", "product_id": 1, "category": {}, "positions": [null], "deltas": [null] }
        ]
    })
}

#[test]
fn get_ranks_reads_a_series_per_app_country_and_chart() {
    let mut transport = answering(&[ranks()]);
    let body = json!({
        "products": [280402920612_u64, 1], "countries": ["us", "gb"], "start": "2026-12-15",
        "end": "2026-12-17", "granularity": "hourly", "top": 100, "timeZone": "utc"
    });
    let answer = ok("getRanks", &body, &mut transport);
    assert_eq!(
        path_of(&transport, 0),
        "ranks/280402920612%3B1/hourly/2026-12-15/2026-12-17".replace("%3B", ";")
    );
    assert_eq!(
        query_text(&transport, 0),
        "countries=US,GB&filter=100&tz=utc"
    );
    assert_eq!(answer["count"], 2);
    assert_eq!(answer["granularity"], "hourly");
    assert_eq!(answer["dates"].as_array().unwrap().len(), 3);
    assert_eq!(
        answer["series"][0],
        json!({
            "productId": 280402920612_u64, "country": "US",
            "category": { "categoryId": 6007, "name": "Productivity", "store": "apple", "device": "handheld", "subtype": "free", "parentId": 25204 },
            "position": 35, "delta": 7, "best": 35, "positions": [42, 35, null], "deltas": [-3, 7]
        })
    );
    assert_eq!(
        answer["series"][1],
        json!({ "productId": 1, "country": "GB", "category": {}, "positions": [null], "deltas": [null] })
    );

    let mut odd = ranks();
    odd["data"][0]["deltas"] = json!([]);
    odd["data"][0]["positions"] = json!([5]);
    let mut transport = answering(&[odd]);
    let answer = ok(
        "getRanks",
        &json!({ "products": [1], "countries": [] }),
        &mut transport,
    );
    assert_eq!(
        path_of(&transport, 0),
        "ranks/1/daily/2026-12-13/2026-12-19"
    );
    assert_eq!(query_text(&transport, 0), "countries=US&filter=400");
    assert_eq!(answer["series"][0]["delta"], Value::Null);

    let mut transport = answering(&[json!({})]);
    let answer = ok(
        "getRanks",
        &json!({ "products": [1], "start": "yesterday", "timeZone": "user" }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "start": "2026-12-18", "end": "2026-12-19", "granularity": "daily", "dates": [], "count": 0, "series": [] })
    );
    let mut transport = answering(&[json!({})]);
    ok(
        "getRanks",
        &json!({ "products": [1], "end": "-1", "timeZone": "est" }),
        &mut transport,
    );
    assert_eq!(
        path_of(&transport, 0),
        "ranks/1/daily/2026-12-12/2026-12-18"
    );
}

#[test]
fn get_ranks_refuses_what_it_cannot_ask_for() {
    refused(
        "getRanks",
        &json!({ "products": [] }),
        "products takes 1 to 20",
    );
    let many = (1..=21).collect::<Vec<u64>>();
    refused(
        "getRanks",
        &json!({ "products": many }),
        "products takes 1 to 20",
    );
    refused(
        "getRanks",
        &json!({ "products": [1], "start": "2026-12-19", "end": "2026-12-01" }),
        "start 2026-12-19 is after end 2026-12-01",
    );
    refused(
        "getRanks",
        &json!({ "products": [1], "start": "soon" }),
        "start \"soon\"",
    );
    refused(
        "getRanks",
        &json!({ "products": [1], "end": "soon" }),
        "end \"soon\"",
    );
    refused(
        "getRanks",
        &json!({ "products": [1], "top": 1001 }),
        "top must be",
    );
    refused(
        "getRanks",
        &json!({ "products": [1], "countries": ["USA"] }),
        "two-letter",
    );
    fails_at_every_step("getRanks", &json!({ "products": [1] }), &[ranks()]);
}

fn snapshot() -> Value {
    json!({
        "page_count": 2, "page_start": 10, "total_count": 400, "country": "US",
        "category": { "store": "apple", "store_id": 1, "device": "Handheld", "device_id": 1, "name": "Productivity", "subtype": "Free", "id": 6007 },
        "timestamp": "2026-12-19T07:00:00",
        "entries": [
            { "id": 336744124021_u64, "name": "ChatGPT", "developer": "OpenAI", "store": "apple", "type": "app", "source": null },
            { "id": 40373226012_u64, "name": "Gmail", "developer": "Google", "store": "apple", "type": "app" }
        ]
    })
}

fn categories() -> Value {
    json!({
        "6007": { "id": 6007, "store": "apple", "device": "handheld", "subcategories": ["free"], "parent_id": 25204, "name": "Productivity" },
        "6008": { "id": 6008, "store": "apple", "device": "tablet", "subcategories": ["free"], "parent_id": 25204, "name": "Productivity" },
        "42": { "id": 42, "store": "google_play", "device": "handheld", "parent_id": 102, "name": "Games/Puzzle" },
        "43": { "id": 43, "store": "google_play", "device": "handheld", "parent_id": 102, "name": "Games/Puzzle Adventure" },
        "99": { "store": "roku", "device": "tv", "name": "Odd" }
    })
}

#[test]
fn get_top_charts_reads_a_chart_by_category_id_or_name() {
    let mut transport = answering(&[snapshot()]);
    let body = json!({ "country": "us", "category": 6007, "chart": "topGrossing", "hour": "2026-12-18T14", "count": 2, "offset": 10 });
    let answer = ok("getTopCharts", &body, &mut transport);
    assert_eq!(
        path_of(&transport, 0),
        "ranks/snapshots/2026-12-18T14/US/6007/topgrossing"
    );
    assert_eq!(query_text(&transport, 0), "count=2&start=10");
    assert_eq!(answer["chart"], "topgrossing");
    assert_eq!(answer["total"], 400);
    assert_eq!(answer["category"]["categoryId"], 6007);
    assert_eq!(
        answer["apps"][0],
        json!({ "rank": 11, "productId": 336744124021_u64, "name": "ChatGPT", "developer": "OpenAI", "store": "apple", "type": "app" })
    );
    assert_eq!(answer["apps"][1]["rank"], 12);

    let mut transport = answering(&[categories(), json!({ "entries": [{ "id": 1 }] })]);
    let body = json!({ "country": "US", "category": "productivity", "store": "Apple", "device": "handheld", "chart": "paid", "offset": 5 });
    let answer = ok("getTopCharts", &body, &mut transport);
    assert_eq!(path_of(&transport, 0), "data/categories");
    assert_eq!(
        path_of(&transport, 1),
        "ranks/snapshots/current/US/6007/paid"
    );
    assert_eq!(
        answer["apps"][0]["rank"], 6,
        "ranked from the offset when the page start is missing"
    );

    let mut transport = answering(&[categories(), json!({})]);
    ok(
        "getTopCharts",
        &json!({ "country": "US", "category": "puzzle" }),
        &mut transport,
    );
    assert_eq!(path_of(&transport, 1), "ranks/snapshots/current/US/42/free");

    let mut transport = answering(&[json!({})]);
    let answer = ok(
        "getTopCharts",
        &json!({ "country": "US", "category": " 71 " }),
        &mut transport,
    );
    assert_eq!(path_of(&transport, 0), "ranks/snapshots/current/US/71/free");
    assert_eq!(
        answer,
        json!({ "category": {}, "chart": "free", "count": 0, "apps": [] })
    );
    fails_at_every_step(
        "getTopCharts",
        &json!({ "country": "US", "category": "Games/Puzzle" }),
        &[categories(), snapshot()],
    );
}

#[test]
fn a_category_name_must_name_one_category() {
    let mut transport = answering(&[categories()]);
    let message = error_of(call(
        "getTopCharts",
        &json!({ "country": "US", "category": "Productivity" }),
        &mut transport,
    ));
    assert_eq!(
        message,
        "several categories are named \"Productivity\": give category as an id, or narrow by \
         store and device: 6007 (apple handheld Productivity), 6008 (apple tablet Productivity)"
    );
    let mut transport = answering(&[categories()]);
    let message = error_of(call(
        "getTopCharts",
        &json!({ "country": "US", "category": "Games", "store": "google_play" }),
        &mut transport,
    ));
    assert_eq!(
        message,
        "no store category is named \"Games\": did you mean 42 (google_play handheld Games/Puzzle), \
         43 (google_play handheld Games/Puzzle Adventure)"
    );
    let mut transport = answering(&[categories()]);
    let message = error_of(call(
        "getTopCharts",
        &json!({ "country": "US", "category": "Weather" }),
        &mut transport,
    ));
    assert_eq!(message, "no store category is named \"Weather\"");
    let mut transport = answering(&[categories()]);
    let message = upstream_of(call(
        "getTopCharts",
        &json!({ "country": "US", "category": "odd" }),
        &mut transport,
    ));
    assert!(message.contains("a category without an id"), "{message}");

    refused(
        "getTopCharts",
        &json!({ "country": "USA", "category": 1 }),
        "two-letter",
    );
    for hour in [
        "2026-12-18",
        "2026-12-18 14",
        "2026-12-18T25",
        "2026-13-18T14",
    ] {
        refused(
            "getTopCharts",
            &json!({ "country": "US", "category": 1, "hour": hour }),
            "is not an hour",
        );
    }
    refused(
        "getTopCharts",
        &json!({ "country": "US", "category": 1, "count": 0 }),
        "count must be",
    );
    refused(
        "getTopCharts",
        &json!({ "country": "US", "category": 1, "offset": 1000 }),
        "offset must be",
    );
}

fn keywords() -> Value {
    json!({
        "metadata": { "resultset": { "count": 100, "page": 1, "total_count": 3, "total_pages": 1 } },
        "results": [
            { "keyword_id": "00f2", "keyword_term": "key finder", "position": 3, "delta": 2, "starting_position": 5, "last_change": "2026-12-18T10:00:00", "popularity": 41, "competitiveness": 63, "num_apps": 212 },
            { "keyword_id": "1a7c", "keyword_term": "lost keys", "position": 41, "delta": -6, "popularity": 22, "num_apps": 154 },
            { "keyword_id": "5e0b", "keyword_term": "bluetooth tracker", "position": null, "delta": null, "popularity": 55 }
        ]
    })
}

#[test]
fn get_keyword_ranks_reads_tracked_keywords_with_a_summary() {
    let mut transport = answering(&[keywords()]);
    let body = json!({ "productId": 280402920612_u64, "country": "us", "device": "tablet", "start": "2026-12-06", "end": "2026-12-19", "granularity": "hourly", "page": 2, "count": 50 });
    let answer = ok("getKeywordRanks", &body, &mut transport);
    assert_eq!(path_of(&transport, 0), "aso");
    assert_eq!(
        query_text(&transport, 0),
        "group_by=keyword&products=280402920612&countries=US&start_date=2026-12-06&end_date=2026-12-19\
         &granularity=hourly&normalize=true&device=tablet&page=2&count=50"
    );
    assert_eq!(answer["total"], 3);
    assert_eq!(answer["pages"], 1);
    assert_eq!(answer["page"], 2);
    assert_eq!(answer["count"], 3);
    assert_eq!(
        answer["summary"],
        json!({ "ranked": 2, "unranked": 1, "top5": 1, "top25": 1, "top100": 2, "averagePosition": 22.0, "movedUp": 1, "movedDown": 1 })
    );
    assert_eq!(
        answer["keywords"][0],
        json!({ "keywordId": "00f2", "keyword": "key finder", "position": 3, "delta": 2, "startingPosition": 5, "lastChange": "2026-12-18T10:00:00", "popularity": 41, "competitiveness": 63, "appsRanking": 212 })
    );
    assert_eq!(
        answer["keywords"][2],
        json!({ "keywordId": "5e0b", "keyword": "bluetooth tracker", "popularity": 55 })
    );

    let mut transport = answering(&[json!({})]);
    let answer = ok(
        "getKeywordRanks",
        &json!({ "productId": 1, "country": "GB", "device": "handheld" }),
        &mut transport,
    );
    assert!(
        query_text(&transport, 0)
            .contains("start_date=2026-12-13&end_date=2026-12-19&granularity=daily")
    );
    assert!(query_text(&transport, 0).contains("device=handheld&page=1&count=100"));
    assert_eq!(answer["summary"]["averagePosition"], Value::Null);
    assert_eq!(answer["count"], 0);

    refused(
        "getKeywordRanks",
        &json!({ "productId": 1, "country": "US", "start": "2026-11-01" }),
        "daily keyword ranks cover less than 31 days",
    );
    refused(
        "getKeywordRanks",
        &json!({ "productId": 1, "country": "US", "granularity": "hourly", "start": "2026-12-01" }),
        "hourly keyword ranks cover less than 14 days",
    );
    refused(
        "getKeywordRanks",
        &json!({ "productId": 1, "country": "U" }),
        "two-letter",
    );
    refused(
        "getKeywordRanks",
        &json!({ "productId": 1, "country": "US", "page": 0 }),
        "page must be",
    );
    refused(
        "getKeywordRanks",
        &json!({ "productId": 1, "country": "US", "count": 501 }),
        "count must be",
    );
    refused(
        "getKeywordRanks",
        &json!({ "productId": 1, "country": "US", "end": "2026-12-01", "start": "2026-12-02" }),
        "is after end",
    );
    fails_at_every_step(
        "getKeywordRanks",
        &json!({ "productId": 1, "country": "US" }),
        &[keywords()],
    );
}

#[test]
fn get_featured_reads_one_app_placements_or_a_summary() {
    let full = json!({
        "187899": {
            "country": "AR", "viewed_from": "Desktop", "crumbs": ["what's hot"],
            "base_category": { "store": "apple", "store_id": 1, "device": "Handheld", "name": "Games/Family", "subtype": "Paid", "id": 7009 },
            "start_date": "2026-12-01T00:00:00", "end_date": "2026-12-02T00:00:00",
            "highest_position": 56, "lowest_position": 60,
            "positions": [{ "start": "2026-12-01T00:00:00", "end": "2026-12-02T00:00:00", "position": 56 }]
        },
        "note": "not a placement"
    });
    let mut transport = answering(&[full]);
    let body = json!({ "productId": 5923605, "countries": ["ar", "us"], "start": "2026-12-01", "end": "2026-12-18" });
    let answer = ok("getFeatured", &body, &mut transport);
    assert_eq!(
        path_of(&transport, 0),
        "featured/full/5923605/2026-12-01/2026-12-18"
    );
    assert_eq!(query_text(&transport, 0), "countries=AR,US");
    assert_eq!(answer["view"], "placements");
    assert_eq!(answer["count"], 1);
    assert_eq!(
        answer["placements"][0],
        json!({
            "featuredCategoryId": "187899", "country": "AR", "viewedFrom": "Desktop", "path": ["what's hot"],
            "start": "2026-12-01T00:00:00", "end": "2026-12-02T00:00:00", "highestPosition": 56, "lowestPosition": 60,
            "positions": [{ "start": "2026-12-01T00:00:00", "end": "2026-12-02T00:00:00", "position": 56 }],
            "category": { "categoryId": 7009, "name": "Games/Family", "store": "apple", "device": "Handheld", "subtype": "Paid" }
        })
    );

    let mut transport = answering(&[json!([])]);
    let answer = ok(
        "getFeatured",
        &json!({ "productId": 1, "countries": [] }),
        &mut transport,
    );
    assert_eq!(
        path_of(&transport, 0),
        "featured/full/1/2026-11-20/2026-12-19"
    );
    assert_eq!(query_text(&transport, 0), "");
    assert_eq!(answer["count"], 0);

    let summary = json!({
        "5923605": { "product_id": 5923605, "start": "2026-06-22T00:00:00", "end": "2026-12-09T00:00:00", "countries": ["ID"], "paths": [["apple", "Unknown", "Handheld", "Paid", "Games/Family"]] }
    });
    let mut transport = answering(&[summary]);
    let answer = ok(
        "getFeatured",
        &json!({ "products": [5923605, 6567539], "start": "-60" }),
        &mut transport,
    );
    assert_eq!(
        path_of(&transport, 0),
        "featured/summary/2026-10-20/2026-12-19"
    );
    assert_eq!(query_text(&transport, 0), "products=5923605;6567539");
    assert_eq!(
        answer,
        json!({
            "view": "summary", "start": "2026-10-20", "end": "2026-12-19", "count": 1,
            "products": [{ "productId": 5923605, "start": "2026-06-22T00:00:00", "end": "2026-12-09T00:00:00", "countries": ["ID"], "paths": [["apple", "Unknown", "Handheld", "Paid", "Games/Family"]] }]
        })
    );
    let mut transport = answering(&[json!({})]);
    ok("getFeatured", &json!({ "products": [] }), &mut transport);
    assert_eq!(query_text(&transport, 0), "");

    refused(
        "getFeatured",
        &json!({ "productId": 1, "products": [2] }),
        "give productId for one app",
    );
    refused(
        "getFeatured",
        &json!({ "countries": ["US"] }),
        "countries goes with productId",
    );
    refused(
        "getFeatured",
        &json!({ "productId": 1, "countries": ["USA"] }),
        "two-letter",
    );
    refused("getFeatured", &json!({ "start": "soon" }), "start \"soon\"");
    fails_at_every_step("getFeatured", &json!({ "productId": 1 }), &[json!({})]);
    fails_at_every_step("getFeatured", &json!({}), &[json!({})]);
}
