// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The feed formats, read into one model: RSS 2.0 (and 0.9x), RSS 1.0 and
//! 0.90 (RDF), Atom 1.0 (RFC 4287, and the older Atom 0.3) and JSON Feed
//! 1.1 (and 1.0), with the extensions feeds lean on: Dublin Core,
//! `content:encoded`, Media RSS, iTunes images, `atom:link` in RSS, and the
//! paged and archived feeds of RFC 5005 (`next`, `prev-archive`).

use serde::Serialize;
use serde_json::Value;
use url::Url;

use crate::html;
use crate::xml::{self, Element};

/// Atom 1.0.
pub(crate) const ATOM: &str = "http://www.w3.org/2005/Atom";
/// Atom 0.3.
pub(crate) const ATOM03: &str = "http://purl.org/atom/ns#";
/// RSS 1.0.
pub(crate) const RSS10: &str = "http://purl.org/rss/1.0/";
/// RSS 0.90.
pub(crate) const RSS090: &str = "http://my.netscape.com/rdf/simple/0.9/";
/// RDF, the root of RSS 1.0 and 0.90.
pub(crate) const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
/// Dublin Core elements.
pub(crate) const DC: &str = "http://purl.org/dc/elements/1.1/";
/// `content:encoded`.
pub(crate) const CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";
/// Media RSS.
pub(crate) const MEDIA: &str = "http://search.yahoo.com/mrss/";
/// Apple's podcast tags.
pub(crate) const ITUNES: &str = "http://www.itunes.com/dtds/podcast-1.0.dtd";
/// RFC 5005 feed history (`fh:complete`, `fh:archive`).
pub(crate) const HISTORY: &str = "http://purl.org/syndication/history/1.0";
/// XHTML, in Atom's `xhtml` text.
pub(crate) const XHTML: &str = "http://www.w3.org/1999/xhtml";

/// Where RSS's own elements are: none (2.0, 0.9x), RSS 1.0 or RSS 0.90.
const CORE: [&str; 3] = ["", RSS10, RSS090];
/// Where Atom's elements are: 1.0, 0.3, or none in a feed that forgot.
const ATOMS: [&str; 3] = [ATOM, ATOM03, ""];

/// Text from a feed, HTML or plain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Body {
    pub(crate) html: bool,
    pub(crate) text: String,
}

impl Body {
    /// The text, HTML or not, as plain text.
    pub(crate) fn plain(&self) -> String {
        if self.html {
            html::to_text(&self.text)
        } else {
            html::tidy(&self.text)
        }
    }
}

/// A file an item carries: a podcast's audio, a video, a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Enclosure {
    pub(crate) url: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub(crate) mime: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) length: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) duration: Option<u64>,
}

/// An item (RSS) or entry (Atom), in any format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Item {
    pub(crate) id: Option<String>,
    pub(crate) title: Option<String>,
    pub(crate) link: Option<String>,
    pub(crate) published: Option<i64>,
    pub(crate) updated: Option<i64>,
    pub(crate) authors: Vec<String>,
    pub(crate) categories: Vec<String>,
    pub(crate) summary: Option<Body>,
    pub(crate) content: Option<Body>,
    pub(crate) image: Option<String>,
    pub(crate) enclosures: Vec<Enclosure>,
}

/// A feed, in any format.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Feed {
    /// `rss2.0`, `rss0.92`, `rss1.0`, `rss0.90`, `atom1.0`, `atom0.3`,
    /// `jsonfeed1.1` or `jsonfeed1.0`.
    pub(crate) format: String,
    pub(crate) title: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) link: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) updated: Option<i64>,
    pub(crate) image: Option<String>,
    pub(crate) items: Vec<Item>,
    /// The next page of a paged feed (RFC 5005 `next`, JSON Feed
    /// `next_url`), else the archive before it (`prev-archive`).
    pub(crate) next: Option<String>,
}

/// What a document turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Parsed {
    /// A feed.
    Feed(Feed),
    /// An HTML page, where feeds may be advertised.
    Page,
    /// Something else, and why it is no feed.
    Other(String),
}

