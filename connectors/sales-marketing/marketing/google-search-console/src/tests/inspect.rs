// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use super::{API, call, call_with, invalid_of, refusal, sites_answer, structured_of};

fn indexed() -> String {
    json!({ "inspectionResult": {
        "inspectionResultLink": "https://search.google.com/search-console/inspect?id=1",
        "indexStatusResult": {
            "verdict": "PASS", "coverageState": "Submitted and indexed", "robotsTxtState": "ALLOWED",
            "indexingState": "INDEXING_ALLOWED", "lastCrawlTime": "2026-12-16T11:02:45Z",
            "pageFetchState": "SUCCESSFUL", "googleCanonical": "https://www.example.com/pricing",
            "userCanonical": "https://www.example.com/pricing", "sitemap": ["https://www.example.com/sitemap.xml"],
            "referringUrls": ["https://www.example.com/"], "crawledAs": "MOBILE"
        },
        "richResultsResult": { "verdict": "PASS", "detectedItems": [] },
        "ampResult": { "verdict": "PASS" },
        "mobileUsabilityResult": { "verdict": "PASS" }
    } })
    .to_string()
}

#[test]
fn inspect_urls_flattens_the_index_status() {
    let answer = indexed();
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let body = json!({ "urls": [" https://www.example.com/pricing "], "site": "sc-domain:example.com", "languageCode": "de-CH" });
    let out = structured_of(&call("inspectUrls", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/v1/urlInspection/index:inspect")
    );
    assert_eq!(
        transport.body(0),
        json!({ "inspectionUrl": "https://www.example.com/pricing", "siteUrl": "sc-domain:example.com", "languageCode": "de-CH" })
    );
    assert_eq!(
        out,
        json!({ "results": [{
            "url": "https://www.example.com/pricing", "site": "sc-domain:example.com",
            "verdict": "PASS", "coverageState": "Submitted and indexed", "indexingState": "INDEXING_ALLOWED",
            "pageFetchState": "SUCCESSFUL", "robotsTxtState": "ALLOWED", "crawledAs": "MOBILE",
            "lastCrawlTime": "2026-12-16T11:02:45Z", "googleCanonical": "https://www.example.com/pricing",
            "userCanonical": "https://www.example.com/pricing", "sitemaps": ["https://www.example.com/sitemap.xml"],
            "referringUrls": ["https://www.example.com/"],
            "richResults": { "verdict": "PASS", "detectedItems": [] },
            "amp": { "verdict": "PASS" }, "mobileUsability": { "verdict": "PASS" },
            "link": "https://search.google.com/search-console/inspect?id=1"
        }], "failed": 0 })
    );
}

#[test]
fn inspect_urls_finds_the_property_covering_each_url() {
    let refused = refusal(
        429,
        "Quota exceeded for quota metric 'Inspections per day'.",
    );
    let mut transport = FakeTransport::answering([
        (200, sites_answer().as_str()),
        (200, "{}"),
        (200, "{}"),
        (429, refused.as_str()),
    ]);
    let body = json!({ "urls": [
        "https://SHOP.example.com/cart",
        "http://blog.example.com/a",
        "https://example.com/",
        "https://www.example.org/",
        "https://elsewhere.test/"
    ] });
    let out = structured_of(&call("inspectUrls", &body, &mut transport).unwrap());
    let sites: Vec<Value> = transport.sent[1..]
        .iter()
        .enumerate()
        .map(|(i, _)| transport.body(i + 1)["siteUrl"].clone())
        .collect();
    assert_eq!(
        sites,
        [
            json!("https://shop.example.com/"),
            json!("sc-domain:example.com"),
            json!("sc-domain:example.com")
        ]
    );
    assert_eq!(out["failed"], 3);
    assert_eq!(
        out["results"][2]["error"],
        "Google Search Console answered 429: Quota exceeded for quota metric 'Inspections per day'."
    );
    for unknown in [3, 4] {
        assert_eq!(
            out["results"][unknown],
            json!({ "url": body["urls"][unknown], "error": "none of your verified properties covers this URL: pass site, or add and verify one" })
        );
    }
}

#[test]
fn inspect_urls_uses_the_site_input_and_finds_a_loose_one() {
    let settings = FakeSettings::new([("site", "shop.example.com")]);
    let mut transport = FakeTransport::answering([(200, sites_answer().as_str()), (200, "{}")]);
    let body = json!({ "urls": ["https://shop.example.com/a"], "site": " " });
    let out = structured_of(&call_with("inspectUrls", &body, &mut transport, &settings).unwrap());
    assert_eq!(out["results"][0]["site"], "https://shop.example.com/");
}

#[test]
fn inspect_urls_refuses_what_google_would_before_sending() {
    let cases = [
        (json!({ "urls": [] }), "at least one URL"),
        (
            json!({ "urls": ["www.example.com/a"] }),
            "not a web address",
        ),
        (json!({ "urls": ["https://a b"] }), "not a web address"),
        (
            json!({ "urls": vec!["https://a.com/"; 21] }),
            "at most 20 URLs",
        ),
    ];
    for (body, expected) in cases {
        let message = invalid_of(call("inspectUrls", &body, &mut FakeTransport::default()));
        assert!(message.contains(expected), "{body}: {message}");
    }
}

#[test]
fn inspect_urls_stops_when_the_named_property_is_not_found() {
    let mut transport = FakeTransport::answering([(200, sites_answer().as_str())]);
    let body = json!({ "urls": ["https://example.net/a"], "site": "example.net" });
    let message = invalid_of(call("inspectUrls", &body, &mut transport));
    assert!(
        message.starts_with("no property matches \"example.net\""),
        "{message}"
    );
}
