// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::{API, call, invalid_of, one_site, refusal, structured_of};

const SITE: &str = "sc-domain%3Aexample.com";

#[test]
fn list_sitemaps_gives_counts_as_numbers() {
    let answer = json!({ "sitemap": [
        { "path": "https://www.example.com/sitemap.xml", "type": "SITEMAP", "isSitemapsIndex": true,
          "isPending": false, "lastSubmitted": "2026-12-01T09:12:00.000Z", "lastDownloaded": "2026-12-18T02:40:11.000Z",
          "errors": "0", "warnings": "2",
          "contents": [{ "type": "WEB", "submitted": "1840", "indexed": "0" }, { "type": "IMAGE", "submitted": 512 }, { "type": "VIDEO" }] },
        { "path": "https://www.example.com/odd.xml", "errors": "many" }
    ] })
    .to_string();
    let mut transport =
        FakeTransport::answering([(200, one_site().as_str()), (200, answer.as_str())]);
    let out = structured_of(&call("listSitemaps", &json!({}), &mut transport).unwrap());
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/webmasters/v3/sites/{SITE}/sitemaps")
    );
    assert_eq!(
        out,
        json!({ "site": "sc-domain:example.com", "sitemaps": [
            { "path": "https://www.example.com/sitemap.xml", "type": "SITEMAP", "isSitemapsIndex": true,
              "isPending": false, "lastSubmitted": "2026-12-01T09:12:00.000Z", "lastDownloaded": "2026-12-18T02:40:11.000Z",
              "errors": 0, "warnings": 2,
              "contents": [{ "type": "WEB", "submitted": 1840 }, { "type": "IMAGE", "submitted": 512 }, { "type": "VIDEO" }] },
            { "path": "https://www.example.com/odd.xml", "errors": "many" }
        ] })
    );
}

#[test]
fn list_sitemaps_reads_one_index() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let body = json!({ "site": "sc-domain:example.com", "sitemapIndex": "https://www.example.com/sitemap.xml" });
    let out = structured_of(&call("listSitemaps", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/webmasters/v3/sites/{SITE}/sitemaps?sitemapIndex=https%3A%2F%2Fwww.example.com%2Fsitemap.xml"
        )
    );
    assert_eq!(out["sitemaps"], json!([]));
    let message = invalid_of(call(
        "listSitemaps",
        &json!({ "sitemapIndex": "sitemap.xml" }),
        &mut FakeTransport::default(),
    ));
    assert!(message.contains("sitemapIndex"), "{message}");
}

#[test]
fn manage_sitemaps_submits_and_deletes_each_then_lists_them() {
    let after =
        json!({ "sitemap": [{ "path": "https://www.example.com/news.xml", "isPending": true }] })
            .to_string();
    let refused = refusal(403, "Forbidden");
    let mut transport = FakeTransport::answering([
        (204, ""),
        (403, refused.as_str()),
        (204, ""),
        (200, after.as_str()),
    ]);
    let body = json!({
        "site": "sc-domain:example.com",
        "submit": [" https://www.example.com/news.xml", "https://other.example/s.xml"],
        "delete": ["https://www.example.com/old.xml"]
    });
    let out = structured_of(&call("manageSitemaps", &body, &mut transport).unwrap());
    let base = format!("{API}/webmasters/v3/sites/{SITE}/sitemaps");
    let sent: Vec<(Method, &str)> = transport
        .sent
        .iter()
        .map(|r| (r.method, r.url.as_str()))
        .collect();
    assert_eq!(
        sent,
        [
            (
                Method::Put,
                format!("{base}/https%3A%2F%2Fwww.example.com%2Fnews.xml").as_str()
            ),
            (
                Method::Put,
                format!("{base}/https%3A%2F%2Fother.example%2Fs.xml").as_str()
            ),
            (
                Method::Delete,
                format!("{base}/https%3A%2F%2Fwww.example.com%2Fold.xml").as_str()
            ),
            (Method::Get, base.as_str()),
        ]
    );
    assert_eq!(
        out,
        json!({
            "site": "sc-domain:example.com",
            "results": [
                { "sitemap": "https://www.example.com/news.xml", "action": "submitted", "ok": true },
                { "sitemap": "https://other.example/s.xml", "action": "submitted", "ok": false,
                  "error": "Google Search Console answered 403: Forbidden" },
                { "sitemap": "https://www.example.com/old.xml", "action": "deleted", "ok": true }
            ],
            "failed": 1,
            "sitemaps": [{ "path": "https://www.example.com/news.xml", "isPending": true }]
        })
    );
}

#[test]
fn manage_sitemaps_refuses_what_google_would_before_sending() {
    let cases = [
        (json!({}), "nothing to change"),
        (json!({ "submit": ["/sitemap.xml"] }), "not a web address"),
        (json!({ "delete": ["https:///x.xml"] }), "not a web address"),
        (
            json!({ "submit": vec!["https://a.com/s.xml"; 21] }),
            "at most 20 sitemaps",
        ),
    ];
    for (body, expected) in cases {
        let message = invalid_of(call("manageSitemaps", &body, &mut FakeTransport::default()));
        assert!(message.contains(expected), "{body}: {message}");
    }
}
