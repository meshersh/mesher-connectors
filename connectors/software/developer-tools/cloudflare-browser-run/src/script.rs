// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `runBrowserScript`: the agent's own code in a browser, new or already
//! open.
//!
//! A new browser is opened first and the script then sent to it, rather
//! than both in one request: the browser's id is then known even when the
//! script gets no answer, so the browser can still be closed.

use std::fmt::Write as _;

use mesher_connectors_kit::media::{encode_base64, media_block, structured_with};
use mesher_connectors_kit::{Failure, cut};
use mesher_sdk::http::{Method, Response};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::capture::mime;
use crate::sessions::{Launch, Session, close, open, target_id};
use crate::{
    Api, DEFAULT_CHARACTERS, DEFAULT_TIMEOUT, MAX_TIMEOUT, browser_ms, decode, invalid, list, put,
    tool_error, uuid, within,
};

/// Seconds without use after which a browser the call keeps open closes.
const KEPT_SECONDS: u64 = 300;

/// The same for one the call closes itself, should it be cut off before.
const CLOSED_SECONDS: u64 = 60;

/// The most console lines an answer holds, and characters of each.
const CONSOLE_LINES: usize = 50;
const CONSOLE_CHARACTERS: usize = 500;

/// Milliseconds each look at the page after the script may take.
const LOOK_MS: u64 = 15_000;

/// Reads what the page shows, as Playwright's accessibility snapshot.
const SNAPSHOT: &str = "async ({ page }) => ({ url: page.url(), title: await page.title(), \
                        snapshot: await page.locator('body').ariaSnapshot() })";

/// Pictures what the window shows.
const SCREENSHOT: &str = "async ({ page }) => await page.screenshot()";

/// What drives the browser in the script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Library {
    #[default]
    Playwright,
    Puppeteer,
    Cdp,
}

/// `runBrowserScript`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RunScript {
    code: String,
    #[serde(default)]
    library: Library,
    session_id: Option<String>,
    target_id: Option<String>,
    keep_open: Option<bool>,
    #[serde(default)]
    snapshot: bool,
    #[serde(default)]
    screenshot: bool,
    timeout_seconds: Option<u64>,
    keep_alive_seconds: Option<u64>,
    #[serde(default)]
    recording: bool,
    allowed_domains: Option<Vec<String>>,
    #[serde(default)]
    blocked_domains: Vec<String>,
}

/// Runs a script, looks at the page it leaves and closes the browser unless
/// it is to stay open.
pub(crate) fn run(api: &mut Api<'_>, ask: &RunScript) -> Result<ToolResponse, Failure> {
    if ask.code.trim().is_empty() {
        return Err(invalid("code is empty: give a function expression"));
    }
    let seconds = ask.timeout_seconds.unwrap_or(DEFAULT_TIMEOUT);
    let ms = within("timeoutSeconds", seconds, 1, MAX_TIMEOUT)? * 1000;
    let target = target_id(ask.target_id.as_deref())?;
    let keep = ask.keep_open.unwrap_or(ask.session_id.is_some());
    let session = match &ask.session_id {
        Some(id) => {
            let launches = ask.keep_alive_seconds.is_some()
                || ask.recording
                || ask.allowed_domains.is_some()
                || !ask.blocked_domains.is_empty();
            if launches {
                return Err(invalid(
                    "keepAliveSeconds, recording, allowedDomains and blockedDomains are set when \
                     a browser opens: leave them out with a sessionId",
                ));
            }
            Session {
                id: uuid("sessionId", id)?.to_owned(),
                target: target.map(str::to_owned),
            }
        }
        None if target.is_some() => return Err(invalid("targetId needs its sessionId")),
        None => {
            let idle = if keep { KEPT_SECONDS } else { CLOSED_SECONDS };
            let launch = Launch {
                keep_alive: ask.keep_alive_seconds.unwrap_or(idle),
                recording: ask.recording,
                allowed: ask.allowed_domains.as_deref(),
                blocked: &ask.blocked_domains,
            };
            open(api, &launch)?
        }
    };
    match drive(api, ask, &session, ms) {
        Ok((mut out, blocks)) => {
            put(&mut out, "sessionId", session.id.as_str());
            put(&mut out, "targetId", json!(session.target));
            let closed = !keep && {
                match close(api, &session.id) {
                    Ok(Ok(_)) => true,
                    Ok(Err(text)) => {
                        put(&mut out, "closeError", text);
                        false
                    }
                    Err(err) => {
                        put(&mut out, "closeError", unanswered(&err));
                        false
                    }
                }
            };
            put(&mut out, "open", !closed);
            structured_with(&Value::Object(out), blocks)
        }
        Err(mut text) => {
            // One given by sessionId is the caller's already, and may be what
            // is gone.
            if keep && ask.session_id.is_none() {
                let _ = write!(
                    text,
                    ". The browser is still open: sessionId {}",
                    session.id
                );
                if let Some(target) = &session.target {
                    let _ = write!(text, ", targetId {target}");
                }
            } else if !keep {
                // One that cannot be closed now closes when its idle time
                // is over.
                let _ = close(api, &session.id);
            }
            Err(tool_error(text))
        }
    }
}

