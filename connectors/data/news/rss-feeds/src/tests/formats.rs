// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::feed::{Body, Enclosure, parse};

fn base() -> Url {
    Url::parse("https://example.com/blog/feed.xml").unwrap()
}

/// The feed `text` is.
fn read(text: &str) -> Feed {
    match parse(text, &base(), false) {
        Parsed::Feed(feed) => feed,
        other => panic!("not a feed: {other:?}"),
    }
}

fn enclosure(
    url: &str,
    mime: Option<&str>,
    length: Option<u64>,
    duration: Option<u64>,
) -> Enclosure {
    Enclosure {
        url: url.to_owned(),
        mime: mime.map(str::to_owned),
        length,
        duration,
    }
}

#[test]
fn what_is_no_feed_says_what_it_is() {
    let other = |text: &str, html: bool| match parse(text, &base(), html) {
        Parsed::Other(why) => why,
        found => panic!("{text}: {found:?}"),
    };
    assert_eq!(
        other("{\"title\": 1}", false),
        "it is JSON, but not a JSON Feed (no items)"
    );
    assert!(other("{nope", false).starts_with("it is JSON that could not be read"));
    assert_eq!(other("plain words", false), "it holds no XML, HTML or JSON");
    assert_eq!(
        other("<opml/>", false),
        "its root element is <opml>, not <rss>, <rdf:RDF> or <feed>"
    );
    assert_eq!(parse("plain words", &base(), true), Parsed::Page);
    assert_eq!(parse("<div>hi</div>", &base(), true), Parsed::Page);
    assert_eq!(
        parse("\u{feff}<BODY>hi</BODY>", &base(), false),
        Parsed::Page
    );
}

#[test]
fn rss_takes_what_feeds_put_in_place_of_links_and_dates() {
    let feed = read(
        r#"<rss version="0.91" xmlns:media="http://search.yahoo.com/mrss/" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
        <channel>
          <dc:title>Fallback title</dc:title>
          <atom:link rel="alternate" href="/home"/>
          <atom:link rel="prev-archive" href="2026-11.xml"/>
          <image><url>/logo.png</url></image>
          <dc:language>fr</dc:language>
          <dc:date>2026-12-01T00:00:00Z</dc:date>
          <item>
            <guid>https://example.com/p/1</guid>
            <media:thumbnail url=""/>
            <media:group>
              <media:content url="https://cdn.example.com/v.mp4" type="video/mp4" fileSize="10" duration="61"/>
              <media:content url="https://cdn.example.com/still.jpg" medium="image"/>
            </media:group>
            <enclosure url="https://cdn.example.com/v.mp4" type="video/mp4"/>
            <enclosure type="audio/mpeg"/>
          </item>
          <item xml:base="https://other.example.org/dir/">
            <guid isPermaLink="false">https://example.com/p/2</guid>
            <atom:link href="two.html"/>
            <atom:published>2026-12-02T10:00:00Z</atom:published>
            <atom:updated>2026-12-03T10:00:00Z</atom:updated>
            <media:content url="pic.png" type="image/png"/>
            <author>ada@example.com (Ada)</author>
            <dc:creator>ada@example.com (Ada)</dc:creator>
          </item>
          <item><guid>not-a-link</guid><itunes:image href="cover.jpg"/></item>
        </channel></rss>"#,
    );
    assert_eq!(feed.format, "rss0.91");
    assert_eq!(feed.title.as_deref(), Some("Fallback title"));
    assert_eq!(feed.link.as_deref(), Some("https://example.com/home"));
    assert_eq!(
        feed.next.as_deref(),
        Some("https://example.com/blog/2026-11.xml")
    );
    assert_eq!(feed.image.as_deref(), Some("https://example.com/logo.png"));
    assert_eq!(feed.language.as_deref(), Some("fr"));
    assert_eq!(feed.updated, Some(1_796_083_200));
    let [first, second, third] = feed.items.as_slice() else {
        panic!("three items")
    };
    assert_eq!(first.link.as_deref(), Some("https://example.com/p/1"));
    assert_eq!(
        first.image.as_deref(),
        Some("https://cdn.example.com/still.jpg")
    );
    assert_eq!(
        first.enclosures,
        vec![enclosure(
            "https://cdn.example.com/v.mp4",
            Some("video/mp4"),
            None,
            None
        )]
    );
    assert_eq!(
        second.link.as_deref(),
        Some("https://other.example.org/dir/two.html")
    );
    assert_eq!(second.id.as_deref(), Some("https://example.com/p/2"));
    assert_eq!(second.published, Some(1_796_205_600));
    assert_eq!(second.updated, Some(1_796_292_000));
    assert_eq!(
        second.image.as_deref(),
        Some("https://other.example.org/dir/pic.png")
    );
    assert_eq!(second.authors, vec!["ada@example.com (Ada)"]);
    assert_eq!(third.link, None);
    assert_eq!(third.id.as_deref(), Some("not-a-link"));
    assert_eq!(
        third.image.as_deref(),
        Some("https://example.com/blog/cover.jpg")
    );
}

