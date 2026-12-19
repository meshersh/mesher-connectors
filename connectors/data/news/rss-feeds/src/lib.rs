// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! RSS, Atom and JSON feeds by URL, with no account: any RSS 2.0, RSS 1.0,
//! Atom 1.0 or JSON Feed read into one shape of item, a site's feeds found
//! from its pages (autodiscovery, then the usual feed addresses), paged and
//! archived feeds followed (RFC 5005), conditional GET for polling, and
//! items filtered by date or text, one feed at a time or many merged.
//!
//! There is no provider: each site is its own. A site's refusal reads
//! `<host> answered <status>: <text>`. The host's allowlist names every
//! top-level domain over https on port 443, which is what the connector can
//! reach; an `http://` address is read over https.

use std::cmp::Reverse;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::{Failure, HostTransport, Transport, cut, finish, structured};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::feed::{Feed, Item, Parsed};
use crate::fetch::{Fetched, Problem, Validators};

mod date;
mod feed;
mod fetch;
mod html;
mod xml;

pub use fetch::{ACCEPT, USER_AGENT};

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The most items an answer lists.
const MAX_LIMIT: usize = 500;
/// The items an answer lists unless the call says.
const DEFAULT_LIMIT: usize = 50;
/// The most pages of a paged or archived feed one call reads.
const MAX_PAGES: usize = 10;
/// The most feeds `latestItems` reads.
const MAX_FEEDS: usize = 25;
/// The most characters of an item's summary.
const SUMMARY_CHARS: usize = 500;
/// The most characters of an item's content as text.
const TEXT_CHARS: usize = 20_000;
/// The most characters of an item's content as HTML.
const HTML_CHARS: usize = 50_000;
/// Where `findFeeds` looks when a page advertises no feed.
const GUESSES: [&str; 7] = [
    "/feed",
    "/rss",
    "/feed.xml",
    "/rss.xml",
    "/atom.xml",
    "/index.xml",
    "/feed.json",
];

/// The connector.
#[derive(Debug)]
pub struct RssFeeds;

impl Connector for RssFeeds {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(RssFeeds);

/// Unix time now.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or_default()
        })
}

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindFeeds,
    ReadFeed,
    LatestItems,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "findFeeds" => Ok(Self::FindFeeds),
            "readFeed" => Ok(Self::ReadFeed),
            "latestItems" => Ok(Self::LatestItems),
            other => Err(ConnectorError::NotFound(format!("no tool named {other}"))),
        }
    }
}

/// Runs the tool `request` names, reaching sites through `transport`, at
/// Unix time `now` (for `since` and `until` such as `yesterday`).
///
/// # Errors
///
/// A site's refusal is a [`Failure::Api`]; bad input, no answer and an
/// unknown tool are a [`Failure::Connector`].
pub fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    now: i64,
) -> Result<ToolResponse, Failure> {
    match request.tool.parse::<Tool>()? {
        Tool::FindFeeds => find_feeds(transport, &input(request)?),
        Tool::ReadFeed => read_feed(transport, &input(request)?, now),
        Tool::LatestItems => latest_items(transport, &input(request)?, now),
    }
}

/// The tool's input.
fn input<T: DeserializeOwned>(request: &ToolRequest) -> Result<T, ConnectorError> {
    serde_json::from_str(&request.body).map_err(|err| ConnectorError::InvalidInput(err.to_string()))
}

impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::Refused(text) => Self::Api(ToolResponse::error(text)),
            Problem::Lost(err) => Self::from(err),
        }
    }
}

/// An address the agent wrote, checked.
fn target(text: &str) -> Result<Url, ConnectorError> {
    fetch::target(text).map_err(ConnectorError::InvalidInput)
}

/// `text` trimmed, unless blank.
fn given(text: Option<&String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// How much of an item's content an answer shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Content {
    /// The summary only.
    #[default]
    None,
    /// The whole content as plain text.
    Text,
    /// The whole content as the feed has it (HTML or text).
    Html,
}

/// Which items an answer lists, and how.
#[derive(Debug, Clone, Default)]
struct Filter {
    since: Option<i64>,
    until: Option<i64>,
    contains: Option<String>,
    limit: usize,
    content: Content,
}

