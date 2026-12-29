// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `readPage` and `extractData`: what a rendered page says.

use mesher_connectors_kit::media::{media_block, structured_with};
use mesher_connectors_kit::{Failure, cut, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::page::{PAGE_FIELDS, Page};
use crate::{Api, DEFAULT_CHARACTERS, browser_ms, decode, invalid, list, parse, put};

/// What `readPage` can answer of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Format {
    Markdown,
    Html,
    Links,
    AccessibilityTree,
    Screenshot,
    /// The elements that match `elements`; not named in `formats`.
    #[serde(skip)]
    Elements,
}

impl Format {
    /// What the API calls it: its endpoint, its name among a snapshot's
    /// `formats` and its key in a snapshot's result.
    fn wire(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::Html => "content",
            Self::Links => "links",
            Self::AccessibilityTree => "accessibilityTree",
            Self::Screenshot => "screenshot",
            Self::Elements => "scrape",
        }
    }
}

/// `readPage`'s own input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReadPage {
    #[serde(default = "markdown")]
    formats: Vec<Format>,
    #[serde(default)]
    elements: Vec<String>,
    #[serde(default)]
    visible_links_only: bool,
    #[serde(default)]
    internal_links_only: bool,
    tree_root: Option<String>,
    max_characters: Option<usize>,
}

/// The format a call that names none gets.
fn markdown() -> Vec<Format> {
    vec![Format::Markdown]
}

/// Answers a page in every format asked for, from one rendering.
pub(crate) fn page(
    api: &mut Api<'_>,
    mut input: Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let page = Page::take(&mut input, &PAGE_FIELDS)?;
    let ask: ReadPage = parse(input)?;
    let mut formats: Vec<Format> = Vec::new();
    for format in ask.formats {
        if !formats.contains(&format) {
            formats.push(format);
        }
    }
    let mut body = page.body()?;
    if !ask.elements.is_empty() {
        formats.push(Format::Elements);
        let elements: Vec<Value> = ask
            .elements
            .iter()
            .map(|selector| json!({ "selector": selector }))
            .collect();
        body.insert("elements".into(), Value::Array(elements));
    }
    if ask.visible_links_only {
        body.insert("visibleLinksOnly".into(), json!(true));
    }
    if ask.internal_links_only {
        body.insert("excludeExternalLinks".into(), json!(true));
    }
    if let Some(root) = &ask.tree_root {
        body.insert("root".into(), json!(root));
        // Given a root the API would answer every node, layout included.
        body.insert("interestingOnly".into(), json!(true));
    }
    let endpoint = match formats.as_slice() {
        [] => return Err(invalid("give at least one of formats and elements")),
        [Format::Screenshot] => {
            return Err(invalid("for a screenshot alone, call takeScreenshot"));
        }
        [only] => only.wire(),
        several => {
            let names: Vec<&str> = several.iter().map(|format| format.wire()).collect();
            body.insert("formats".into(), json!(names));
            "snapshot"
        }
    };
    let path = page.path(&format!("/{endpoint}"));
    let response = api.send(Method::Post, &path, Some(&Value::Object(body)))?;
    let answer = decode(&response)?;
    let most = ask.max_characters.unwrap_or(DEFAULT_CHARACTERS);
    let mut out = about(&answer, page.url.as_deref());
    let mut blocks = Vec::new();
    let mut truncated: Vec<&str> = Vec::new();
    for format in &formats {
        // One format alone is the result itself, but for the tree, which
        // is under its name either way.
        let result = &answer["result"];
        let part = if formats.len() == 1 && *format != Format::AccessibilityTree {
            result
        } else {
            &result[format.wire()]
        };
        match format {
            Format::Markdown => text(&mut out, "markdown", part, most, &mut truncated),
            Format::Html => text(&mut out, "html", part, most, &mut truncated),
            Format::Links => put(&mut out, "links", part.clone()),
            // Null when treeRoot matches nothing: said, not left out.
            Format::AccessibilityTree => {
                out.insert("accessibilityTree".into(), part.clone());
            }
            Format::Elements => put(&mut out, "elements", elements(part)),
            Format::Screenshot => {
                let data = part.as_str().unwrap_or_default();
                blocks.push(media_block("", "image/png", data));
                put(&mut out, "screenshot", "image/png");
            }
        }
    }
    if !truncated.is_empty() {
        put(&mut out, "truncated", json!(truncated));
    }
    put(&mut out, "browserMs", json!(browser_ms(&response)));
    structured_with(&Value::Object(out), blocks)
}

