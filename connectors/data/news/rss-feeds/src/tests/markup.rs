// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::xml::{Token, parse, tokens, unescape};

fn root(text: &str) -> xml::Element {
    parse(text).expect("a root element")
}

#[test]
fn tokens_skip_comments_declarations_and_instructions() {
    let text = "<?xml version=\"1.0\"?><!DOCTYPE rss [<!ENTITY x \"y\">]><!-- note --><a><![CDATA[<b>&amp;</b>]]></a>";
    assert_eq!(
        tokens(text),
        vec![
            Token::Start {
                name: "a",
                attrs: vec![],
                empty: false
            },
            Token::Text("<b>&amp;</b>".to_owned()),
            Token::End("a"),
        ]
    );
    // What never ends runs to the end.
    assert_eq!(tokens("x<!-- open"), vec![Token::Text("x".to_owned())]);
    assert_eq!(tokens("<!DOCTYPE html"), vec![]);
    assert_eq!(
        tokens("<![CDATA[open"),
        vec![Token::Text("open".to_owned())]
    );
}

#[test]
fn tokens_read_attributes_leniently() {
    let text = "<a href=/x title='it''s' data-x = \"1&amp;2\" checked / = b><br/><i";
    assert_eq!(
        tokens(text),
        vec![
            Token::Start {
                name: "a",
                attrs: vec![
                    ("href", "/x".to_owned()),
                    ("title", "it".to_owned()),
                    ("'s'", String::new()),
                    ("data-x", "1&2".to_owned()),
                    ("checked", String::new()),
                    ("b", String::new()),
                ],
                empty: false,
            },
            Token::Start {
                name: "br",
                attrs: vec![],
                empty: true
            },
            Token::Start {
                name: "i",
                attrs: vec![],
                empty: false
            },
        ]
    );
    // A `<` that starts no tag is text.
    assert_eq!(
        tokens("1 < 2 <3"),
        vec![
            Token::Text("1 ".to_owned()),
            Token::Text("<".to_owned()),
            Token::Text(" 2 ".to_owned()),
            Token::Text("<".to_owned()),
            Token::Text("3".to_owned()),
        ]
    );
}

#[test]
fn the_tree_forgives_bad_nesting_and_resolves_prefixes() {
    let tree = root(
        "text before<rss xmlns:x=\"urn:x\"><channel><x:a>1</x:a><dc:creator>Ada</dc:creator>\
         <y:b>2</y:b></nope><item><title>T</channel></rss>",
    );
    let channel = tree.find(&[""], "channel").unwrap();
    assert_eq!(channel.find(&["urn:x"], "a").unwrap().text(), "1");
    assert_eq!(channel.find(&[feed::DC], "creator").unwrap().text(), "Ada");
    assert_eq!(
        channel.find(&["y"], "b").unwrap().text(),
        "2",
        "an unknown prefix stands for itself"
    );
    let item = channel.find(&[""], "item").unwrap();
    assert_eq!(item.text(), "T", "closed with the channel");
    assert_eq!(parse("only text"), None);
    assert_eq!(parse(""), None);
    // Unclosed to the end.
    assert_eq!(root("<a><b>x").find(&[""], "b").unwrap().text(), "x");
}

#[test]
fn markup_is_written_back_with_local_names() {
    let tree =
        root("<div xmlns:h=\"urn:h\"><h:p class='a\"b'>1 &lt; 2 &amp; <em>3</em></h:p></div>");
    assert_eq!(
        tree.markup(),
        "<p class=\"a&quot;b\">1 &lt; 2 &amp; <em>3</em></p>"
    );
    assert_eq!(tree.text(), "1 < 2 & 3");
}

#[test]
fn references_are_resolved_and_unknown_ones_kept() {
    assert_eq!(
        unescape("&#65;&#x42;&#X43;&eacute;&nbsp;&hellip;&amp;"),
        "ABCé\u{a0}…&"
    );
    assert_eq!(
        unescape("&#xZZ; &#12a; &#xD800; &bogus; & a &"),
        "&#xZZ; &#12a; &#xD800; &bogus; & a &"
    );
    let long = format!("&{};", "x".repeat(40));
    assert_eq!(unescape(&long), long);
    assert_eq!(unescape("&é;"), "&é;");
}