impl Filter {
    /// The filter a call asks for.
    fn new(
        since: Option<&String>,
        until: Option<&String>,
        contains: Option<&String>,
        limit: Option<usize>,
        content: Option<Content>,
        now: i64,
    ) -> Result<Self, ConnectorError> {
        let moment = |field: &str, text: Option<&String>| {
            given(text)
                .map(|text| {
                    date::moment(&text, now).ok_or_else(|| {
                        ConnectorError::InvalidInput(format!(
                            "{field} {text:?} is no date: give an ISO 8601 date or date-time, \
                             Unix seconds, today, yesterday, NdaysAgo or NhoursAgo"
                        ))
                    })
                })
                .transpose()
        };
        let since = moment("since", since)?;
        let until = moment("until", until)?;
        if let (Some(since), Some(until)) = (since, until)
            && until < since
        {
            return Err(ConnectorError::InvalidInput(
                "until is before since".to_owned(),
            ));
        }
        let limit = limit.unwrap_or(DEFAULT_LIMIT);
        if !(1..=MAX_LIMIT).contains(&limit) {
            return Err(ConnectorError::InvalidInput(format!(
                "limit must be 1 to {MAX_LIMIT}"
            )));
        }
        Ok(Self {
            since,
            until,
            contains: given(contains).map(|text| text.to_lowercase()),
            limit,
            content: content.unwrap_or_default(),
        })
    }

    /// Whether `item`, whose summary reads `summary`, is wanted.
    fn wants(&self, item: &Item, summary: Option<&str>) -> bool {
        let dated = self.since.is_none() && self.until.is_none()
            || item.published.or(item.updated).is_some_and(|at| {
                self.since.is_none_or(|since| at >= since)
                    && self.until.is_none_or(|until| at <= until)
            });
        dated
            && self.contains.as_deref().is_none_or(|needle| {
                item.title
                    .as_deref()
                    .into_iter()
                    .chain(summary)
                    .chain(item.categories.iter().map(String::as_str))
                    .any(|text| text.to_lowercase().contains(needle))
            })
    }

    /// Whether `items` already reach back before `since`, so that earlier
    /// pages hold nothing wanted.
    fn reached(&self, items: &[Item]) -> bool {
        self.since.is_some_and(|since| {
            items
                .iter()
                .filter_map(|item| item.published.or(item.updated))
                .any(|at| at < since)
        })
    }
}

/// An item as an answer shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ItemOut {
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    published: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    feed: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    feed_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    authors: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    categories: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    enclosures: Vec<feed::Enclosure>,
    /// When it was published (else updated), to sort by.
    #[serde(skip)]
    at: Option<i64>,
}

/// The items of `feeds` (each with the feed's title and address when
/// `tagged`) that `filter` wants, newest first: how many each feed has,
/// and the first `filter.limit` of them all.
fn select(feeds: Vec<(Feed, String)>, filter: &Filter, tagged: bool) -> (Vec<usize>, Vec<ItemOut>) {
    let mut wanted = Vec::new();
    let mut counts = Vec::new();
    for (feed, url) in feeds {
        let before = wanted.len();
        for item in feed.items {
            let full = item.content.clone().or_else(|| item.summary.clone());
            let summary = item
                .summary
                .as_ref()
                .or(full.as_ref())
                .map(feed::Body::plain)
                .filter(|text| !text.is_empty());
            if !filter.wants(&item, summary.as_deref()) {
                continue;
            }
            let content = match filter.content {
                Content::None => None,
                Content::Text => full.map(|body| cut(&body.plain(), TEXT_CHARS)),
                Content::Html => full.map(|body| cut(&body.text, HTML_CHARS)),
            };
            wanted.push(ItemOut {
                title: item.title,
                link: item.link,
                published: item.published.map(date::format),
                updated: item.updated.map(date::format),
                feed: feed.title.clone().filter(|_| tagged),
                feed_url: tagged.then(|| url.clone()),
                id: item.id,
                authors: item.authors,
                categories: item.categories,
                summary: summary.map(|text| cut(&text, SUMMARY_CHARS)),
                content,
                image: item.image,
                enclosures: item.enclosures,
                at: item.published.or(item.updated),
            });
        }
        counts.push(wanted.len() - before);
    }
    wanted.sort_by_key(|item| Reverse(item.at));
    wanted.truncate(filter.limit);
    (counts, wanted)
}