/// Where the page was found and what it answered: its final address, HTTP
/// status and title.
fn about(answer: &Value, asked: Option<&str>) -> Map<String, Value> {
    let meta = &answer["meta"];
    let mut out = Map::new();
    put(&mut out, "url", json!(meta["finalUrl"].as_str().or(asked)));
    put(&mut out, "status", meta["status"].clone());
    put(&mut out, "title", meta["title"].clone());
    out
}

/// Puts the text `value` in `out` as `key`, cut to `most` characters and
/// then named in `truncated`.
fn text<'a>(
    out: &mut Map<String, Value>,
    key: &'a str,
    value: &Value,
    most: usize,
    truncated: &mut Vec<&'a str>,
) {
    let whole = value.as_str().unwrap_or_default();
    let kept = cut(whole, most);
    if kept != whole {
        truncated.push(key);
    }
    put(out, key, kept);
}

/// The elements each selector matched, with their attributes by name and
/// without their place on the page.
fn elements(value: &Value) -> Value {
    list(value)
        .iter()
        .map(|found| {
            let matches: Vec<Value> = list(&found["results"])
                .iter()
                .map(|element| {
                    let attributes: Map<String, Value> = list(&element["attributes"])
                        .iter()
                        .filter_map(|it| it["name"].as_str().zip(it.get("value")))
                        .map(|(name, value)| (name.to_owned(), value.clone()))
                        .collect();
                    json!({
                        "text": element["text"],
                        "html": element["html"],
                        "attributes": attributes,
                    })
                })
                .collect();
            json!({ "selector": found["selector"], "matches": matches })
        })
        .collect()
}

/// `extractData`'s own input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExtractData {
    prompt: Option<String>,
    schema: Option<Map<String, Value>>,
    model: Option<String>,
}

/// Answers the data an AI model reads from a page.
pub(crate) fn extract(
    api: &mut Api<'_>,
    mut input: Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let page = Page::take(&mut input, &PAGE_FIELDS)?;
    let ask: ExtractData = parse(input)?;
    let mut body = page.body()?;
    let options = ai_options(
        ask.prompt.as_deref(),
        ask.schema.as_ref(),
        ask.model.as_deref(),
    )?;
    body.extend(options);
    let response = api.send(
        Method::Post,
        &page.path("/json"),
        Some(&Value::Object(body)),
    )?;
    let answer = decode(&response)?;
    let mut out = about(&answer, page.url.as_deref());
    out.insert("data".into(), answer["result"].clone());
    put(&mut out, "browserMs", json!(browser_ms(&response)));
    structured(&Value::Object(out))
}

/// The API's options of an AI extraction: what to extract, in what shape,
/// with which model.
///
/// # Errors
///
/// [`Failure::Connector`] when neither says what to extract, or the model is
/// not one Cloudflare hosts (another provider's needs its key in the call).
pub(crate) fn ai_options(
    prompt: Option<&str>,
    schema: Option<&Map<String, Value>>,
    model: Option<&str>,
) -> Result<Map<String, Value>, Failure> {
    if prompt.is_none() && schema.is_none() {
        return Err(invalid("give a prompt, a schema or both"));
    }
    let mut out = Map::new();
    put(&mut out, "prompt", json!(prompt));
    if let Some(schema) = schema {
        let format = json!({ "type": "json_schema", "json_schema": schema });
        out.insert("response_format".into(), format);
    }
    if let Some(model) = model {
        if !model.starts_with("workers-ai/") {
            return Err(invalid(format!(
                "model {model:?} is not one of Workers AI: give workers-ai/ and its name, such as \
                 workers-ai/@cf/meta/llama-3.3-70b-instruct-fp8-fast"
            )));
        }
        out.insert("custom_ai".into(), json!([{ "model": model }]));
    }
    Ok(out)
}