/// What `text`, fetched from `url`, is; `html` when the answer said
/// it is HTML.
pub(crate) fn parse(text: &str, url: &Url, html: bool) -> Parsed {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if text.starts_with('{') {
        return match serde_json::from_str::<Value>(text) {
            Ok(value) if value.get("items").is_some_and(Value::is_array) => {
                Parsed::Feed(json_feed(&value, url))
            }
            Ok(_) => Parsed::Other("it is JSON, but not a JSON Feed (no items)".to_owned()),
            Err(err) => Parsed::Other(format!("it is JSON that could not be read ({err})")),
        };
    }
    let Some(root) = xml::parse(text) else {
        return if html {
            Parsed::Page
        } else {
            Parsed::Other("it holds no XML, HTML or JSON".to_owned())
        };
    };
    let base = based(&root, url);
    match root.name.to_ascii_lowercase().as_str() {
        "rss" => {
            let version = root.attr("version").unwrap_or("2.0");
            Parsed::Feed(rss(&root, &base, format!("rss{version}")))
        }
        "rdf" => {
            let format = root
                .find(&[RSS090], "channel")
                .map_or("rss1.0", |_| "rss0.90");
            Parsed::Feed(rss(&root, &base, format.to_owned()))
        }
        "feed" => Parsed::Feed(atom(&root, &base)),
        "html" | "head" | "body" => Parsed::Page,
        _ if html => Parsed::Page,
        _ => Parsed::Other(format!(
            "its root element is <{}>, not <rss>, <rdf:RDF> or <feed>",
            root.name
        )),
    }
}

/// The base `element` sets with `xml:base`, else `base`.
fn based(element: &Element, base: &Url) -> Url {
    element
        .attr("base")
        .and_then(|relative| base.join(relative).ok())
        .unwrap_or_else(|| base.clone())
}

/// `link` resolved against `base` (as written when it cannot be).
fn resolve(link: &str, base: &Url) -> String {
    base.join(link)
        .map_or_else(|_| link.to_owned(), String::from)
}

/// The trimmed text of `element`, unless blank.
fn text(element: Option<&Element>) -> Option<String> {
    element
        .map(|element| element.text().trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// The text of `element` read as HTML (RSS titles and descriptions may be
/// either, and are often escaped HTML), unless blank.
fn html_text(element: Option<&Element>) -> Option<String> {
    text(element)
        .map(|text| html::to_text(&text))
        .filter(|text| !text.is_empty())
}

/// `element`'s text as an HTML body, unless blank.
fn html_body(element: Option<&Element>) -> Option<Body> {
    text(element).map(|text| Body { html: true, text })
}

/// The first of `names` in `namespaces` that `element` has.
fn first<'a>(element: &'a Element, namespaces: &[&str], names: &[&str]) -> Option<&'a Element> {
    names.iter().find_map(|name| element.find(namespaces, name))
}

/// The date in the first of `names` (in `namespaces`) that has one.
fn date(element: &Element, namespaces: &[&str], names: &[&str]) -> Option<i64> {
    names
        .iter()
        .flat_map(|name| element.all(namespaces, name))
        .find_map(|found| crate::date::parse(&found.text()))
}

