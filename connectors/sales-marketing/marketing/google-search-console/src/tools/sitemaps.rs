// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listSitemaps` and `manageSitemaps`: a property's sitemaps with their
//! status, and submitting and deleting them.

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{at_most, failed, invalid, outcome, sitemap, web_url};
use crate::wire::{self, array, site_path};
use crate::{Api, get, request};

/// `listSitemaps`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListSitemaps {
    site: Option<String>,
    sitemap_index: Option<String>,
}

/// The sitemaps of the property `site`, those in `index` when given.
fn sitemaps(
    api: &Api,
    transport: &mut impl Transport,
    site: &str,
    index: Option<&str>,
) -> Result<Vec<Value>, Failure> {
    let url = with_query(
        &api.webmasters(&format!("{}/sitemaps", site_path(site))),
        [("sitemapIndex", index.map(str::to_owned))],
    );
    let answer = wire::fetch(transport, get(url))?;
    Ok(array(&answer, "sitemap").iter().map(sitemap).collect())
}

/// A property's sitemaps, or those in one sitemap index.
pub fn list(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListSitemaps,
) -> Result<ToolResponse, Failure> {
    if let Some(index) = &input.sitemap_index {
        web_url(index, "sitemapIndex")?;
    }
    let site = wire::site(api, transport, input.site.as_deref())?;
    let sitemaps = sitemaps(api, transport, &site, input.sitemap_index.as_deref())?;
    structured(&json!({ "site": site, "sitemaps": sitemaps }))
}

/// `manageSitemaps`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManageSitemaps {
    site: Option<String>,
    #[serde(default)]
    submit: Vec<String>,
    #[serde(default)]
    delete: Vec<String>,
}

/// Each change, made one by one (a refused one is reported and the rest
/// go on), then the property's sitemaps as they are now.
pub fn manage(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageSitemaps,
) -> Result<ToolResponse, Failure> {
    if input.submit.is_empty() && input.delete.is_empty() {
        return Err(invalid("nothing to change: give submit or delete"));
    }
    at_most(input.submit.len() + input.delete.len(), "sitemaps")?;
    for path in input.submit.iter().chain(&input.delete) {
        web_url(path.trim(), "sitemap")?;
    }
    let site = wire::site(api, transport, input.site.as_deref())?;
    let mut results = Vec::new();
    for (action, method, list) in [
        ("submitted", Method::Put, &input.submit),
        ("deleted", Method::Delete, &input.delete),
    ] {
        for path in list {
            let path = path.trim();
            let url = api.webmasters(&format!("{}/sitemaps/{}", site_path(&site), encode(path)));
            let answer = wire::change(transport, request(method, url))?;
            results.push(outcome("sitemap", path, action, answer));
        }
    }
    let failed = failed(&results);
    let sitemaps = sitemaps(api, transport, &site, None)?;
    structured(&json!({ "site": site, "results": results, "failed": failed, "sitemaps": sitemaps }))
}
