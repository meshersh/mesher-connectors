// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `takeScreenshot` and `createPdf`: a rendered page as a file.

use mesher_connectors_kit::Failure;
use mesher_connectors_kit::media::{encode_base64, media_block, structured_with};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::{Method, Response};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::page::{PAGE_FIELDS, Page};
use crate::{Api, browser_ms, invalid, parse, put};

/// An image file's format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ImageFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
}

/// `takeScreenshot`'s own input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TakeScreenshot {
    #[serde(default)]
    full_page: bool,
    selector: Option<String>,
    #[serde(default)]
    format: ImageFormat,
    quality: Option<u8>,
    #[serde(default)]
    transparent: bool,
    #[serde(default)]
    scroll_first: bool,
}

/// Answers a picture of a page.
pub(crate) fn screenshot(
    api: &mut Api<'_>,
    mut input: Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let page = Page::take(&mut input, &PAGE_FIELDS)?;
    let ask: TakeScreenshot = parse(input)?;
    let mut body = page.body()?;
    let mut options = Map::new();
    options.insert("type".into(), json!(ask.format));
    if let Some(quality) = ask.quality {
        if ask.format == ImageFormat::Png {
            return Err(invalid("quality needs format jpeg or webp: png has none"));
        }
        options.insert("quality".into(), json!(quality));
    }
    if ask.full_page {
        options.insert("fullPage".into(), json!(true));
    }
    if ask.transparent {
        options.insert("omitBackground".into(), json!(true));
    }
    body.insert("screenshotOptions".into(), Value::Object(options));
    put(&mut body, "selector", json!(ask.selector));
    if ask.scroll_first {
        body.insert("scrollPage".into(), json!(true));
    }
    let response = api.send(
        Method::Post,
        &page.path("/screenshot"),
        Some(&Value::Object(body)),
    )?;
    file(&page, &response, "image/png", "")
}

/// `createPdf`'s own input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreatePdf {
    paper: Option<Paper>,
    #[serde(default)]
    landscape: bool,
    margin: Option<String>,
    #[serde(default = "yes")]
    background: bool,
    scale: Option<f64>,
    page_ranges: Option<String>,
    header_html: Option<String>,
    footer_html: Option<String>,
    #[serde(default)]
    outline: bool,
}

/// A paper size.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Paper {
    Letter,
    Legal,
    Tabloid,
    Ledger,
    A0,
    A1,
    A2,
    A3,
    A4,
    A5,
    A6,
}

/// The default of `background`: a PDF looks like the page.
const fn yes() -> bool {
    true
}

/// Answers a page as a PDF document.
pub(crate) fn pdf(
    api: &mut Api<'_>,
    mut input: Map<String, Value>,
) -> Result<ToolResponse, Failure> {
    let page = Page::take(&mut input, &PAGE_FIELDS)?;
    let ask: CreatePdf = parse(input)?;
    let mut body = page.body()?;
    let mut options = Map::new();
    put(&mut options, "format", json!(ask.paper));
    if ask.landscape {
        options.insert("landscape".into(), json!(true));
    }
    if let Some(margin) = &ask.margin {
        let all = json!({ "top": margin, "right": margin, "bottom": margin, "left": margin });
        options.insert("margin".into(), all);
    }
    options.insert("printBackground".into(), json!(ask.background));
    put(&mut options, "scale", json!(ask.scale));
    put(&mut options, "pageRanges", json!(ask.page_ranges));
    if ask.header_html.is_some() || ask.footer_html.is_some() {
        // One left out would print Chrome's own: the date, title and
        // address.
        let blank = || "<span></span>".to_owned();
        let header = ask.header_html.unwrap_or_else(blank);
        let footer = ask.footer_html.unwrap_or_else(blank);
        options.insert("displayHeaderFooter".into(), json!(true));
        options.insert("headerTemplate".into(), json!(header));
        options.insert("footerTemplate".into(), json!(footer));
    }
    if ask.outline {
        options.insert("outline".into(), json!(true));
    }
    options.insert("timeout".into(), body["actionTimeout"].clone());
    body.insert("pdfOptions".into(), Value::Object(options));
    let response = api.send(Method::Post, &page.path("/pdf"), Some(&Value::Object(body)))?;
    file(
        &page,
        &response,
        "application/pdf",
        "cloudflare-browser-run://page.pdf",
    )
}

/// A tool answer with the file in `response` as a content block, and its
/// type and size as structured content.
fn file(
    page: &Page,
    response: &Response,
    fallback: &str,
    uri: &str,
) -> Result<ToolResponse, Failure> {
    let mime = mime(response).unwrap_or(fallback);
    let mut out = Map::new();
    put(&mut out, "url", json!(page.url));
    put(&mut out, "mimeType", mime);
    put(&mut out, "bytes", json!(response.body.len()));
    put(&mut out, "browserMs", json!(browser_ms(response)));
    let block = media_block(uri, mime, &encode_base64(&response.body));
    structured_with(&Value::Object(out), vec![block])
}

/// The media type an answer says it has, without parameters.
pub(crate) fn mime(response: &Response) -> Option<&str> {
    let value = response.header("content-type")?;
    let end = value.find(';').unwrap_or(value.len());
    Some(value[..end].trim())
}
