// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;
use std::fmt::Write as _;

use crate::fetch::decode;

const RSS: &str = "<rss><channel><title>T</title><item><title>One</title></item></channel></rss>";
const HTML: &[(&str, &str)] = &[("content-type", "text/html")];

fn feed() -> Response {
    answer(200, &[], RSS)
}

fn moved(to: &str) -> Response {
    answer(302, &[("location", to)], "")
}

#[test]
fn addresses_are_read_over_https() {
    let cases = [
        ("feed://example.com/rss", "https://example.com/rss"),
        ("feed:https://example.com/rss", "https://example.com/rss"),
        ("  example.com  ", "https://example.com/"),
        ("http://example.com:80/x#top", "https://example.com/x"),
        (
            "https://bücher.example/feed",
            "https://xn--bcher-kva.example/feed",
        ),
    ];
    for (given, sent) in cases {
        let mut transport = answering(vec![feed()]);
        let got = ok("readFeed", &json!({ "url": given }), &mut transport);
        assert_eq!(urls(&transport), vec![sent], "{given}");
        assert_eq!(got["feedUrl"], sent);
    }
}

#[test]
fn addresses_the_connector_cannot_reach_are_refused() {
    let cases = [
        ("ftp://example.com/rss", "uses ftp:"),
        ("https://user:pw@example.com/rss", "user name or password"),
        ("https://192.0.2.1/rss", "IP address"),
        ("https://[2001:db8::1]/rss", "IP address"),
        ("https://example.com:8443/rss", "port 8443"),
        ("http://", "is not a URL"),
    ];
    for (given, part) in cases {
        refused("readFeed", &json!({ "url": given }), part);
        refused("findFeeds", &json!({ "url": given }), part);
        refused(
            "latestItems",
            &json!({ "feeds": ["https://example.com/ok", given] }),
            part,
        );
    }
}

#[test]
fn redirects_are_followed_and_checked() {
    let mut transport = answering(vec![
        moved("/v2/feed"),
        answer(308, &[("location", "http://cdn.example.org/f")], ""),
        feed(),
    ]);
    let got = ok(
        "readFeed",
        &json!({ "url": "https://example.com/feed" }),
        &mut transport,
    );
    assert_eq!(
        urls(&transport),
        vec![
            "https://example.com/feed",
            "https://example.com/v2/feed",
            "https://cdn.example.org/f"
        ]
    );
    assert_eq!(got["feedUrl"], "https://cdn.example.org/f");

    let loop_ = (0..=fetch::MAX_REDIRECTS)
        .map(|n| moved(&format!("/r{n}")))
        .collect();
    let text = error_of(call(
        "readFeed",
        &json!({ "url": "https://example.com/r" }),
        &mut answering(loop_),
    ));
    assert!(
        text.contains("https://example.com/r5 is where 5 redirects in a row led"),
        "{text}"
    );

    for (to, part) in [
        (
            "ftp://example.com/x",
            "redirected: ftp://example.com/x uses ftp:",
        ),
        ("http://[x", "which is not a URL"),
    ] {
        let text = error_of(call(
            "readFeed",
            &json!({ "url": "https://example.com/r" }),
            &mut answering(vec![moved(to)]),
        ));
        assert!(text.contains(part), "{to}: {text}");
    }
    // A 3xx with nowhere to go is a refusal.
    let text = error_of(call(
        "readFeed",
        &json!({ "url": "https://example.com/r" }),
        &mut answering(vec![answer(302, &[], "")]),
    ));
    assert!(
        text.contains("example.com answered 302 (GET https://example.com/r)"),
        "{text}"
    );
}

#[test]
fn refusals_show_the_text_of_an_error_page() {
    let page = answer(
        404,
        HTML,
        "<html><head><style>h1{}</style></head><body><h1>Gone</h1><p>Try the archive.</p></body></html>",
    );
    let text = error_of(call(
        "readFeed",
        &json!({ "url": "https://example.com/feed" }),
        &mut answering(vec![page]),
    ));
    assert!(
        text.contains(
            "example.com answered 404: Gone\nTry the archive. (GET https://example.com/feed)"
        ),
        "{text}"
    );
    let long = answer(500, &[], &"x".repeat(400));
    let text = error_of(call(
        "readFeed",
        &json!({ "url": "https://example.com/feed" }),
        &mut answering(vec![long]),
    ));
    assert!(text.contains(&format!("{}…", "x".repeat(300))), "{text}");
}

