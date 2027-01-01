// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `crawlSite`, `getCrawl` and `cancelCrawl`: a job that follows a site's
//! links and sitemap and keeps what each page says.

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{Failure, cut, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::page::{CRAWL_FIELDS, Page};
use crate::read::ai_options;
use crate::{Api, decode, invalid, list, parse, put, started, uuid, within};

/// Seconds a call waits for a crawl unless it says otherwise: short enough
/// for a mesher server, which ends a call after 10.
const DEFAULT_WAIT: u64 = 5;

/// The most seconds a call may wait for a crawl.
const MAX_WAIT: u64 = 100;

/// Pages an answer holds unless the call says otherwise.
const DEFAULT_PAGES: u64 = 10;

/// The characters of each page's text an answer holds unless the call says
/// otherwise.
const PAGE_CHARACTERS: usize = 10_000;

/// What a crawl keeps of each page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    Markdown,
    Html,
    #[serde(rename(deserialize = "data"))]
    Json,
}

/// Where a crawl finds pages.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Source {
    All,
    Sitemaps,
    Links,
}

/// What the crawled content is for, as sites may allow or refuse in their
/// robots.txt (Content Signals).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Purpose {
    Search,
    AiInput,
    AiTrain,
}

/// How far the crawled content is used (Content Signals).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ContentUse {
    #[default]
    Reference,
    Full,
}

/// `crawlSite`'s own input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is an option of its own in the tool's input"
)]
struct CrawlSite {
    max_pages: Option<u64>,
    max_depth: Option<u64>,
    #[serde(default = "markdown")]
    formats: Vec<Format>,
    prompt: Option<String>,
    schema: Option<Map<String, Value>>,
    #[serde(default)]
    include: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    #[serde(default)]
    subdomains: bool,
    #[serde(default)]
    external_links: bool,
    source: Option<Source>,
    #[serde(default = "yes")]
    render: bool,
    modified_since: Option<String>,
    max_age_seconds: Option<u64>,
    #[serde(default = "ai_input")]
    purposes: Vec<Purpose>,
    #[serde(default)]
    content_use: ContentUse,
    #[serde(default)]
    own_site: bool,
    wait_seconds: Option<u64>,
    max_characters: Option<usize>,
}

/// The format a crawl that names none keeps.
fn markdown() -> Vec<Format> {
    vec![Format::Markdown]
}

/// The purpose a crawl that names none declares: an agent reads the pages.
fn ai_input() -> Vec<Purpose> {
    vec![Purpose::AiInput]
}

/// The default of `render`.
const fn yes() -> bool {
    true
}

/// Starts a crawl, waits for it and answers its first pages.
pub(crate) fn start(
    api: &mut Api<'_>,
    mut input: Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let page = Page::take(&mut input, &CRAWL_FIELDS)?;
    let ask: CrawlSite = parse(input)?;
    let wait = within(
        "waitSeconds",
        ask.wait_seconds.unwrap_or(DEFAULT_WAIT),
        0,
        MAX_WAIT,
    )?;
    let body = body(&page, &ask)?;
    let response = api.send(Method::Post, "/crawl", Some(&Value::Object(body)))?;
    let answer = decode(&response)?;
    let id = started(&answer["result"])?;
    let look = Look {
        limit: DEFAULT_PAGES,
        characters: ask.max_characters.unwrap_or(PAGE_CHARACTERS),
        ..Look::default()
    };
    // The job runs whatever happens next: a failed look still says its id.
    match follow(api, &id, wait, &look) {
        Ok(out) => structured(&Value::Object(out)),
        Err(failure) => {
            let why = match failure {
                Failure::Api(response) => said(&response),
                Failure::Connector(err) => err.to_string(),
            };
            structured(&json!({ "crawlId": id, "readError": why }))
        }
    }
}

/// The text of a tool error.
fn said(response: &ToolResponse) -> String {
    let blocks: Value = serde_json::from_str(&response.content).unwrap_or_default();
    blocks[0]["text"].as_str().unwrap_or_default().to_owned()
}