/// A feed read, or found unchanged.
#[derive(Debug)]
struct Loaded {
    /// Where the feed is, after redirects.
    url: Url,
    /// The page that advertised it, when the address was a page.
    page: Option<Url>,
    etag: Option<String>,
    last_modified: Option<String>,
    /// `None` when the site said it has not changed.
    feed: Option<Feed>,
}

impl Loaded {
    fn new(
        fetched: &Fetched,
        page: Option<Url>,
        validators: &Validators,
        feed: Option<Feed>,
    ) -> Self {
        Self {
            url: fetched.url.clone(),
            page,
            etag: fetched.header("etag").or_else(|| validators.etag.clone()),
            last_modified: fetched
                .header("last-modified")
                .or_else(|| validators.last_modified.clone()),
            feed,
        }
    }
}

/// Reads the feed at `url`, or the first feed the page there advertises,
/// as a conditional GET with `validators`.
fn load(
    transport: &mut impl Transport,
    url: Url,
    validators: &Validators,
) -> Result<Loaded, Problem> {
    let fetched = fetch::get(transport, url, validators)?;
    if fetched.not_modified() {
        return Ok(Loaded::new(&fetched, None, validators, None));
    }
    let text = fetched.text();
    match feed::parse(&text, &fetched.url, fetched.is_html()) {
        Parsed::Feed(feed) => Ok(Loaded::new(&fetched, None, validators, Some(feed))),
        Parsed::Other(why) => Err(Problem::Refused(format!(
            "{} is not an RSS, Atom or JSON feed: {why}",
            fetched.url
        ))),
        Parsed::Page => {
            let page = fetched.url;
            let found = html::discover(&text);
            let link = advertised(&page, &found).next().ok_or_else(|| {
                Problem::Refused(format!(
                    "{page} is a web page that advertises no feed (no <link rel=\"alternate\"> \
                     of an RSS, Atom or JSON Feed type); findFeeds also tries the usual feed \
                     addresses"
                ))
            })?;
            let url = fetch::checked(link.url).map_err(|why| {
                Problem::Refused(format!(
                    "{page} advertises a feed the connector cannot read: {why}"
                ))
            })?;
            let fetched = fetch::get(transport, url, validators)?;
            if fetched.not_modified() {
                return Ok(Loaded::new(&fetched, Some(page), validators, None));
            }
            match feed::parse(&fetched.text(), &fetched.url, fetched.is_html()) {
                Parsed::Feed(feed) => Ok(Loaded::new(&fetched, Some(page), validators, Some(feed))),
                _ => Err(Problem::Refused(format!(
                    "{}, which {page} advertises as a feed, is not one",
                    fetched.url
                ))),
            }
        }
    }
}

/// A feed a page advertises, resolved.
struct Link {
    url: Url,
    title: Option<String>,
    kind: &'static str,
}

/// The feeds `found` in `page` advertises, resolved against its base, each
/// once.
fn advertised<'a>(page: &'a Url, found: &'a html::Discovery) -> impl Iterator<Item = Link> + 'a {
    let base = found
        .base
        .as_deref()
        .and_then(|base| page.join(base).ok())
        .unwrap_or_else(|| page.clone());
    let mut seen: Vec<Url> = Vec::new();
    found.feeds.iter().filter_map(move |feed| {
        let url = base.join(&feed.href).ok()?;
        if seen.contains(&url) {
            return None;
        }
        seen.push(url.clone());
        Some(Link {
            url,
            title: feed.title.clone(),
            kind: feed.kind,
        })
    })
}

/// `findFeeds`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FindFeeds {
    url: String,
    guess: Option<bool>,
}

/// A feed `findFeeds` found.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    format: String,
    source: &'static str,
}

/// `findFeeds`' answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FoundFeeds {
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    feeds: Vec<Found>,
}