#[test]
fn bodies_are_decoded_in_their_own_charset() {
    let bytes = |headers: &[(&str, &str)], body: &[u8]| {
        let mut response = answer(200, headers, "");
        response.body = body.to_vec();
        decode(&response)
    };
    assert_eq!(bytes(&[], b"\xEF\xBB\xBFcaf\xC3\xA9"), "café");
    assert_eq!(bytes(&[], b"\xFF\xFEc\x00a\x00f\x00\xE9\x00"), "café");
    assert_eq!(
        bytes(
            &[("content-type", "text/xml; charset=\"iso-8859-1\"")],
            b"caf\xE9"
        ),
        "café"
    );
    assert_eq!(
        bytes(
            &[],
            b"<?xml version='1.0' encoding='windows-1252'?>\x93q\x94"
        ),
        "<?xml version='1.0' encoding='windows-1252'?>“q”"
    );
    assert_eq!(
        bytes(&[], b"<meta charset=shift_jis>\x93\xFA"),
        "<meta charset=shift_jis>日"
    );
    assert_eq!(
        bytes(&[], b"<?xml encoding=\"UTF-16\"?>ok"),
        "<?xml encoding=\"UTF-16\"?>ok"
    );
    assert_eq!(
        bytes(&[], b"<?xml encoding=\"klingon\"?>ok \xFF"),
        "<?xml encoding=\"klingon\"?>ok \u{FFFD}"
    );
    assert_eq!(
        bytes(&[("content-type", "text/xml; charset=")], b"ok"),
        "ok"
    );
}