#[test]
fn rss_090_and_items_outside_a_channel() {
    let feed = read(
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://my.netscape.com/rdf/simple/0.9/" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
        <channel><title>Old</title><link>https://example.com/</link><itunes:image href="https://example.com/art.png"/></channel>
        <image><url>https://example.com/root.png</url></image>
        <item rdf:about="https://example.com/a"><title>A</title></item>
        </rdf:RDF>"#,
    );
    assert_eq!(feed.format, "rss0.90");
    assert_eq!(feed.image.as_deref(), Some("https://example.com/root.png"));
    assert_eq!(feed.items[0].link.as_deref(), Some("https://example.com/a"));
    assert_eq!(feed.items[0].id.as_deref(), Some("https://example.com/a"));
    let bare = read(r"<rss><item><title>Loose</title></item></rss>");
    assert_eq!(bare.format, "rss2.0");
    assert_eq!(bare.items[0].title.as_deref(), Some("Loose"));
    let art = read(
        r#"<rss xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"><channel><itunes:image href="art.png"/></channel></rss>"#,
    );
    assert_eq!(
        art.image.as_deref(),
        Some("https://example.com/blog/art.png")
    );
}

#[test]
fn atom_03_and_atom_details() {
    let feed = read(
        r#"<feed version="0.3" xmlns="http://purl.org/atom/ns#">
        <title mode="escaped" type="text/html">&lt;b&gt;Old&lt;/b&gt; Atom</title>
        <tagline>Since 2004</tagline>
        <modified>2005-01-01T00:00:00Z</modified>
        <icon>/favicon.ico</icon>
        <author><name>Feed Author</name></author>
        <entry>
          <title>First</title>
          <issued>2004-12-31T10:00:00Z</issued>
          <content type="application/xhtml+xml"><p>No div</p></content>
          <author>Plain Name</author>
          <link rel="enclosure" href="/a.mp3" type="audio/mpeg" length="12"/>
          <link rel="enclosure" href=""/>
        </entry>
        <entry>
          <title type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml">An <em>xhtml</em> title</div></title>
          <content src="https://example.com/full" type="text/html"/>
          <summary>Short</summary>
          <dc:subject>Tagged</dc:subject>
        </entry>
        </feed>"#,
    );
    assert_eq!(feed.format, "atom0.3");
    assert_eq!(feed.title.as_deref(), Some("Old Atom"));
    assert_eq!(feed.description.as_deref(), Some("Since 2004"));
    assert_eq!(feed.updated, Some(1_104_537_600));
    assert_eq!(
        feed.image.as_deref(),
        Some("https://example.com/favicon.ico")
    );
    let [first, second] = feed.items.as_slice() else {
        panic!("two entries")
    };
    assert_eq!(first.published, Some(1_104_487_200));
    assert_eq!(
        first.content,
        Some(Body {
            html: true,
            text: "<p>No div</p>".to_owned()
        })
    );
    assert_eq!(first.authors, vec!["Plain Name"]);
    assert_eq!(
        first.enclosures,
        vec![enclosure(
            "https://example.com/a.mp3",
            Some("audio/mpeg"),
            Some(12),
            None
        )]
    );
    assert_eq!(second.title.as_deref(), Some("An xhtml title"));
    assert_eq!(second.content, None, "content by src is not read");
    assert_eq!(
        second.summary.as_ref().map(Body::plain).as_deref(),
        Some("Short")
    );
    assert_eq!(second.authors, vec!["Feed Author"]);
    assert_eq!(second.categories, vec!["Tagged"]);
    let bare = read("<feed><entry><title> </title></entry></feed>");
    assert_eq!(bare.format, "atom1.0");
    assert_eq!(bare.items[0].title, None);
}

#[test]
fn json_feed_10_and_odd_items() {
    let feed = read(
        r#"{
          "version": "https://jsonfeed.org/version/1",
          "title": "One",
          "favicon": "/favicon.png",
          "author": {"name": "Solo"},
          "next_url": "?page=2",
          "items": [
            {"id": 7, "external_url": "https://elsewhere.example/x", "banner_image": "/b.png",
             "attachments": [{"mime_type": "audio/mpeg"}, {"url": "/ep.mp3", "duration_in_seconds": 600}],
             "authors": [{"name": "Own"}, {"url": "https://nameless.example"}]},
            {"url": "/post", "tags": ["a", 3, "a"]},
            "not an item"
          ]
        }"#,
    );
    assert_eq!(feed.format, "jsonfeed1.0");
    assert_eq!(
        feed.image.as_deref(),
        Some("https://example.com/favicon.png")
    );
    assert_eq!(
        feed.next.as_deref(),
        Some("https://example.com/blog/feed.xml?page=2")
    );
    let [first, second] = feed.items.as_slice() else {
        panic!("two items")
    };
    assert_eq!(first.id.as_deref(), Some("7"));
    assert_eq!(first.link.as_deref(), Some("https://elsewhere.example/x"));
    assert_eq!(first.image.as_deref(), Some("https://example.com/b.png"));
    assert_eq!(first.authors, vec!["Own"]);
    assert_eq!(
        first.enclosures,
        vec![enclosure(
            "https://example.com/ep.mp3",
            None,
            None,
            Some(600)
        )]
    );
    assert_eq!(second.id.as_deref(), Some("https://example.com/post"));
    assert_eq!(second.authors, vec!["Solo"]);
    assert_eq!(second.categories, vec!["a"]);
    assert_eq!(read(r#"{"items": []}"#).format, "jsonfeed1.0");
}

#[test]
fn links_that_do_not_resolve_stay_as_written() {
    let feed = read("<rss><channel><link>http://[nope</link></channel></rss>");
    assert_eq!(feed.link.as_deref(), Some("http://[nope"));
}