/// The feeds a site offers: the address itself when it is a feed, else
/// the feeds its page advertises, else (unless `guess` is false) the
/// first of the usual feed addresses that answers a feed.
fn find_feeds(transport: &mut impl Transport, input: &FindFeeds) -> Result<ToolResponse, Failure> {
    let url = target(&input.url)?;
    let fetched = fetch::get(transport, url, &Validators::default())?;
    let text = fetched.text();
    let (title, mut feeds) = match feed::parse(&text, &fetched.url, fetched.is_html()) {
        Parsed::Feed(feed) => (
            None,
            vec![Found {
                url: fetched.url.to_string(),
                title: feed.title,
                format: feed.format,
                source: "self",
            }],
        ),
        Parsed::Page => {
            let found = html::discover(&text);
            let feeds = advertised(&fetched.url, &found)
                .map(|link| Found {
                    url: link.url.to_string(),
                    title: link.title,
                    format: if link.kind == "json" {
                        "jsonfeed"
                    } else {
                        link.kind
                    }
                    .to_owned(),
                    source: "link",
                })
                .collect();
            (found.title, feeds)
        }
        Parsed::Other(why) => {
            return Err(Problem::Refused(format!(
                "{} is neither a feed nor a web page: {why}",
                fetched.url
            ))
            .into());
        }
    };
    if feeds.is_empty() && input.guess != Some(false) {
        feeds.extend(guess(transport, &fetched.url));
    }
    structured(&FoundFeeds {
        url: fetched.url.to_string(),
        title,
        feeds,
    })
}

/// The first of the usual feed addresses on `page`'s site that answers a
/// feed; failures there only mean it is not that one.
fn guess(transport: &mut impl Transport, page: &Url) -> Option<Found> {
    GUESSES.iter().find_map(|path| {
        let mut candidate = page.clone();
        candidate.set_path(path);
        candidate.set_query(None);
        let fetched = fetch::get(transport, candidate, &Validators::default()).ok()?;
        match feed::parse(&fetched.text(), &fetched.url, fetched.is_html()) {
            Parsed::Feed(feed) => Some(Found {
                url: fetched.url.to_string(),
                title: feed.title,
                format: feed.format,
                source: "guess",
            }),
            _ => None,
        }
    })
}

/// `readFeed`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadFeed {
    url: String,
    since: Option<String>,
    until: Option<String>,
    contains: Option<String>,
    limit: Option<usize>,
    content: Option<Content>,
    pages: Option<usize>,
    etag: Option<String>,
    last_modified: Option<String>,
}

/// `readFeed`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FeedOut {
    feed_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    discovered_from: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    link: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image: Option<String>,
    not_modified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    etag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_modified: Option<String>,
    matched: usize,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<String>,
    items: Vec<ItemOut>,
}

/// One feed's items, normalised and filtered, following its next pages
/// (paged or archived) up to `pages` while they can hold wanted items.
fn read_feed(
    transport: &mut impl Transport,
    input: &ReadFeed,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let filter = Filter::new(
        input.since.as_ref(),
        input.until.as_ref(),
        input.contains.as_ref(),
        input.limit,
        input.content,
        now,
    )?;
    let pages = input.pages.unwrap_or(1);
    if !(1..=MAX_PAGES).contains(&pages) {
        return Err(ConnectorError::InvalidInput(format!("pages must be 1 to {MAX_PAGES}")).into());
    }
    let url = target(&input.url)?;
    let validators = Validators {
        etag: given(input.etag.as_ref()),
        last_modified: given(input.last_modified.as_ref()),
    };
    let loaded = load(transport, url, &validators)?;
    let mut out = FeedOut {
        feed_url: loaded.url.to_string(),
        discovered_from: loaded.page.as_ref().map(Url::to_string),
        format: None,
        title: None,
        description: None,
        link: None,
        language: None,
        updated: None,
        image: None,
        not_modified: loaded.feed.is_none(),
        etag: loaded.etag,
        last_modified: loaded.last_modified,
        matched: 0,
        truncated: false,
        next: None,
        items: Vec::new(),
    };
    let Some(mut feed) = loaded.feed else {
        return structured(&out);
    };
    let mut seen = vec![loaded.url];
    for _ in 1..pages {
        let Some(next) = feed.next.take() else {
            break;
        };
        if filter.reached(&feed.items) {
            feed.next = Some(next);
            break;
        }
        let url = Url::parse(&next)
            .map_err(|err| err.to_string())
            .and_then(fetch::checked)
            .map_err(|why| {
                Problem::Refused(format!("the feed's next page cannot be read: {why}"))
            })?;
        if seen.contains(&url) {
            break;
        }
        let fetched = fetch::get(transport, url, &Validators::default())?;
        let Parsed::Feed(more) = feed::parse(&fetched.text(), &fetched.url, fetched.is_html())
        else {
            return Err(Problem::Refused(format!(
                "{}, the feed's next page, is not a feed",
                fetched.url
            ))
            .into());
        };
        feed.items.extend(more.items);
        feed.next = more.next;
        seen.push(fetched.url);
    }
    out.format = Some(feed.format.clone());
    out.title.clone_from(&feed.title);
    out.description.clone_from(&feed.description);
    out.link.clone_from(&feed.link);
    out.language.clone_from(&feed.language);
    out.updated = feed.updated.map(date::format);
    out.image.clone_from(&feed.image);
    out.next = feed.next.take();
    let (counts, items) = select(vec![(feed, out.feed_url.clone())], &filter, false);
    let matched = counts.iter().sum();
    out.matched = matched;
    out.truncated = matched > items.len();
    out.items = items;
    structured(&out)
}

