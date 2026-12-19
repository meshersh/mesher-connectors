// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Requests and answers every tool shares: sending, copying fields out of
//! an answer, and finding the property a call names among the user's.
//!
//! The API refuses with a `google.rpc.Status`
//! (`{"error": {"code", "message", "status"}}`): tool errors quote its
//! message, as the kit does.

use mesher_connectors_kit::{Failure, Transport, encode, fetch as kit_fetch, refusal};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Request;
use serde_json::{Map, Value};

use crate::tools::invalid;
use crate::{Api, PROVIDER, get};

/// The most choices an error lists when a name matches several.
const MAX_CHOICES: usize = 20;

/// Sends `request` and reads its JSON answer; a refusal stops the tool
/// with a tool error.
pub fn fetch(transport: &mut impl Transport, request: Request) -> Result<Value, Failure> {
    kit_fetch(transport, PROVIDER, request)
}

/// Sends `request`, whose answer has no body (adding or removing a
/// property or a sitemap): what a refusal says, for a tool that reports
/// each change on its own.
pub fn change(
    transport: &mut impl Transport,
    request: Request,
) -> Result<Result<(), String>, Failure> {
    let response = transport.send(request)?;
    if (200..300).contains(&response.status) {
        Ok(Ok(()))
    } else {
        Ok(Err(refusal(PROVIDER, &response)))
    }
}

/// Sends `request`: its JSON answer, or what a refusal says, for a tool
/// that reports each item on its own.
pub fn attempt(
    transport: &mut impl Transport,
    request: Request,
) -> Result<Result<Value, String>, Failure> {
    match fetch(transport, request) {
        Ok(value) => Ok(Ok(value)),
        Err(Failure::Api(refusal)) => Ok(Err(text_of(&refusal))),
        Err(other) => Err(other),
    }
}

/// The text of a tool error.
pub fn text_of(response: &ToolResponse) -> String {
    let blocks: Value = serde_json::from_str(&response.content).unwrap_or_default();
    blocks
        .pointer("/0/text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// The array under `key`, or none.
pub fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value
        .get(key)
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
}

/// The string at `pointer`, or empty.
pub fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value
        .pointer(pointer)
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// An object of the fields of `value` at each `(name, pointer)` that it
/// has.
pub fn pick(value: &Value, fields: &[(&str, &str)]) -> Map<String, Value> {
    let mut out = Map::new();
    for (name, pointer) in fields {
        if let Some(found) = value.pointer(pointer) {
            out.insert((*name).to_owned(), found.clone());
        }
    }
    out
}

/// A count the API sends as an int64 string, as a number.
pub fn count(value: &Value) -> Value {
    match value {
        Value::String(digits) => digits
            .parse::<u64>()
            .map_or_else(|_| value.clone(), Value::from),
        other => other.clone(),
    }
}

/// The path of a property's resources: `sites/<encoded site>`.
pub fn site_path(site: &str) -> String {
    format!("sites/{}", encode(site))
}

/// A property the user reaches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site {
    pub url: String,
    pub permission: String,
    pub entry: Value,
}

/// Every property the user reaches.
pub fn sites(api: &Api, transport: &mut impl Transport) -> Result<Vec<Site>, Failure> {
    let answer = fetch(transport, get(api.webmasters("sites")))?;
    Ok(array(&answer, "siteEntry")
        .iter()
        .map(|entry| Site {
            url: text(entry, "/siteUrl").to_owned(),
            permission: text(entry, "/permissionLevel").to_owned(),
            entry: entry.clone(),
        })
        .collect())
}

/// Whether `site` is written the way Search Console writes a property,
/// so it can be used without looking it up.
pub fn is_exact(site: &str) -> bool {
    site.starts_with("sc-domain:")
        || site.starts_with("sc-creator-profile:")
        || ((site.starts_with("https://") || site.starts_with("http://")) && site.ends_with('/'))
}

/// A property written loosely, for comparing: no `sc-domain:`, scheme,
/// `www.` or trailing slash, in lower case.
fn loose(site: &str) -> String {
    let lower = site.trim().to_lowercase();
    let rest = lower.strip_prefix("sc-domain:").unwrap_or(&lower);
    let rest = rest.split_once("://").map_or(rest, |(_, rest)| rest);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.trim_end_matches('/').to_owned()
}

/// The property a call names (as Search Console writes it, or loosely
/// such as `example.com`), else the `site` input, else the user's only
/// property.
pub fn site(
    api: &Api,
    transport: &mut impl Transport,
    given: Option<&str>,
) -> Result<String, Failure> {
    let given = given
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .or(api.site.as_deref());
    if let Some(exact) = given.filter(|site| is_exact(site)) {
        return Ok(exact.to_owned());
    }
    let sites = sites(api, transport)?;
    let found: Vec<&Site> = match given {
        Some(name) => matching(&sites, name),
        None => sites.iter().collect(),
    };
    match found.as_slice() {
        [one] => Ok(one.url.clone()),
        [] if sites.is_empty() => Err(invalid(
            "this Google account has no Search Console property: add one with manageSites",
        )),
        [] => Err(invalid(format!(
            "no property matches {:?}: you have {}",
            given.unwrap_or_default(),
            choices(&sites.iter().collect::<Vec<_>>())
        ))),
        several => Err(invalid(format!(
            "pass site as Search Console writes it: {} match: {}",
            several.len(),
            choices(several)
        ))),
    }
}

/// The properties `name` matches: the one it writes exactly (with or
/// without the trailing slash, or as `sc-domain:<name>`), else those it
/// writes loosely.
fn matching<'a>(sites: &'a [Site], name: &str) -> Vec<&'a Site> {
    let lower = name.to_lowercase();
    let exact: Vec<&Site> = sites
        .iter()
        .filter(|site| {
            let url = site.url.to_lowercase();
            url == lower || url == format!("{lower}/") || url == format!("sc-domain:{lower}")
        })
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    let wanted = loose(name);
    sites
        .iter()
        .filter(|site| loose(&site.url) == wanted)
        .collect()
}

/// Properties to pick from, for an error.
fn choices(sites: &[&Site]) -> String {
    let mut listed: Vec<String> = sites
        .iter()
        .take(MAX_CHOICES)
        .map(|site| format!("{} ({})", site.url, site.permission))
        .collect();
    if sites.len() > MAX_CHOICES {
        listed.push(format!("and {} more", sites.len() - MAX_CHOICES));
    }
    listed.join(", ")
}

/// The host of an http or https URL, in lower case.
pub fn host_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.split(['/', '?', '#', ':'])
        .next()
        .unwrap_or_default()
        .to_lowercase()
}

/// The verified property that covers `url`: the longest URL-prefix
/// property it starts with, else the Domain property of its host.
pub fn covering<'a>(sites: &'a [Site], url: &str) -> Option<&'a Site> {
    let host = host_of(url);
    let lower = url.to_lowercase();
    sites
        .iter()
        .filter(|site| site.permission != "SITE_UNVERIFIED_USER")
        .filter_map(|site| {
            if let Some(domain) = site.url.strip_prefix("sc-domain:") {
                let domain = domain.to_lowercase();
                let covers = host == domain || host.ends_with(&format!(".{domain}"));
                return covers.then_some((0, site));
            }
            lower
                .starts_with(&site.url.to_lowercase())
                .then_some((site.url.len(), site))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, site)| site)
}
