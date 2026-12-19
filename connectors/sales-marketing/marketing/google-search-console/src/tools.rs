// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::Failure;
use mesher_sdk::ConnectorError;
use serde_json::{Map, Value};

use crate::wire::{Site, count, pick};

pub mod analytics;
pub mod inspect;
pub mod sitemaps;
pub mod sites;

/// The most items one call adds, removes, submits or inspects.
pub const MAX_ITEMS: usize = 20;

/// Input the API would refuse, refused before anything is sent.
pub fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// `value` when it is an http or https URL with a host.
pub fn web_url<'a>(value: &'a str, field: &str) -> Result<&'a str, Failure> {
    let rest = value
        .strip_prefix("https://")
        .or_else(|| value.strip_prefix("http://"))
        .unwrap_or_default();
    if rest.is_empty() || rest.starts_with('/') || rest.contains(char::is_whitespace) {
        return Err(invalid(format!(
            "{field} {value:?} is not a web address: give one such as https://www.example.com/"
        )));
    }
    Ok(value)
}

/// Refuses a list of more than [`MAX_ITEMS`] items.
pub fn at_most(count: usize, what: &str) -> Result<(), Failure> {
    if count > MAX_ITEMS {
        return Err(invalid(format!(
            "at most {MAX_ITEMS} {what} a call: split the list"
        )));
    }
    Ok(())
}

/// A property as Search Console writes it: `sc-domain:` stays, a URL gets
/// a trailing slash when it has no path, and a bare domain becomes a
/// Domain property.
pub fn property(raw: &str) -> Result<String, Failure> {
    let value = raw.trim();
    if let Some(domain) = value.strip_prefix("sc-domain:") {
        if domain.is_empty() || domain.contains(['/', ' ']) {
            return Err(invalid(format!("{raw:?} is not a domain property")));
        }
        return Ok(value.to_owned());
    }
    if value.contains("://") {
        let url = web_url(value, "site")?;
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        if rest.contains('/') {
            return Ok(url.to_owned());
        }
        return Ok(format!("{url}/"));
    }
    if value.is_empty() || !value.contains('.') || value.contains(['/', ' ', ':']) {
        return Err(invalid(format!(
            "site {raw:?} is not a property: give sc-domain:example.com, https://www.example.com/ or example.com"
        )));
    }
    Ok(format!("sc-domain:{}", value.to_lowercase()))
}

/// One change's result: `key` names what changed, `action` what was done
/// to it, `ok` whether it was, and `error` what a refusal said.
pub fn outcome(
    key: &str,
    name: &str,
    action: &str,
    answer: Result<(), String>,
) -> Map<String, Value> {
    let mut result = Map::new();
    result.insert(key.into(), Value::String(name.into()));
    result.insert("action".into(), Value::String(action.into()));
    result.insert("ok".into(), Value::Bool(answer.is_ok()));
    if let Err(error) = answer {
        result.insert("error".into(), Value::String(error));
    }
    result
}

/// How many of `results` failed.
pub fn failed(results: &[Map<String, Value>]) -> usize {
    results
        .iter()
        .filter(|result| result["ok"] == false)
        .count()
}

/// A property as the tools give it.
pub fn site(site: &Site) -> Value {
    let mut out = Map::new();
    out.insert("siteUrl".into(), Value::String(site.url.clone()));
    out.insert(
        "permissionLevel".into(),
        Value::String(site.permission.clone()),
    );
    let kind = if site.url.starts_with("sc-domain:") {
        "domain"
    } else if site.url.starts_with("sc-") {
        "platform"
    } else {
        "urlPrefix"
    };
    out.insert("kind".into(), Value::String(kind.into()));
    out.extend(pick(
        &site.entry,
        &[
            ("platform", "/platformProperty/platform"),
            ("handle", "/platformProperty/handle"),
        ],
    ));
    Value::Object(out)
}

/// A sitemap as the tools give it: counts as numbers.
pub fn sitemap(sitemap: &Value) -> Value {
    let mut out = pick(
        sitemap,
        &[
            ("path", "/path"),
            ("type", "/type"),
            ("isSitemapsIndex", "/isSitemapsIndex"),
            ("isPending", "/isPending"),
            ("lastSubmitted", "/lastSubmitted"),
            ("lastDownloaded", "/lastDownloaded"),
        ],
    );
    for key in ["errors", "warnings"] {
        if let Some(value) = sitemap.get(key) {
            out.insert(key.into(), count(value));
        }
    }
    if let Some(contents) = sitemap.get("contents").and_then(Value::as_array) {
        let contents = contents
            .iter()
            .map(|content| {
                let mut item = pick(content, &[("type", "/type")]);
                if let Some(submitted) = content.get("submitted") {
                    item.insert("submitted".into(), count(submitted));
                }
                Value::Object(item)
            })
            .collect();
        out.insert("contents".into(), Value::Array(contents));
    }
    Value::Object(out)
}