/// A feed `latestItems` reads: its address, or its address with what the
/// last poll answered.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum FeedRef {
    Url(String),
    Polled(Polled),
}

/// A feed with the validators of its last poll.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Polled {
    url: String,
    etag: Option<String>,
    last_modified: Option<String>,
}

/// `latestItems`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LatestItems {
    feeds: Vec<FeedRef>,
    since: Option<String>,
    until: Option<String>,
    contains: Option<String>,
    limit: Option<usize>,
    content: Option<Content>,
}

/// How one feed of `latestItems` went.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct FeedStatus {
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    feed_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    status: &'static str,
    items: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    etag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_modified: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// `latestItems`' answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Latest {
    matched: usize,
    truncated: bool,
    items: Vec<ItemOut>,
    feeds: Vec<FeedStatus>,
}

/// The wanted items of several feeds, merged newest first, and how each
/// feed went: one that fails or has not changed does not stop the others.
fn latest_items(
    transport: &mut impl Transport,
    input: &LatestItems,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let filter = Filter::new(
        input.since.as_ref(),
        input.until.as_ref(),
        input.contains.as_ref(),
        input.limit,
        input.content,
        now,
    )?;
    if !(1..=MAX_FEEDS).contains(&input.feeds.len()) {
        return Err(ConnectorError::InvalidInput(format!(
            "feeds must list 1 to {MAX_FEEDS} feeds"
        ))
        .into());
    }
    let mut asked = Vec::new();
    for feed in &input.feeds {
        let (url, validators) = match feed {
            FeedRef::Url(url) => (url, Validators::default()),
            FeedRef::Polled(polled) => (
                &polled.url,
                Validators {
                    etag: given(polled.etag.as_ref()),
                    last_modified: given(polled.last_modified.as_ref()),
                },
            ),
        };
        asked.push((url.trim().to_owned(), target(url)?, validators));
    }
    let mut feeds = Vec::new();
    let mut read = Vec::new();
    let mut statuses: Vec<FeedStatus> = Vec::new();
    for (url, target, validators) in asked {
        let mut status = FeedStatus {
            url,
            feed_url: None,
            title: None,
            status: "error",
            items: 0,
            etag: None,
            last_modified: None,
            error: None,
        };
        match load(transport, target, &validators) {
            Ok(loaded) => {
                status.feed_url = Some(loaded.url.to_string());
                status.etag = loaded.etag;
                status.last_modified = loaded.last_modified;
                status.status = "notModified";
                if let Some(feed) = loaded.feed {
                    status.status = "ok";
                    status.title.clone_from(&feed.title);
                    feeds.push((feed, loaded.url.to_string()));
                    read.push(statuses.len());
                }
            }
            Err(Problem::Refused(text)) => status.error = Some(text),
            Err(Problem::Lost(err)) => status.error = Some(err.to_string()),
        }
        statuses.push(status);
    }
    let (counts, items) = select(feeds, &filter, true);
    for (at, count) in read.into_iter().zip(&counts) {
        statuses[at].items = *count;
    }
    let matched = counts.iter().sum();
    structured(&Latest {
        matched,
        truncated: matched > items.len(),
        items,
        feeds: statuses,
    })
}

#[cfg(test)]
mod tests;