#[test]
fn html_turns_into_text() {
    let text = html::to_text(
        "<p>One&nbsp;&amp;  two</p><script>if (a < b) { x() }</script><style>p{}</style>\
         <script/><ul><li>Three</li><LI>Four</li></ul>Five<br>Six",
    );
    assert_eq!(text, "One & two\nThree\nFour\nFive\nSix");
    assert_eq!(
        html::to_text("<noscript><p>hidden</p></noscript>shown"),
        "shown"
    );
    assert_eq!(
        html::to_text("<p>a\r\nwrapped\nline</p><p>next</p>"),
        "a wrapped line\nnext"
    );
}

#[test]
fn pages_advertise_feeds() {
    let found = html::discover(
        "<html><head><title>\n  My   site </title><title>Second</title>\
         <base href=\"https://cdn.example.com/blog/\"><base href=\"/ignored/\">\
         <LINK REL=\"Alternate feed\" TYPE=\"Application/RSS+XML; charset=utf-8\" HREF=\"rss.xml\">\
         <link rel=\"alternate\" type=\"application/feed+json\" href=\"/feed.json\" title=\"\">\
         <link rel=\"alternate\" type=\"application/atom+xml\">\
         <link rel=\"alternate\" type=\"text/html\" href=\"/fr/\">\
         <link rel=\"alternate\" type=\"application/json\" href=\"/wp-json/\">\
         <link type=\"application/rss+xml\" href=\"/no-rel\">\
         <link rel=\"alternate\" href=\"/no-type\">\
         </head></html>",
    );
    assert_eq!(found.title.as_deref(), Some("My site"));
    assert_eq!(found.base.as_deref(), Some("https://cdn.example.com/blog/"));
    let feeds: Vec<_> = found
        .feeds
        .iter()
        .map(|feed| (feed.href.as_str(), feed.kind, feed.title.clone()))
        .collect();
    assert_eq!(
        feeds,
        vec![("rss.xml", "rss", None), ("/feed.json", "json", None)]
    );
    assert_eq!(html::discover("<title> </title>").title, None);
}

#[test]
fn dates_are_read_leniently() {
    let at = |text: &str| date::parse(text).map(date::format);
    let cases = [
        (
            "Sat, 07 Sep 2002 00:00:01 GMT",
            Some("2002-09-07T00:00:01Z"),
        ),
        ("07 Sep 2002 00:00:01 +0200", Some("2002-09-06T22:00:01Z")),
        (
            "Thu, Dec 17 2026 08:00 -05:30",
            Some("2026-12-17T13:30:00Z"),
        ),
        ("17 December 26 08:00:00 EDT", Some("2026-12-17T12:00:00Z")),
        ("17 Dec 99", Some("1999-12-17T00:00:00Z")),
        ("17 Dec 2026 08:00:00 XYZ", Some("2026-12-17T08:00:00Z")),
        ("17 Dec 2026 08:00:00 +01:00", Some("2026-12-17T07:00:00Z")),
        (
            "2026-12-17T08:00:00.123+01:00",
            Some("2026-12-17T07:00:00Z"),
        ),
        ("2026-12-17", Some("2026-12-17T00:00:00Z")),
        ("2026-13-01", None),
        ("32 Dec 2026", None),
        ("Dec 2026", None),
        ("17 Dec", None),
        ("17 Dec 2026 25:00", None),
        ("17 Dec 2026 08:xx", None),
        ("17 Dec 2026 08", None),
        ("17 Dec 2026 08:00:xx", None),
        ("17 Dec 2026 xx:00", None),
        ("17 Dec 2026 08:00 +5", None),
        ("17 Dec 2026 08:00 +ab:cd", None),
        ("17 Dec 2026 08:00 -01xx", None),
        ("17 Dec 20x6", None),
        ("someday", None),
        ("Dec", None),
        ("Dec x 2026", None),
        ("", None),
    ];
    for (text, expected) in cases {
        assert_eq!(at(text).as_deref(), expected, "{text}");
    }
    assert_eq!(date::format(-1), "1969-12-31T23:59:59Z");
}

#[test]
fn moments_take_the_forms_agents_write() {
    let cases = [
        ("24hoursAgo", Some(NOW - 86_400)),
        ("2daysAgo", Some(1_797_465_600)),
        ("today", Some(1_797_638_400)),
        ("2026-12-01", Some(1_796_083_200)),
        ("2026-12-01T10:00:00Z", Some(1_796_119_200)),
        ("1797681600", Some(NOW)),
        ("xhoursAgo", None),
        ("next week", None),
    ];
    for (text, expected) in cases {
        assert_eq!(date::moment(text, NOW), expected, "{text}");
    }
}
