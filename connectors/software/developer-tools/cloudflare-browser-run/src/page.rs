// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The page a tool renders, and how: what `readPage`, `takeScreenshot`,
//! `createPdf`, `extractData` and `crawlSite` take alike.

use std::collections::BTreeMap;

use mesher_connectors_kit::{Failure, with_query};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{DEFAULT_TIMEOUT, MAX_TIMEOUT, invalid, parse, within};

/// The fields of [`Page`] a tool that renders one page takes.
pub(crate) const PAGE_FIELDS: [&str; 18] = [
    "url",
    "html",
    "waitUntil",
    "waitForSelector",
    "delaySeconds",
    "timeoutSeconds",
    "bestEffort",
    "cookies",
    "headers",
    "basicAuth",
    "userAgent",
    "viewport",
    "blockResources",
    "javascript",
    "injectCss",
    "injectJs",
    "engine",
    "cacheSeconds",
];

/// The fields of [`Page`] a crawl takes: the API has no more for it.
pub(crate) const CRAWL_FIELDS: [&str; 9] = [
    "url",
    "waitUntil",
    "waitForSelector",
    "delaySeconds",
    "cookies",
    "headers",
    "basicAuth",
    "blockResources",
    "engine",
];

/// A page and how to load it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub(crate) struct Page {
    pub(crate) url: Option<String>,
    html: Option<String>,
    wait_until: Option<WaitUntil>,
    wait_for_selector: Option<String>,
    delay_seconds: Option<u64>,
    timeout_seconds: Option<u64>,
    best_effort: bool,
    cookies: Vec<Cookie>,
    headers: BTreeMap<String, String>,
    basic_auth: Option<BasicAuth>,
    user_agent: Option<String>,
    viewport: Option<Viewport>,
    block_resources: Vec<Resource>,
    javascript: Option<bool>,
    inject_css: Option<String>,
    inject_js: Option<String>,
    engine: Option<Engine>,
    cache_seconds: Option<u64>,
}

/// When a page counts as loaded.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum WaitUntil {
    Load,
    Domcontentloaded,
    Networkidle0,
    Networkidle2,
}

/// The browser that renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Engine {
    Chromium,
    Kitesurf,
}

/// A kind of request a page makes.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Resource {
    Image,
    Media,
    Font,
    Stylesheet,
    Script,
    Xhr,
    Fetch,
    Websocket,
    Other,
}

/// A cookie to set before the page loads, in the API's own shape.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Cookie {
    name: String,
    value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    domain: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    secure: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    http_only: Option<bool>,
}

/// What a page behind HTTP Basic authentication asks for.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct BasicAuth {
    username: String,
    password: String,
}

/// The size of the browser window.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Viewport {
    width: u32,
    height: u32,
    scale: Option<f64>,
    #[serde(default)]
    mobile: bool,
}

impl Page {
    /// Takes the fields named in `fields` out of a tool's `input`, leaving
    /// the tool's own (and any it does not have) behind.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when a field is wrong, or the page's address
    /// is not http or https.
    pub(crate) fn take(input: &mut Map<String, Value>, fields: &[&str]) -> Result<Self, Failure> {
        let mut own = Map::new();
        for field in fields {
            if let Some(value) = input.shift_remove(*field) {
                own.insert((*field).to_owned(), value);
            }
        }
        let page: Self = parse(own)?;
        if let Some(url) = &page.url {
            web_address(url)?;
        }
        Ok(page)
    }

    /// The request body of a tool that renders this one page, without the
    /// tool's own options.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] unless exactly one of `url` and `html` is
    /// given and the waits fit the time limit.
    pub(crate) fn body(&self) -> Result<Map<String, Value>, Failure> {
        let mut body = Map::new();
        match (&self.url, &self.html) {
            (Some(url), None) => body.insert("url".into(), json!(url)),
            (None, Some(html)) => body.insert("html".into(), json!(html)),
            _ => return Err(invalid("give either url or html")),
        };
        let seconds = self.timeout()?;
        if self.delay_seconds.is_some_and(|delay| delay >= seconds) {
            return Err(invalid(format!(
                "delaySeconds must be less than timeoutSeconds ({seconds})"
            )));
        }
        body.insert("actionTimeout".into(), json!(seconds * 1000));
        // With bestEffort the waits get half the time, so that what has
        // loaded by then can still be captured.
        body.extend(self.options(self.best_effort.then_some(seconds * 500)));
        Ok(body)
    }

