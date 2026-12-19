// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! HTML: the text of an item's HTML, and the feeds a web page advertises
//! (RSS Autodiscovery, <https://www.rssboard.org/rss-autodiscovery>, and
//! the same `<link rel="alternate">` for Atom and JSON Feed).

use crate::xml::{Token, tokens};

/// Elements whose start and end break a line in text.
const BLOCKS: [&str; 30] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "br",
    "dd",
    "div",
    "dl",
    "dt",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "ol",
    "p",
    "pre",
    "section",
    "table",
    "td",
    "th",
    "tr",
    "ul",
];

/// Elements whose content is not text.
const HIDDEN: [&str; 4] = ["script", "style", "template", "noscript"];

/// The text of `html`: tags dropped, entities decoded, scripts and styles
/// left out, a line per block (line breaks inside text are spaces), runs of
/// spaces as one.
pub(crate) fn to_text(html: &str) -> String {
    let mut out = String::new();
    let mut hidden: Option<String> = None;
    for token in tokens(html) {
        match token {
            Token::Start { name, empty, .. } => {
                let name = name.to_ascii_lowercase();
                if hidden.is_none() && !empty && HIDDEN.contains(&name.as_str()) {
                    hidden = Some(name);
                } else if BLOCKS.contains(&name.as_str()) {
                    out.push('\n');
                }
            }
            Token::End(name) => {
                let name = name.to_ascii_lowercase();
                if hidden.as_deref() == Some(name.as_str()) {
                    hidden = None;
                } else if BLOCKS.contains(&name.as_str()) {
                    out.push('\n');
                }
            }
            Token::Text(text) => {
                if hidden.is_none() {
                    // A line break in HTML text is a space: blocks break lines.
                    out.push_str(&text.replace(['\n', '\r'], " "));
                }
            }
        }
    }
    tidy(&out)
}

/// `text` with each line's runs of white space (no-break spaces too) as one
/// space, and blank lines dropped.
pub(crate) fn tidy(text: &str) -> String {
    text.lines()
        .map(|line| {
            line.split(|c: char| c.is_whitespace())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A feed a page advertises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Advertised {
    /// Its address as written (maybe relative).
    pub(crate) href: String,
    /// Its title, if the link has one.
    pub(crate) title: Option<String>,
    /// `rss`, `atom` or `json`, from the link's type.
    pub(crate) kind: &'static str,
}

/// What autodiscovery finds in a page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Discovery {
    /// The page's `<title>`.
    pub(crate) title: Option<String>,
    /// Its `<base href>`, against which relative links resolve.
    pub(crate) base: Option<String>,
    /// The feeds it advertises, in order (the first is the site's main
    /// feed, as the RSS Advisory Board asks).
    pub(crate) feeds: Vec<Advertised>,
}

/// The feed a `<link>` type names: RSS (2.0 or 1.0, also as `rdf+xml`),
/// Atom or JSON Feed (`feed+json`). Plain `application/json` is left out:
/// `WordPress` advertises its REST API with it on every page.
fn kind(mime: &str) -> Option<&'static str> {
    let mime = mime.split(';').next().unwrap_or_default().trim();
    match mime.to_ascii_lowercase().as_str() {
        "application/rss+xml" | "application/rdf+xml" => Some("rss"),
        "application/atom+xml" => Some("atom"),
        "application/feed+json" => Some("json"),
        _ => None,
    }
}

/// The feeds `html` advertises, its title and base.
pub(crate) fn discover(html: &str) -> Discovery {
    let mut found = Discovery::default();
    let mut in_title = false;
    for token in tokens(html) {
        match token {
            Token::Start { name, attrs, .. } => {
                let attr = |key: &str| {
                    attrs
                        .iter()
                        .find(|(name, _)| name.eq_ignore_ascii_case(key))
                        .map(|(_, value)| value.trim())
                        .filter(|value| !value.is_empty())
                };
                if name.eq_ignore_ascii_case("title") {
                    in_title = found.title.is_none();
                } else if name.eq_ignore_ascii_case("base") {
                    found.base = found
                        .base
                        .take()
                        .or_else(|| attr("href").map(str::to_owned));
                } else if name.eq_ignore_ascii_case("link")
                    && let Some(rel) = attr("rel")
                    && rel
                        .split_whitespace()
                        .any(|rel| rel.eq_ignore_ascii_case("alternate"))
                    && let Some(kind) = attr("type").and_then(kind)
                    && let Some(href) = attr("href")
                {
                    found.feeds.push(Advertised {
                        href: href.to_owned(),
                        title: attr("title").map(str::to_owned),
                        kind,
                    });
                }
            }
            Token::End(name) => {
                if name.eq_ignore_ascii_case("title") {
                    in_title = false;
                }
            }
            Token::Text(text) => {
                if in_title {
                    let text = tidy(&text);
                    found.title = Some(text).filter(|text| !text.is_empty());
                    in_title = false;
                }
            }
        }
    }
    found
}