#[test]
fn pages_lead_to_the_feed_they_advertise() {
    let page = |links: &str| answer(200, HTML, &format!("<html><head>{links}</head></html>"));
    let link = r#"<link rel="alternate" type="application/rss+xml" href="/feed">"#;

    let none = error_of(call(
        "readFeed",
        &json!({ "url": "https://example.com" }),
        &mut answering(vec![page("")]),
    ));
    assert!(
        none.contains("https://example.com/ is a web page that advertises no feed"),
        "{none}"
    );

    let ftp =
        page(r#"<link rel="alternate" type="application/rss+xml" href="ftp://example.com/feed">"#);
    let text = error_of(call(
        "readFeed",
        &json!({ "url": "https://example.com" }),
        &mut answering(vec![ftp]),
    ));
    assert!(
        text.contains(
            "advertises a feed the connector cannot read: ftp://example.com/feed uses ftp:"
        ),
        "{text}"
    );

    let text = error_of(call(
        "readFeed",
        &json!({ "url": "https://example.com" }),
        &mut answering(vec![page(link), page("")]),
    ));
    assert!(
        text.contains(
            "https://example.com/feed, which https://example.com/ advertises as a feed, is not one"
        ),
        "{text}"
    );

    let unchanged = answer(
        304,
        &[("last-modified", "Fri, 18 Dec 2026 16:20:00 GMT")],
        "",
    );
    let mut transport = answering(vec![page(link), unchanged]);
    let got = ok(
        "readFeed",
        &json!({ "url": "https://example.com", "etag": "\"1\"" }),
        &mut transport,
    );
    assert_eq!(got["notModified"], true);
    assert_eq!(got["discoveredFrom"], "https://example.com/");
    assert_eq!(got["etag"], "\"1\"");
    assert_eq!(got["lastModified"], "Fri, 18 Dec 2026 16:20:00 GMT");
    assert_eq!(transport.header(0, "if-none-match"), Some("\"1\""));
    assert_eq!(transport.header(1, "if-none-match"), Some("\"1\""));

    let text = error_of(call(
        "readFeed",
        &json!({ "url": "https://example.com/x" }),
        &mut answering(vec![answer(200, &[], "just text")]),
    ));
    assert!(
        text.contains(
            "https://example.com/x is not an RSS, Atom or JSON feed: it holds no XML, HTML or JSON"
        ),
        "{text}"
    );
}

#[test]
fn find_feeds_resolves_dedupes_and_may_skip_guessing() {
    let page = answer(
        200,
        HTML,
        r#"<head><base href="https://cdn.example.com/b/">
        <link rel="alternate" type="application/rss+xml" href="rss">
        <link rel="alternate" type="application/rss+xml" href="https://cdn.example.com/b/rss">
        <link rel="alternate" type="application/atom+xml" href="http://[bad">
        <link rel="alternate" type="application/feed+json" href="/feed.json" title="JSON"></head>"#,
    );
    let got = ok(
        "findFeeds",
        &json!({ "url": "https://example.com" }),
        &mut answering(vec![page]),
    );
    assert_eq!(
        got["feeds"],
        json!([
            { "url": "https://cdn.example.com/b/rss", "format": "rss", "source": "link" },
            { "url": "https://cdn.example.com/feed.json", "title": "JSON", "format": "jsonfeed", "source": "link" },
        ])
    );

    let empty = answer(200, HTML, "<p>No feeds</p>");
    let mut transport = answering(vec![empty.clone()]);
    let found = ok(
        "findFeeds",
        &json!({ "url": "https://example.com/?x=1", "guess": false }),
        &mut transport,
    );
    assert_eq!(found["feeds"], json!([]));
    assert_eq!(transport.sent.len(), 1);

    let mut transport = answering(vec![empty.clone(), empty.clone(), feed()]);
    let found = ok(
        "findFeeds",
        &json!({ "url": "https://example.com/a/b?x=1" }),
        &mut transport,
    );
    assert_eq!(found["feeds"][0]["url"], "https://example.com/rss");
    let mut transport = FakeTransport::new(
        std::iter::once(Ok(empty))
            .chain((0..GUESSES.len()).map(|_| Err(HttpError::Transport("reset".into())))),
    );
    let found = ok(
        "findFeeds",
        &json!({ "url": "https://example.com" }),
        &mut transport,
    );
    assert_eq!(found["feeds"], json!([]));
    assert_eq!(transport.sent.len(), 1 + GUESSES.len());

    let text = error_of(call(
        "findFeeds",
        &json!({ "url": "https://example.com/x" }),
        &mut answering(vec![answer(200, &[], "{}")]),
    ));
    assert!(text.contains("https://example.com/x is neither a feed nor a web page: it is JSON, but not a JSON Feed"), "{text}");
}

/// An Atom page with `next` and entries dated `days` (2026-12-`day`).
fn page(next: Option<&str>, days: &[u32]) -> Response {
    let next = next.map_or_default(|next| format!(r#"<link rel="next" href="{next}"/>"#));
    let entries = days.iter().fold(String::new(), |mut out, day| {
        let _ = write!(
            out,
            "<entry><title>Day {day}</title><updated>2026-12-{day:02}T00:00:00Z</updated></entry>"
        );
        out
    });
    answer(
        200,
        &[],
        &format!(r#"<feed xmlns="http://www.w3.org/2005/Atom">{next}{entries}</feed>"#),
    )
}

#[test]
fn paged_feeds_stop_where_they_should() {
    let read = |input: Value, answers: Vec<Response>| {
        let mut transport = answering(answers);
        let got = call("readFeed", &input, &mut transport);
        (got, transport.sent.len())
    };
    // Back to the first page: a loop.
    let (got, sent) = read(
        json!({ "url": "https://example.com/f", "pages": 5 }),
        vec![page(Some("?p=2"), &[18]), page(Some("/f"), &[17])],
    );
    let got = structured_of(&got.unwrap());
    assert_eq!(
        (sent, got["matched"].as_u64(), got.get("next")),
        (2, Some(2), None)
    );
    // No next page.
    let (got, sent) = read(
        json!({ "url": "https://example.com/f", "pages": 3 }),
        vec![page(None, &[18])],
    );
    assert_eq!(
        (sent, structured_of(&got.unwrap())["matched"].as_u64()),
        (1, Some(1))
    );
    // One page asked for: the next one is shown.
    let (got, _) = read(
        json!({ "url": "https://example.com/f" }),
        vec![page(Some("?p=2"), &[18])],
    );
    assert_eq!(
        structured_of(&got.unwrap())["next"],
        "https://example.com/f?p=2"
    );
    // A next page that cannot be read, or is no feed.
    let (got, _) = read(
        json!({ "url": "https://example.com/f", "pages": 2 }),
        vec![page(Some("ftp://example.com/2"), &[18])],
    );
    assert!(
        error_of(got)
            .contains("the feed's next page cannot be read: ftp://example.com/2 uses ftp:")
    );
    let (got, _) = read(
        json!({ "url": "https://example.com/f", "pages": 2 }),
        vec![page(Some("http://[x"), &[18])],
    );
    assert!(error_of(got).contains("the feed's next page cannot be read: invalid IPv6 address"));
    let (got, _) = read(
        json!({ "url": "https://example.com/f", "pages": 2 }),
        vec![page(Some("?p=2"), &[18]), answer(200, HTML, "<p>hi</p>")],
    );
    assert!(
        error_of(got).contains("https://example.com/f?p=2, the feed's next page, is not a feed")
    );
    // JSON Feed's next_url.
    let json_page = answer(
        200,
        &[],
        r#"{"next_url": "https://example.com/2.json", "items": [{"id": "a", "date_published": "2026-12-18T00:00:00Z"}]}"#,
    );
    let (got, sent) = read(
        json!({ "url": "https://example.com/1.json", "pages": 2 }),
        vec![json_page, page(None, &[17])],
    );
    assert_eq!(
        (sent, structured_of(&got.unwrap())["matched"].as_u64()),
        (2, Some(2))
    );
}

#[test]
fn content_comes_as_text_or_as_published() {
    let feed = r"<rss><channel><item><title>A</title><description>&lt;p&gt;Short&lt;/p&gt;</description>
        <content:encoded><![CDATA[<p>Long &amp; full</p>]]></content:encoded></item>
        <item><title>B</title></item></channel></rss>";
    let read = |content: &str| {
        let mut transport = answering(vec![answer(200, &[], feed)]);
        ok(
            "readFeed",
            &json!({ "url": "https://example.com/f", "content": content }),
            &mut transport,
        )["items"]
            .clone()
    };
    assert_eq!(read("html")[0]["content"], "<p>Long &amp; full</p>");
    assert_eq!(read("text")[0]["content"], "Long & full");
    assert_eq!(read("none")[0].get("content"), None);
    assert_eq!(read("text")[0]["summary"], "Short");
    assert_eq!(read("text")[1], json!({ "title": "B" }));
}

#[test]
fn latest_items_report_each_feed() {
    let feeds = json!({
        "feeds": [
            { "url": "https://a.example.com/feed", "lastModified": "Fri, 18 Dec 2026 16:20:00 GMT" },
            "https://b.example.com/feed",
        ],
        "contains": "one",
    });
    let mut transport = FakeTransport::new([
        Ok(feed()),
        Err(HttpError::Transport("connection reset".into())),
    ]);
    let got = ok("latestItems", &feeds, &mut transport);
    assert_eq!(
        transport.header(0, "if-modified-since"),
        Some("Fri, 18 Dec 2026 16:20:00 GMT")
    );
    assert_eq!(got["matched"], 1);
    assert_eq!(got["items"][0]["feed"], "T");
    assert_eq!(got["feeds"][0]["items"], 1);
    assert_eq!(
        got["feeds"][0]["lastModified"],
        "Fri, 18 Dec 2026 16:20:00 GMT"
    );
    assert_eq!(got["feeds"][1]["status"], "error");
    assert!(
        got["feeds"][1]["error"]
            .as_str()
            .unwrap()
            .contains("connection reset")
    );
}