/// The request body of a crawl.
///
/// # Errors
///
/// [`Failure::Connector`] when a field is missing or does not go with
/// another.
fn body(page: &Page, ask: &CrawlSite) -> Result<Map<String, Value>, Failure> {
    let Some(url) = &page.url else {
        return Err(invalid("give the url to start from"));
    };
    let mut body = page.options(None);
    if page.kitesurf() {
        body.insert("browser".into(), json!("kitesurf"));
    }
    if !ask.render {
        if !body.is_empty() {
            let fields: Vec<&str> = CRAWL_FIELDS[1..].to_vec();
            return Err(invalid(format!(
                "with render: false no browser runs, so none of {} has a use: leave them out",
                fields.join(", ")
            )));
        }
        body.insert("render".into(), json!(false));
    }
    body.insert("url".into(), json!(url));
    let pages = within(
        "maxPages",
        ask.max_pages.unwrap_or(DEFAULT_PAGES),
        1,
        100_000,
    )?;
    body.insert("limit".into(), json!(pages));
    put(&mut body, "depth", json!(ask.max_depth));
    if ask.formats.is_empty() {
        return Err(invalid("formats is empty: give markdown, html or data"));
    }
    body.insert("formats".into(), json!(ask.formats));
    if ask.formats.contains(&Format::Json) {
        let options = ai_options(ask.prompt.as_deref(), ask.schema.as_ref(), None)?;
        body.insert("jsonOptions".into(), Value::Object(options));
    } else if ask.prompt.is_some() || ask.schema.is_some() {
        return Err(invalid("prompt and schema need data among the formats"));
    }
    let mut options = Map::new();
    if !ask.include.is_empty() {
        options.insert("includePatterns".into(), json!(ask.include));
    }
    if !ask.exclude.is_empty() {
        options.insert("excludePatterns".into(), json!(ask.exclude));
    }
    if ask.subdomains {
        options.insert("includeSubdomains".into(), json!(true));
    }
    if ask.external_links {
        options.insert("includeExternalLinks".into(), json!(true));
    }
    if !options.is_empty() {
        body.insert("options".into(), Value::Object(options));
    }
    put(&mut body, "source", json!(ask.source));
    if let Some(since) = &ask.modified_since {
        let Some(seconds) = parse_time(since).filter(|seconds| *seconds > 0) else {
            return Err(invalid(format!(
                "modifiedSince {since:?} is not a date such as 2026-12-01"
            )));
        };
        body.insert("modifiedSince".into(), json!(seconds));
    }
    put(&mut body, "maxAge", json!(ask.max_age_seconds));
    body.insert("crawlPurposes".into(), json!(ask.purposes));
    body.insert("contentUse".into(), json!(ask.content_use));
    if ask.own_site {
        body.insert("ownedZoneCrawl".into(), json!(true));
    }
    Ok(body)
}

/// The state of a page in a crawl.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum State {
    Queued,
    Completed,
    Disallowed,
    Skipped,
    Errored,
    Cancelled,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Completed => "completed",
            Self::Disallowed => "disallowed",
            Self::Skipped => "skipped",
            Self::Errored => "errored",
            Self::Cancelled => "cancelled",
        }
    }
}

/// `getCrawl`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct GetCrawl {
    crawl_id: String,
    page_status: Option<State>,
    limit: Option<u64>,
    cursor: Option<String>,
    wait_seconds: Option<u64>,
    max_characters: Option<usize>,
}

/// Which pages of a crawl to answer, and how much of each.
#[derive(Debug, Default)]
struct Look {
    state: Option<State>,
    limit: u64,
    cursor: Option<String>,
    characters: usize,
}

