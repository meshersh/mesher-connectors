// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{BASE, call, invalid_of, structured_of};

const CURRENCY: &str =
    r#"{"results":[{"customer":{"resourceName":"customers/1234567890","currencyCode":"USD"}}]}"#;

#[test]
fn ideas_from_keywords_come_with_volumes_and_bids_in_currency_units() {
    let ideas = r#"{"results":[
        {"text":"running shoes","keywordIdeaMetrics":{"avgMonthlySearches":"246000","competition":"HIGH","competitionIndex":"100",
          "lowTopOfPageBidMicros":"930000","highTopOfPageBidMicros":"2870000","averageCpcMicros":"1420000"}},
        {"text":"running shoe sale"},
        {"text":"third"}],
        "totalSize":"1873"}"#;
    let mut transport = FakeTransport::answering([(200, CURRENCY), (200, ideas)]);
    let body = json!({ "keywords": ["running shoes", " "], "language": "1000", "geoTargets": ["2840", "geoTargetConstants/2276"],
        "network": "GOOGLE_SEARCH_AND_PARTNERS", "limit": 2, "includeAdultKeywords": true });
    let answer = call("keywordIdeas", &body, &mut transport).unwrap();

    assert_eq!(
        transport.body(0)["query"],
        "SELECT customer.currency_code FROM customer"
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{BASE}/customers/1234567890:generateKeywordIdeas")
    );
    assert_eq!(
        transport.body(1),
        json!({ "keywordSeed": { "keywords": ["running shoes"] }, "language": "languageConstants/1000",
            "geoTargetConstants": ["geoTargetConstants/2840", "geoTargetConstants/2276"],
            "keywordPlanNetwork": "GOOGLE_SEARCH_AND_PARTNERS", "pageSize": 2, "includeAdultKeywords": true })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "customerId": "1234567890", "currencyCode": "USD", "ideas": [
            { "text": "running shoes", "avgMonthlySearches": 246_000, "competition": "HIGH", "competitionIndex": 100,
              "lowTopOfPageBid": 0.93, "highTopOfPageBid": 2.87, "averageCpc": 1.42 },
            { "text": "running shoe sale", "avgMonthlySearches": 0 }
        ], "totalSize": 1873 })
    );
}

#[test]
fn each_seed_goes_where_the_api_wants_it() {
    for (body, seed) in [
        (
            json!({ "url": "https://example.com/a" }),
            json!({ "urlSeed": { "url": "https://example.com/a" } }),
        ),
        (
            json!({ "url": "https://example.com/a", "keywords": ["a"] }),
            json!({ "keywordAndUrlSeed": { "keywords": ["a"], "url": "https://example.com/a" } }),
        ),
        (
            json!({ "site": "www.example.com", "url": " " }),
            json!({ "siteSeed": { "site": "www.example.com" } }),
        ),
    ] {
        let mut transport = FakeTransport::answering([(200, r#"{"results":[{}]}"#), (200, "{}")]);
        let answer = call("keywordIdeas", &body, &mut transport).unwrap();
        let mut expected = seed;
        expected["keywordPlanNetwork"] = json!("GOOGLE_SEARCH");
        expected["pageSize"] = json!(50);
        assert_eq!(transport.body(1), expected);
        assert_eq!(
            structured_of(&answer),
            json!({ "customerId": "1234567890", "ideas": [] }),
            "no currency without one in the row"
        );
    }
}

#[test]
fn refuses_seeds_and_targets_the_api_would_refuse() {
    let many: Vec<Value> = (0..21).map(|n| json!(format!("k{n}"))).collect();
    for (body, message) in [
        (json!({}), "give keywords, a url or a site to start from"),
        (
            json!({ "site": "a.com", "keywords": ["a"] }),
            "site takes no keywords or url",
        ),
        (json!({ "keywords": many }), "at most 20 keywords"),
        (
            json!({ "keywords": ["a"], "geoTargets": ["1","2","3","4","5","6","7","8","9","10","11"] }),
            "at most 10 geoTargets",
        ),
        (
            json!({ "keywords": ["a"], "limit": 0 }),
            "limit must be 1 to 1000",
        ),
        (
            json!({ "keywords": ["a"], "language": "English" }),
            "language \"English\" is not an id: digits only",
        ),
        (
            json!({ "keywords": ["a"], "geoTargets": ["US"] }),
            "geoTargets \"US\" is not an id: digits only",
        ),
    ] {
        assert_eq!(
            invalid_of(call("keywordIdeas", &body, &mut FakeTransport::default())),
            message,
        );
    }
}