    /// The seconds the whole rendering may take.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] above [`MAX_TIMEOUT`].
    pub(crate) fn timeout(&self) -> Result<u64, Failure> {
        let seconds = self.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT);
        within("timeoutSeconds", seconds, 1, MAX_TIMEOUT)
    }

    /// The API's options for how to load the page: only those set. Each
    /// wait gives up after `wait_ms` when that is given.
    pub(crate) fn options(&self, wait_ms: Option<u64>) -> Map<String, Value> {
        let mut out = Map::new();
        let mut goto = Map::new();
        if let Some(until) = self.wait_until {
            goto.insert("waitUntil".into(), json!(until));
        }
        if let Some(selector) = &self.wait_for_selector {
            let mut wait = json!({ "selector": selector });
            if let Some(ms) = wait_ms {
                wait["timeout"] = json!(ms);
            }
            out.insert("waitForSelector".into(), wait);
        }
        if let Some(ms) = wait_ms {
            goto.insert("timeout".into(), json!(ms));
            out.insert("bestAttempt".into(), json!(true));
        }
        if !goto.is_empty() {
            out.insert("gotoOptions".into(), Value::Object(goto));
        }
        if let Some(delay) = self.delay_seconds {
            out.insert("waitForTimeout".into(), json!(delay * 1000));
        }
        if !self.cookies.is_empty() {
            out.insert("cookies".into(), Value::Array(self.cookies()));
        }
        if !self.headers.is_empty() {
            out.insert("setExtraHTTPHeaders".into(), json!(self.headers));
        }
        if let Some(login) = &self.basic_auth {
            out.insert("authenticate".into(), json!(login));
        }
        if let Some(agent) = &self.user_agent {
            out.insert("userAgent".into(), json!(agent));
        }
        if let Some(size) = &self.viewport {
            let mut viewport = json!({ "width": size.width, "height": size.height });
            if let Some(scale) = size.scale {
                viewport["deviceScaleFactor"] = json!(scale);
            }
            if size.mobile {
                viewport["isMobile"] = json!(true);
                viewport["hasTouch"] = json!(true);
            }
            out.insert("viewport".into(), viewport);
        }
        if !self.block_resources.is_empty() {
            out.insert("rejectResourceTypes".into(), json!(self.block_resources));
        }
        if let Some(enabled) = self.javascript {
            out.insert("setJavaScriptEnabled".into(), json!(enabled));
        }
        if let Some(css) = &self.inject_css {
            out.insert("addStyleTag".into(), json!([{ "content": css }]));
        }
        if let Some(code) = &self.inject_js {
            out.insert("addScriptTag".into(), json!([{ "content": code }]));
        }
        out
    }

    /// The cookies, one that names no site being the page's own.
    fn cookies(&self) -> Vec<Value> {
        self.cookies
            .iter()
            .map(|cookie| {
                let mut out = json!(cookie);
                if let (None, None, Some(url)) = (&cookie.domain, &cookie.url, &self.url) {
                    out["url"] = json!(url);
                }
                out
            })
            .collect()
    }

    /// Whether the page renders in Kitesurf instead of Chromium.
    pub(crate) fn kitesurf(&self) -> bool {
        self.engine == Some(Engine::Kitesurf)
    }

    /// `path` with the query of a tool that renders this one page.
    pub(crate) fn path(&self, path: &str) -> String {
        with_query(
            path,
            [
                ("cacheTTL", self.cache_seconds.map(|it| it.to_string())),
                ("browser", self.kitesurf().then(|| "kitesurf".to_owned())),
            ],
        )
    }
}

/// Refuses an address a browser cannot open.
///
/// # Errors
///
/// [`Failure::Connector`] unless `url` is http or https.
pub(crate) fn web_address(url: &str) -> Result<(), Failure> {
    if url.starts_with("https://") || url.starts_with("http://") {
        Ok(())
    } else {
        Err(invalid(format!(
            "url {url:?} must start with https:// or http://"
        )))
    }
}
