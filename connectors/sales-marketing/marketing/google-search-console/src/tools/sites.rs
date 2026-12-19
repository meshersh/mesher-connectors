// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listSites` and `manageSites`: the properties a user reaches, and
//! adding and removing them.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{at_most, failed, invalid, outcome, property, site};
use crate::wire::{self, site_path};
use crate::{Api, request};

/// `listSites`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListSites {
    search: Option<String>,
}

/// The properties, those whose address contains `search` when given.
pub fn list(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListSites,
) -> Result<ToolResponse, Failure> {
    let wanted = input
        .search
        .as_deref()
        .map(|text| text.trim().to_lowercase())
        .filter(|text| !text.is_empty());
    let sites: Vec<Value> = wire::sites(api, transport)?
        .iter()
        .filter(|found| {
            wanted
                .as_deref()
                .is_none_or(|text| found.url.to_lowercase().contains(text))
        })
        .map(site)
        .collect();
    structured(&json!({ "sites": sites }))
}

/// `manageSites`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManageSites {
    #[serde(default)]
    add: Vec<String>,
    #[serde(default)]
    remove: Vec<String>,
}

/// Each change, made one by one (a refused one is reported and the rest
/// go on), then the properties as they are now.
pub fn manage(
    api: &Api,
    transport: &mut impl Transport,
    input: &ManageSites,
) -> Result<ToolResponse, Failure> {
    if input.add.is_empty() && input.remove.is_empty() {
        return Err(invalid("nothing to change: give add or remove"));
    }
    at_most(input.add.len() + input.remove.len(), "properties")?;
    let adds = input
        .add
        .iter()
        .map(|raw| property(raw))
        .collect::<Result<Vec<_>, _>>()?;
    let removes = input
        .remove
        .iter()
        .map(|raw| property(raw))
        .collect::<Result<Vec<_>, _>>()?;
    let mut results = Vec::new();
    for (action, method, list) in [
        ("added", Method::Put, &adds),
        ("removed", Method::Delete, &removes),
    ] {
        for site_url in list {
            let url = api.webmasters(&site_path(site_url));
            let answer = wire::change(transport, request(method, url))?;
            results.push(outcome("siteUrl", site_url, action, answer));
        }
    }
    let now = wire::sites(api, transport)?;
    for result in &mut results {
        if result["action"] == "added" {
            let level = now
                .iter()
                .find(|found| result["siteUrl"] == found.url.as_str())
                .map(|found| found.permission.clone());
            if let Some(level) = level {
                result.insert("permissionLevel".into(), json!(level));
            }
        }
    }
    let failed = failed(&results);
    let sites: Vec<Value> = now.iter().map(site).collect();
    structured(&json!({ "results": results, "failed": failed, "sites": sites }))
}