/// Answers how far a crawl is and a page of its results.
pub(crate) fn get(api: &mut Api<'_>, ask: &GetCrawl) -> Result<ToolResponse, Failure> {
    let id = uuid("crawlId", &ask.crawl_id)?;
    let wait = within("waitSeconds", ask.wait_seconds.unwrap_or(0), 0, MAX_WAIT)?;
    let look = Look {
        state: ask.page_status,
        limit: within("limit", ask.limit.unwrap_or(DEFAULT_PAGES), 1, 100)?,
        cursor: ask.cursor.clone(),
        characters: ask.max_characters.unwrap_or(PAGE_CHARACTERS),
    };
    structured(&Value::Object(follow(api, id, wait, &look)?))
}

/// Waits up to `wait` seconds for the crawl `id` to end, then answers it
/// and the pages `look` asks for.
fn follow(
    api: &mut Api<'_>,
    id: &str,
    wait: u64,
    look: &Look,
) -> Result<Map<String, Value>, Failure> {
    let mut left = wait;
    let mut steps = [1, 2, 2].into_iter();
    while left > 0 {
        let step = left.min(steps.next().unwrap_or(5));
        api.pause.pause(step);
        left -= step;
        let path = format!("/crawl/{id}?limit=1&cacheTTL=0");
        if api.get(&path)?["result"]["status"] != "running" {
            break;
        }
    }
    let path = with_query(
        &format!("/crawl/{id}"),
        [
            ("limit", Some(look.limit.to_string())),
            ("cursor", look.cursor.clone()),
            ("status", look.state.map(|state| state.as_str().to_owned())),
            ("cacheTTL", Some("0".to_owned())),
        ],
    );
    let answer = api.get(&path)?;
    let result = &answer["result"];
    let mut out = Map::new();
    put(&mut out, "crawlId", id);
    put(&mut out, "status", result["status"].clone());
    put(&mut out, "found", result["total"].clone());
    put(&mut out, "finished", result["finished"].clone());
    put(&mut out, "skipped", result["skipped"].clone());
    put(
        &mut out,
        "browserSeconds",
        result["browserSecondsUsed"].clone(),
    );
    let pages: Vec<Value> = list(&result["records"])
        .iter()
        .map(|record| Value::Object(crawled(record, look.characters)))
        .collect();
    out.insert("pages".into(), Value::Array(pages));
    // The docs show a number, the API's schema a string.
    let next = match &result["cursor"] {
        Value::Number(at) => json!(at.to_string()),
        other => other.clone(),
    };
    put(&mut out, "nextCursor", next);
    put(&mut out, "robots", result["robots"].clone());
    Ok(out)
}

/// One crawled page, its texts cut to `most` characters each.
fn crawled(record: &Value, most: usize) -> Map<String, Value> {
    let metadata = &record["metadata"];
    let mut out = Map::new();
    put(&mut out, "url", record["url"].clone());
    put(&mut out, "status", record["status"].clone());
    put(&mut out, "outcome", record["outcome"].clone());
    put(&mut out, "httpStatus", metadata["status"].clone());
    put(&mut out, "title", metadata["title"].clone());
    let mut truncated = false;
    for key in ["markdown", "html"] {
        if let Some(whole) = record[key].as_str() {
            let kept = cut(whole, most);
            truncated |= kept != whole;
            put(&mut out, key, kept);
        }
    }
    put(&mut out, "data", record["json"].clone());
    if truncated {
        put(&mut out, "truncated", true);
    }
    out
}

/// `cancelCrawl`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CancelCrawl {
    crawl_id: String,
}

/// Stops a crawl.
pub(crate) fn cancel(api: &mut Api<'_>, ask: &CancelCrawl) -> Result<ToolResponse, Failure> {
    let id = uuid("crawlId", &ask.crawl_id)?;
    let response = api.send(Method::Delete, &format!("/crawl/{id}"), None)?;
    let answer = decode(&response)?;
    let mut out = Map::new();
    put(&mut out, "crawlId", id);
    put(&mut out, "cancelled", true);
    put(&mut out, "message", answer["result"]["message"].clone());
    structured(&Value::Object(out))
}
