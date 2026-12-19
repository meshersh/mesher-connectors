// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::{API, call, invalid_of, refusal, sites_answer, structured_of};

#[test]
fn list_sites_gives_each_property_its_kind() {
    let answer = json!({ "siteEntry": [
        { "siteUrl": "sc-domain:example.com", "permissionLevel": "SITE_OWNER" },
        { "siteUrl": "https://shop.example.com/", "permissionLevel": "SITE_FULL_USER" },
        { "siteUrl": "sc-creator-profile:abc", "permissionLevel": "SITE_OWNER",
          "platformProperty": { "platform": "YOUTUBE", "handle": "@acme" } }
    ] })
    .to_string();
    let mut transport = FakeTransport::answering([(200, answer.as_str())]);
    let out = structured_of(&call("listSites", &json!({}), &mut transport).unwrap());
    assert_eq!(transport.sent[0].url, format!("{API}/webmasters/v3/sites"));
    assert_eq!(
        out,
        json!({ "sites": [
            { "siteUrl": "sc-domain:example.com", "permissionLevel": "SITE_OWNER", "kind": "domain" },
            { "siteUrl": "https://shop.example.com/", "permissionLevel": "SITE_FULL_USER", "kind": "urlPrefix" },
            { "siteUrl": "sc-creator-profile:abc", "permissionLevel": "SITE_OWNER", "kind": "platform",
              "platform": "YOUTUBE", "handle": "@acme" }
        ] })
    );
}

#[test]
fn list_sites_searches_addresses_ignoring_case() {
    for (search, count) in [("SHOP", 1), ("example", 3), ("  ", 3), ("nothing", 0)] {
        let mut transport = FakeTransport::answering([(200, sites_answer().as_str())]);
        let out = structured_of(
            &call("listSites", &json!({ "search": search }), &mut transport).unwrap(),
        );
        assert_eq!(out["sites"].as_array().unwrap().len(), count, "{search}");
    }
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let out = structured_of(&call("listSites", &json!({}), &mut transport).unwrap());
    assert_eq!(out, json!({ "sites": [] }));
}

#[test]
fn manage_sites_adds_and_removes_each_and_reports_the_result() {
    let after = json!({ "siteEntry": [
        { "siteUrl": "sc-domain:example.net", "permissionLevel": "SITE_OWNER" },
        { "siteUrl": "https://www.example.com/blog/", "permissionLevel": "SITE_UNVERIFIED_USER" }
    ] })
    .to_string();
    let gone = refusal(404, "Not Found");
    let mut transport = FakeTransport::answering([
        (204, ""),
        (200, ""),
        (204, ""),
        (404, gone.as_str()),
        (200, after.as_str()),
    ]);
    let body = json!({
        "add": [" Example.NET ", "https://www.example.com/blog/", "http://new.example.com"],
        "remove": ["sc-domain:old.example.com"]
    });
    let out = structured_of(&call("manageSites", &body, &mut transport).unwrap());
    let sent: Vec<(Method, &str)> = transport
        .sent
        .iter()
        .map(|r| (r.method, r.url.as_str()))
        .collect();
    let sites = format!("{API}/webmasters/v3/sites");
    assert_eq!(
        sent,
        [
            (
                Method::Put,
                format!("{sites}/sc-domain%3Aexample.net").as_str()
            ),
            (
                Method::Put,
                format!("{sites}/https%3A%2F%2Fwww.example.com%2Fblog%2F").as_str()
            ),
            (
                Method::Put,
                format!("{sites}/http%3A%2F%2Fnew.example.com%2F").as_str()
            ),
            (
                Method::Delete,
                format!("{sites}/sc-domain%3Aold.example.com").as_str()
            ),
            (Method::Get, sites.as_str()),
        ]
    );
    assert_eq!(
        out["results"],
        json!([
            { "siteUrl": "sc-domain:example.net", "action": "added", "ok": true, "permissionLevel": "SITE_OWNER" },
            { "siteUrl": "https://www.example.com/blog/", "action": "added", "ok": true, "permissionLevel": "SITE_UNVERIFIED_USER" },
            { "siteUrl": "http://new.example.com/", "action": "added", "ok": true },
            { "siteUrl": "sc-domain:old.example.com", "action": "removed", "ok": false,
              "error": "Google Search Console answered 404: Not Found" }
        ])
    );
    assert_eq!(out["failed"], 1);
    assert_eq!(out["sites"][0]["kind"], "domain");
}

#[test]
fn manage_sites_refuses_what_google_would_before_sending() {
    let cases = [
        (json!({}), "nothing to change"),
        (json!({ "add": [], "remove": [] }), "nothing to change"),
        (json!({ "add": ["sc-domain:"] }), "not a domain property"),
        (
            json!({ "add": ["sc-domain:a.com/x"] }),
            "not a domain property",
        ),
        (json!({ "add": ["https://"] }), "not a web address"),
        (json!({ "add": ["ftp://example.com"] }), "not a web address"),
        (json!({ "remove": ["localhost"] }), "is not a property"),
        (json!({ "remove": [""] }), "is not a property"),
        (json!({ "remove": ["a.com/path"] }), "is not a property"),
        (json!({ "add": vec!["a.com"; 21] }), "at most 20 properties"),
    ];
    for (body, expected) in cases {
        let message = invalid_of(call("manageSites", &body, &mut FakeTransport::default()));
        assert!(message.contains(expected), "{body}: {message}");
    }
}