/// The fields and content blocks of an answer.
type Parts = (Map<String, Value>, Vec<Value>);

/// Runs the script in `session` for up to `ms`, then takes the looks asked
/// for: the answer's parts, or why the script failed.
fn drive(api: &mut Api<'_>, ask: &RunScript, session: &Session, ms: u64) -> Result<Parts, String> {
    let response = send(api, session, &ask.code, ask.library, ms)?;
    let mut out = Map::new();
    let mut blocks = Vec::new();
    result(&response, &mut out, &mut blocks)?;
    if ask.snapshot {
        match look(api, session) {
            Ok(page) => {
                put(&mut out, "url", page["url"].clone());
                put(&mut out, "title", page["title"].clone());
                let whole = page["snapshot"].as_str().unwrap_or_default();
                put(&mut out, "snapshot", cut(whole, DEFAULT_CHARACTERS));
            }
            Err(text) => put(&mut out, "snapshotError", text),
        }
    }
    if ask.screenshot {
        match send(api, session, SCREENSHOT, Library::Playwright, LOOK_MS) {
            Ok(image) => {
                blocks.push(media_block("", "image/png", &encode_base64(&image.body)));
                put(&mut out, "screenshot", "image/png");
            }
            Err(text) => put(&mut out, "screenshotError", text),
        }
    }
    put(&mut out, "browserMs", json!(browser_ms(&response)));
    Ok((out, blocks))
}

/// Sends one script to `session`: the answer, or why there is none.
fn send(
    api: &mut Api<'_>,
    session: &Session,
    code: &str,
    library: Library,
    ms: u64,
) -> Result<Response, String> {
    let mut body = json!({ "code": code, "timeout": ms });
    if library != Library::Cdp {
        body["library"] = json!(library);
    }
    if let Some(target) = &session.target {
        body["targetId"] = json!(target);
    }
    let path = format!("/script/{}", session.id);
    match api.exchange(Method::Post, &path, Some(&body)) {
        Ok(exchange) => exchange,
        Err(err) => Err(unanswered(&err)),
    }
}

/// Why a request got no answer.
fn unanswered(err: &ConnectorError) -> String {
    format!("Cloudflare gave no usable answer: {err}")
}

/// The page's address, title and accessibility snapshot.
fn look(api: &mut Api<'_>, session: &Session) -> Result<Value, String> {
    let response = send(api, session, SNAPSHOT, Library::Playwright, LOOK_MS)?;
    let answer = decode(&response).map_err(|err| unanswered(&err))?;
    Ok(answer["result"].clone())
}

/// Puts what the script returned in `out`: JSON and text as `result`,
/// anything else as a content block, described by `file`.
fn result(
    response: &Response,
    out: &mut Map<String, Value>,
    blocks: &mut Vec<Value>,
) -> Result<(), String> {
    let mime = mime(response).unwrap_or("application/json");
    if mime == "application/json" {
        let answer = decode(response).map_err(|err| unanswered(&err))?;
        out.insert("result".into(), answer["result"].clone());
        let lines = console(&answer["meta"]["console"]);
        if !lines.is_empty() {
            put(out, "console", json!(lines));
        }
    } else if mime.starts_with("text/") {
        let text = String::from_utf8_lossy(&response.body).into_owned();
        put(out, "result", text);
    } else {
        let mime = if mime == "application/octet-stream" {
            sniffed(&response.body)
        } else {
            mime
        };
        put(
            out,
            "file",
            json!({ "mimeType": mime, "bytes": response.body.len() }),
        );
        let uri = "cloudflare-browser-run://script-output";
        blocks.push(media_block(uri, mime, &encode_base64(&response.body)));
    }
    Ok(())
}

/// The media type the first bytes of a file show: a script's screenshot or
/// PDF arrives as plain bytes.
fn sniffed(bytes: &[u8]) -> &'static str {
    const KINDS: [(&[u8], &str); 4] = [
        (b"\x89PNG", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"RIFF", "image/webp"),
        (b"%PDF", "application/pdf"),
    ];
    KINDS
        .iter()
        .find(|(magic, _)| bytes.starts_with(magic))
        .map_or("application/octet-stream", |(_, mime)| mime)
}

/// The last lines a script wrote to its console, as `level: text`.
pub(crate) fn console(calls: &Value) -> Vec<String> {
    let calls = list(calls);
    calls[calls.len().saturating_sub(CONSOLE_LINES)..]
        .iter()
        .map(|call| {
            let words: Vec<String> = list(&call["args"])
                .iter()
                .map(|arg| arg.as_str().map_or_else(|| arg.to_string(), str::to_owned))
                .collect();
            let level = call["level"].as_str().unwrap_or("log");
            cut(&format!("{level}: {}", words.join(" ")), CONSOLE_CHARACTERS)
        })
        .collect()
}
