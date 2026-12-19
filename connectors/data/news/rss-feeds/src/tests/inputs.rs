// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn input_that_cannot_work_is_refused_before_anything_is_sent() {
    let url = "https://example.com/feed";
    let many: Vec<String> = (0..=MAX_FEEDS)
        .map(|n| format!("https://example.com/{n}"))
        .collect();
    let cases = [
        ("readFeed", json!({}), "missing field `url`"),
        (
            "readFeed",
            json!({ "url": url, "since": "soon" }),
            "since \"soon\" is no date",
        ),
        (
            "readFeed",
            json!({ "url": url, "until": "later" }),
            "until \"later\" is no date",
        ),
        (
            "readFeed",
            json!({ "url": url, "since": "2026-12-18", "until": "2026-12-17" }),
            "until is before since",
        ),
        (
            "readFeed",
            json!({ "url": url, "limit": 0 }),
            "limit must be 1 to 500",
        ),
        (
            "readFeed",
            json!({ "url": url, "limit": 501 }),
            "limit must be 1 to 500",
        ),
        (
            "readFeed",
            json!({ "url": url, "pages": 0 }),
            "pages must be 1 to 10",
        ),
        (
            "readFeed",
            json!({ "url": url, "pages": 11 }),
            "pages must be 1 to 10",
        ),
        (
            "readFeed",
            json!({ "url": url, "content": "full" }),
            "unknown variant `full`",
        ),
        (
            "latestItems",
            json!({ "feeds": [] }),
            "feeds must list 1 to 25 feeds",
        ),
        (
            "latestItems",
            json!({ "feeds": many }),
            "feeds must list 1 to 25 feeds",
        ),
        (
            "latestItems",
            json!({ "feeds": [url], "limit": 0 }),
            "limit must be 1 to 500",
        ),
        (
            "latestItems",
            json!({ "feeds": [{ "url": url, "nope": 1 }] }),
            "did not match any variant",
        ),
        (
            "findFeeds",
            json!({ "url": url, "guess": "yes" }),
            "invalid type",
        ),
    ];
    for (tool, body, part) in cases {
        refused(tool, &body, part);
    }
}

#[test]
fn dates_and_text_pick_items() {
    let feed = r"<rss><channel>
        <item><title>Old news</title><pubDate>Mon, 30 Nov 2026 10:00:00 GMT</pubDate></item>
        <item><title>Undated</title></item>
        <item><title>New</title><category>Releases</category><pubDate>Fri, 18 Dec 2026 10:00:00 GMT</pubDate></item>
        <item><title>Mid</title><description>A release note</description><pubDate>Thu, 10 Dec 2026 10:00:00 GMT</pubDate></item>
        </channel></rss>";
    let titles = |input: Value| {
        let mut transport = answering(vec![answer(200, &[], feed)]);
        let mut body = json!({ "url": "https://example.com/feed" });
        body.as_object_mut()
            .unwrap()
            .extend(input.as_object().unwrap().clone());
        let answer = ok("readFeed", &body, &mut transport);
        let titles: Vec<String> = answer["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["title"].as_str().unwrap().to_owned())
            .collect();
        (
            answer["matched"].as_u64().unwrap(),
            answer["truncated"].as_bool().unwrap(),
            titles,
        )
    };
    assert_eq!(
        titles(json!({})),
        (
            4,
            false,
            vec![
                "New".into(),
                "Mid".into(),
                "Old news".into(),
                "Undated".into()
            ]
        )
    );
    assert_eq!(
        titles(json!({ "since": "2026-12-01" })),
        (2, false, vec!["New".into(), "Mid".into()])
    );
    assert_eq!(
        titles(json!({ "until": "2026-12-10T10:00:00Z" })),
        (2, false, vec!["Mid".into(), "Old news".into()])
    );
    assert_eq!(
        titles(json!({ "since": "10daysAgo", "until": "yesterday" })),
        (1, false, vec!["Mid".into()])
    );
    assert_eq!(
        titles(json!({ "contains": "RELEASE" })),
        (2, false, vec!["New".into(), "Mid".into()])
    );
    assert_eq!(
        titles(json!({ "contains": "  " , "limit": 1 })),
        (4, true, vec!["New".into()])
    );
}