/// Each distinct, non-blank value of `values`, in order.
fn distinct(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        let value = value.trim().to_owned();
        if !value.is_empty() && !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

/// The Atom-style links of `element`: `(rel, link)`, `rel` defaulting to
/// `alternate`.
fn links(element: &Element) -> impl Iterator<Item = (&str, &Element)> {
    element
        .all(&ATOMS, "link")
        .filter(|link| link.attr("href").is_some_and(|href| !href.is_empty()))
        .map(|link| (link.attr("rel").unwrap_or("alternate"), link))
}

/// The `href` of `element`'s first Atom-style link with `rel`.
fn link_href(element: &Element, rel: &str, base: &Url) -> Option<String> {
    links(element)
        .find(|(found, _)| found.eq_ignore_ascii_case(rel))
        .and_then(|(_, link)| link.attr("href"))
        .map(|href| resolve(href, base))
}

/// Where more of the feed is: RFC 5005 `next`, else `prev-archive`.
fn history(element: &Element, base: &Url) -> Option<String> {
    link_href(element, "next", base).or_else(|| link_href(element, "prev-archive", base))
}

/// `element`'s Media RSS elements, in a `media:group` or not.
fn media(element: &Element) -> impl Iterator<Item = &Element> {
    element
        .elements()
        .chain(element.all(&[MEDIA], "group").flat_map(Element::elements))
        .filter(|found| found.ns == MEDIA)
}

/// Whether a `media:content` is an image.
fn is_image(content: &Element) -> bool {
    content.attr("medium") == Some("image")
        || content
            .attr("type")
            .is_some_and(|mime| mime.starts_with("image/"))
}

/// An item's picture: a Media RSS thumbnail or image, else an iTunes image.
fn image<'a>(element: &'a Element, base: &Url) -> Option<String> {
    let filled = |url: Option<&'a str>| url.filter(|url| !url.is_empty());
    media(element)
        .find_map(|found| match found.name.as_str() {
            "thumbnail" => filled(found.attr("url")),
            "content" if is_image(found) => filled(found.attr("url")),
            _ => None,
        })
        .or_else(|| {
            filled(
                element
                    .find(&[ITUNES], "image")
                    .and_then(|found| found.attr("href")),
            )
        })
        .map(|url| resolve(url, base))
}

/// An attribute as a number.
fn number(element: &Element, name: &str) -> Option<u64> {
    element.attr(name).and_then(|value| value.parse().ok())
}

/// The files of `element` from `found`, then its Media RSS content that is
/// no image, each address once.
fn enclosures<'a>(
    element: &'a Element,
    found: impl Iterator<Item = (&'a Element, &'a str)>,
    base: &Url,
) -> Vec<Enclosure> {
    let media = media(element)
        .filter(|found| found.name == "content" && !is_image(found))
        .map(|found| (found, "url"));
    let mut out: Vec<Enclosure> = Vec::new();
    for (file, key) in found.chain(media) {
        let Some(url) = file.attr(key).filter(|url| !url.is_empty()) else {
            continue;
        };
        let url = resolve(url, base);
        if out.iter().any(|known| known.url == url) {
            continue;
        }
        out.push(Enclosure {
            url,
            mime: file
                .attr("type")
                .filter(|mime| !mime.is_empty())
                .map(str::to_owned),
            length: number(file, "length").or_else(|| number(file, "fileSize")),
            duration: number(file, "duration"),
        });
    }
    out
}

/// An RSS 2.0, 0.9x, 1.0 or 0.90 feed.
fn rss(root: &Element, base: &Url, format: String) -> Feed {
    let channel = root.find(&CORE, "channel");
    let head = channel.unwrap_or(root);
    let items = root.all(&CORE, "item").chain(
        channel
            .into_iter()
            .flat_map(|channel| channel.all(&CORE, "item")),
    );
    let picture = first(head, &CORE, &["image"])
        .or_else(|| root.find(&CORE, "image"))
        .and_then(|image| text(image.find(&CORE, "url")))
        .or_else(|| {
            head.find(&[ITUNES], "image")
                .and_then(|found| found.attr("href"))
                .map(str::to_owned)
        })
        .map(|url| resolve(&url, base));
    Feed {
        format,
        title: html_text(head.find(&CORE, "title")).or_else(|| text(head.find(&[DC], "title"))),
        description: html_text(head.find(&CORE, "description")),
        link: text(head.find(&CORE, "link"))
            .map(|link| resolve(&link, base))
            .or_else(|| link_href(head, "alternate", base)),
        language: text(head.find(&CORE, "language")).or_else(|| text(head.find(&[DC], "language"))),
        updated: date(head, &CORE, &["lastBuildDate", "pubDate"])
            .or_else(|| date(head, &[DC], &["date"])),
        image: picture,
        items: items
            .map(|item| rss_item(item, &based(item, base)))
            .collect(),
        next: history(head, base),
    }
}

