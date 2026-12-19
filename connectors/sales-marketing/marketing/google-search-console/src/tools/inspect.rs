// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `inspectUrls`: what Google's index knows about each URL (indexed or
//! not and why, last crawl, canonicals, sitemaps, rich results), the
//! property that covers it found in the same call.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{at_most, invalid, web_url};
use crate::wire::{self, Site, covering, pick};
use crate::{Api, post_json};

/// `inspectUrls`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct InspectUrls {
    urls: Vec<String>,
    site: Option<String>,
    language_code: Option<String>,
}

/// Where each URL's property comes from.
enum Property {
    /// The one the call or the `site` input names.
    Named(String),
    /// The one that covers each URL, among these.
    Covering(Vec<Site>),
}

/// Each URL inspected on its own; one that fails is reported and the
/// rest go on.
pub fn inspect(
    api: &Api,
    transport: &mut impl Transport,
    input: &InspectUrls,
) -> Result<ToolResponse, Failure> {
    if input.urls.is_empty() {
        return Err(invalid("urls must hold at least one URL"));
    }
    at_most(input.urls.len(), "URLs")?;
    let urls = input
        .urls
        .iter()
        .map(|url| web_url(url.trim(), "url"))
        .collect::<Result<Vec<_>, _>>()?;
    let named = input
        .site
        .as_deref()
        .map(str::trim)
        .filter(|site| !site.is_empty())
        .or(api.site.as_deref());
    let property = match named {
        Some(_) => Property::Named(wire::site(api, transport, named)?),
        None => Property::Covering(wire::sites(api, transport)?),
    };
    let mut results = Vec::new();
    for url in urls {
        let site = match &property {
            Property::Named(site) => Some(site.clone()),
            Property::Covering(sites) => covering(sites, url).map(|site| site.url.clone()),
        };
        let mut out = Map::new();
        out.insert("url".into(), json!(url));
        let Some(site) = site else {
            out.insert(
                "error".into(),
                json!("none of your verified properties covers this URL: pass site, or add and verify one"),
            );
            results.push(Value::Object(out));
            continue;
        };
        out.insert("site".into(), json!(site));
        let mut body = json!({ "inspectionUrl": url, "siteUrl": site });
        if let Some(language) = &input.language_code {
            body["languageCode"] = json!(language);
        }
        let request = post_json(api.v1("urlInspection/index:inspect"), &body);
        match wire::attempt(transport, request)? {
            Ok(answer) => out.extend(result(&answer)),
            Err(error) => {
                out.insert("error".into(), json!(error));
            }
        }
        results.push(Value::Object(out));
    }
    let failed = results.iter().filter(|r| r.get("error").is_some()).count();
    structured(&json!({ "results": results, "failed": failed }))
}

/// An inspection's result as the tool gives it: the index status flat,
/// the other analyses as Google sends them.
fn result(answer: &Value) -> Map<String, Value> {
    pick(
        answer,
        &[
            ("verdict", "/inspectionResult/indexStatusResult/verdict"),
            (
                "coverageState",
                "/inspectionResult/indexStatusResult/coverageState",
            ),
            (
                "indexingState",
                "/inspectionResult/indexStatusResult/indexingState",
            ),
            (
                "pageFetchState",
                "/inspectionResult/indexStatusResult/pageFetchState",
            ),
            (
                "robotsTxtState",
                "/inspectionResult/indexStatusResult/robotsTxtState",
            ),
            ("crawledAs", "/inspectionResult/indexStatusResult/crawledAs"),
            (
                "lastCrawlTime",
                "/inspectionResult/indexStatusResult/lastCrawlTime",
            ),
            (
                "googleCanonical",
                "/inspectionResult/indexStatusResult/googleCanonical",
            ),
            (
                "userCanonical",
                "/inspectionResult/indexStatusResult/userCanonical",
            ),
            ("sitemaps", "/inspectionResult/indexStatusResult/sitemap"),
            (
                "referringUrls",
                "/inspectionResult/indexStatusResult/referringUrls",
            ),
            ("richResults", "/inspectionResult/richResultsResult"),
            ("amp", "/inspectionResult/ampResult"),
            ("mobileUsability", "/inspectionResult/mobileUsabilityResult"),
            ("link", "/inspectionResult/inspectionResultLink"),
        ],
    )
}