/// An RSS item.
fn rss_item(item: &Element, base: &Url) -> Item {
    let guid = item.find(&CORE, "guid");
    let permalink = guid
        .filter(|guid| guid.attr("isPermaLink") != Some("false"))
        .and_then(|guid| text(Some(guid)))
        .filter(|guid| guid.starts_with("http://") || guid.starts_with("https://"));
    let link = text(item.find(&CORE, "link"))
        .or(permalink)
        .or_else(|| item.attr("about").map(str::to_owned))
        .or_else(|| link_href(item, "alternate", base))
        .map(|link| resolve(&link, base));
    let files = item.all(&CORE, "enclosure").map(|file| (file, "url"));
    Item {
        id: text(guid)
            .or_else(|| item.attr("about").map(str::to_owned))
            .or_else(|| link.clone()),
        title: html_text(item.find(&CORE, "title")).or_else(|| text(item.find(&[DC], "title"))),
        link,
        published: date(item, &CORE, &["pubDate"])
            .or_else(|| date(item, &[DC], &["date"]))
            .or_else(|| date(item, &[ATOM], &["published"])),
        updated: date(item, &[ATOM], &["updated"]),
        authors: distinct(
            item.all(&CORE, "author")
                .chain(item.all(&[DC], "creator"))
                .map(Element::text),
        ),
        categories: distinct(
            item.all(&CORE, "category")
                .chain(item.all(&[DC], "subject"))
                .map(Element::text),
        ),
        summary: html_body(item.find(&CORE, "description")),
        content: html_body(item.find(&[CONTENT], "encoded")),
        image: image(item, base),
        enclosures: enclosures(item, files, base),
    }
}

/// An Atom text construct (`text`, `html` or `xhtml`; Atom 0.3's
/// `text/html` and `application/xhtml+xml` too), unless blank.
fn construct(element: Option<&Element>) -> Option<Body> {
    let element = element?;
    let kind = element.attr("type").unwrap_or("text").to_ascii_lowercase();
    let body = if kind.contains("xhtml") {
        let div = element.find(&[XHTML], "div").unwrap_or(element);
        Body {
            html: true,
            text: div.markup(),
        }
    } else {
        Body {
            html: kind.contains("html"),
            text: element.text(),
        }
    };
    Some(body).filter(|body| !body.text.trim().is_empty())
}

/// The names of `element`'s Atom authors.
fn people(element: &Element) -> Vec<String> {
    distinct(
        element
            .all(&ATOMS, "author")
            .filter_map(|author| text(author.find(&ATOMS, "name")).or_else(|| text(Some(author)))),
    )
}

/// An Atom 1.0 or 0.3 feed.
fn atom(root: &Element, base: &Url) -> Feed {
    let authors = people(root);
    let format = if root.ns == ATOM03 {
        "atom0.3"
    } else {
        "atom1.0"
    };
    Feed {
        format: format.to_owned(),
        title: construct(root.find(&ATOMS, "title")).map(|body| body.plain()),
        description: construct(first(root, &ATOMS, &["subtitle", "tagline"]))
            .map(|body| body.plain()),
        link: link_href(root, "alternate", base),
        language: root.attr("lang").map(str::to_owned),
        updated: date(root, &ATOMS, &["updated", "modified"]),
        image: text(first(root, &ATOMS, &["logo", "icon"])).map(|url| resolve(&url, base)),
        items: root
            .all(&ATOMS, "entry")
            .map(|entry| atom_entry(entry, &based(entry, base), &authors))
            .collect(),
        next: history(root, base),
    }
}

/// An Atom entry; `authors` are the feed's, which an entry without its
/// own has.
fn atom_entry(entry: &Element, base: &Url, authors: &[String]) -> Item {
    let own = people(entry);
    let content = entry
        .find(&ATOMS, "content")
        .filter(|content| content.attr("src").is_none());
    let files = links(entry)
        .filter(|(rel, _)| rel.eq_ignore_ascii_case("enclosure"))
        .map(|(_, link)| (link, "href"));
    Item {
        id: text(entry.find(&ATOMS, "id")),
        title: construct(entry.find(&ATOMS, "title")).map(|body| body.plain()),
        link: link_href(entry, "alternate", base),
        published: date(entry, &ATOMS, &["published", "issued", "created"]),
        updated: date(entry, &ATOMS, &["updated", "modified"]),
        authors: if own.is_empty() {
            authors.to_vec()
        } else {
            own
        },
        categories: distinct(
            entry
                .all(&ATOMS, "category")
                .filter_map(|category| category.attr("term").map(str::to_owned))
                .chain(entry.all(&[DC], "subject").map(Element::text)),
        ),
        summary: construct(entry.find(&ATOMS, "summary")),
        content: construct(content),
        image: image(entry, base),
        enclosures: enclosures(entry, files, base),
    }
}

/// The array `value` holds, or none.
fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The trimmed string at `key`, unless blank.
fn string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The names of a JSON Feed's `authors` (1.1), else its `author` (1.0).
fn json_authors(value: &Value) -> Vec<String> {
    let listed: Option<Vec<String>> =
        value
            .get("authors")
            .and_then(Value::as_array)
            .map(|authors| {
                authors
                    .iter()
                    .filter_map(|author| string(author, "name"))
                    .collect()
            });
    distinct(listed.unwrap_or_else(|| {
        value
            .get("author")
            .and_then(|author| string(author, "name"))
            .into_iter()
            .collect()
    }))
}

/// A JSON Feed 1.1 or 1.0.
fn json_feed(value: &Value, url: &Url) -> Feed {
    let version = string(value, "version").unwrap_or_default();
    let format = if version.ends_with("1.1") {
        "jsonfeed1.1"
    } else {
        "jsonfeed1.0"
    };
    let authors = json_authors(value);
    let items = list(&value["items"]);
    Feed {
        format: format.to_owned(),
        title: string(value, "title"),
        description: string(value, "description"),
        link: string(value, "home_page_url").map(|link| resolve(&link, url)),
        language: string(value, "language"),
        updated: None,
        image: string(value, "icon")
            .or_else(|| string(value, "favicon"))
            .map(|image| resolve(&image, url)),
        items: items
            .iter()
            .filter(|item| item.is_object())
            .map(|item| json_item(item, url, &authors))
            .collect(),
        next: string(value, "next_url").map(|next| resolve(&next, url)),
    }
}

/// A JSON Feed item; `authors` are the feed's.
fn json_item(item: &Value, url: &Url, authors: &[String]) -> Item {
    let own = json_authors(item);
    let content = string(item, "content_html")
        .map(|text| Body { html: true, text })
        .or_else(|| string(item, "content_text").map(|text| Body { html: false, text }));
    let link = string(item, "url")
        .or_else(|| string(item, "external_url"))
        .map(|link| resolve(&link, url));
    let attachments = list(&item["attachments"]);
    Item {
        id: match &item["id"] {
            Value::Number(number) => Some(number.to_string()),
            _ => string(item, "id"),
        }
        .or_else(|| link.clone()),
        title: string(item, "title"),
        link,
        published: string(item, "date_published").and_then(|date| crate::date::parse(&date)),
        updated: string(item, "date_modified").and_then(|date| crate::date::parse(&date)),
        authors: if own.is_empty() {
            authors.to_vec()
        } else {
            own
        },
        categories: distinct(
            list(&item["tags"])
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned),
        ),
        summary: string(item, "summary").map(|text| Body { html: false, text }),
        content,
        image: string(item, "image")
            .or_else(|| string(item, "banner_image"))
            .map(|image| resolve(&image, url)),
        enclosures: attachments
            .iter()
            .filter_map(|file| {
                Some(Enclosure {
                    url: resolve(&string(file, "url")?, url),
                    mime: string(file, "mime_type"),
                    length: file.get("size_in_bytes").and_then(Value::as_u64),
                    duration: file.get("duration_in_seconds").and_then(Value::as_u64),
                })
            })
            .collect(),
    }
}
