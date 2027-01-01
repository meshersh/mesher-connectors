// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `openBrowser`, `getLiveView`, `listBrowsers` and `closeBrowsers`:
//! browser sessions, which stay open between calls.

use mesher_connectors_kit::time::format_day;
use mesher_connectors_kit::{Failure, structured, with_query};
use mesher_sdk::http::Method;
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::page::web_address;
use crate::{Api, decode, invalid, list, put, started, uuid, within};

/// Seconds a browser opened to be used by hand stays open without use.
const OPEN_SECONDS: u64 = 600;

/// Minutes a live view link can be opened for, unless the call says
/// otherwise.
const VIEW_MINUTES: u64 = 10;

/// How to open a browser.
#[derive(Debug, Default)]
pub(crate) struct Launch<'a> {
    /// Seconds without use after which it closes.
    pub(crate) keep_alive: u64,
    /// Whether to record it.
    pub(crate) recording: bool,
    /// The only hostnames it may reach, if any are named.
    pub(crate) allowed: Option<&'a [String]>,
    /// Hostnames it may not reach.
    pub(crate) blocked: &'a [String],
}

/// An open browser and the tab a tool works in.
#[derive(Debug, Clone)]
pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) target: Option<String>,
}

/// Opens a browser.
///
/// # Errors
///
/// [`Failure::Connector`] when an option is wrong, else as [`Api::send`].
pub(crate) fn open(api: &mut Api<'_>, launch: &Launch<'_>) -> Result<Session, Failure> {
    let seconds = within("keepAliveSeconds", launch.keep_alive, 10, 1200)?;
    let mut rules = Map::new();
    if let Some(allowed) = launch.allowed {
        rules.insert("allowedDomains".into(), domains("allowedDomains", allowed)?);
    }
    if !launch.blocked.is_empty() {
        let blocked = domains("blockedDomains", launch.blocked)?;
        rules.insert("deniedDomains".into(), blocked);
    }
    let path = with_query(
        "/devtools/browser",
        [
            ("keep_alive", Some((seconds * 1000).to_string())),
            ("targets", Some("true".to_owned())),
            ("recording", launch.recording.then(|| "true".to_owned())),
        ],
    );
    let body = (!rules.is_empty()).then(|| json!({ "guardrails": rules }));
    let answer = decode(&api.send(Method::Post, &path, body.as_ref())?)?;
    let tab = list(&answer["targets"])
        .iter()
        .find(|target| target["type"] == "page");
    Ok(Session {
        id: started(&answer["sessionId"])?,
        target: tab.and_then(|tab| tab["id"].as_str()).map(str::to_owned),
    })
}

/// Hostname patterns, refused when the API would.
fn domains(field: &str, names: &[String]) -> Result<Value, Failure> {
    if names.len() > 50 {
        return Err(invalid(format!("{field} takes at most 50 hostnames")));
    }
    let bad = names
        .iter()
        .find(|name| name.is_empty() || name.contains(['/', ':']) || name.matches('*').count() > 1);
    match bad {
        Some(name) => Err(invalid(format!(
            "{field} {name:?} is not a hostname such as example.com or *.example.com"
        ))),
        None => Ok(json!(names)),
    }
}

/// Closes the browser `id`: what Cloudflare says it is now, or the text of
/// its refusal.
///
/// # Errors
///
/// As [`Api::exchange`], and when the answer is not JSON.
pub(crate) fn close(api: &mut Api<'_>, id: &str) -> Result<Result<Value, String>, ConnectorError> {
    let path = format!("/devtools/browser/{id}");
    match api.exchange(Method::Delete, &path, None)? {
        Ok(response) => Ok(Ok(decode(&response)?["status"].clone())),
        Err(text) => Ok(Err(text)),
    }
}

/// `openBrowser`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OpenBrowser {
    url: Option<String>,
    keep_alive_seconds: Option<u64>,
    #[serde(default)]
    recording: bool,
    allowed_domains: Option<Vec<String>>,
    #[serde(default)]
    blocked_domains: Vec<String>,
    #[serde(default)]
    read_only: bool,
    link_minutes: Option<u64>,
}

/// Opens a browser at a page, with a link a person can watch and use it by.
pub(crate) fn open_browser(api: &mut Api<'_>, ask: &OpenBrowser) -> Result<ToolResponse, Failure> {
    if let Some(url) = &ask.url {
        web_address(url)?;
    }
    let keep_alive = ask.keep_alive_seconds.unwrap_or(OPEN_SECONDS);
    let view = View {
        mode: Mode::Tab,
        read_only: ask.read_only,
        minutes: within(
            "linkMinutes",
            ask.link_minutes.unwrap_or(VIEW_MINUTES),
            1,
            60,
        )?,
    };
    let launch = Launch {
        keep_alive,
        recording: ask.recording,
        allowed: ask.allowed_domains.as_deref(),
        blocked: &ask.blocked_domains,
    };
    let session = open(api, &launch)?;
    match visit(api, &session, ask.url.as_deref(), &view) {
        Ok(mut out) => {
            put(&mut out, "keepAliveSeconds", keep_alive);
            structured(&Value::Object(out))
        }
        Err(failure) => {
            // Nobody would know of this browser, and it costs until it
            // closes; a close that fails too leaves that to its idle time.
            let _ = close(api, &session.id);
            Err(failure)
        }
    }
}

/// Opens `url` in a tab of `session` and links to its live view.
fn visit(
    api: &mut Api<'_>,
    session: &Session,
    url: Option<&str>,
    view: &View,
) -> Result<Map<String, Value>, Failure> {
    let mut target = session.target.clone();
    let mut tab = Value::Null;
    if let Some(url) = url {
        let path = format!("/devtools/browser/{}/json/new", session.id);
        let path = with_query(&path, [("url", Some(url.to_owned()))]);
        tab = decode(&api.send(Method::Put, &path, None)?)?;
        target = tab["id"].as_str().map(str::to_owned);
    }
    let mut out = link(api, &session.id, target.as_deref(), view)?;
    put(&mut out, "url", tab["url"].clone());
    Ok(out)
}

/// What a live view shows.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    #[default]
    Tab,
    Full,
    Devtools,
}

/// A live view link to make.
#[derive(Debug, Clone, Copy)]
struct View {
    mode: Mode,
    read_only: bool,
    minutes: u64,
}

/// `getLiveView`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct GetLiveView {
    session_id: String,
    target_id: Option<String>,
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    read_only: bool,
    link_minutes: Option<u64>,
}

/// Links to the live view of an open browser.
pub(crate) fn live_view(api: &mut Api<'_>, ask: &GetLiveView) -> Result<ToolResponse, Failure> {
    let id = uuid("sessionId", &ask.session_id)?;
    let target = target_id(ask.target_id.as_deref())?;
    let view = View {
        mode: ask.mode,
        read_only: ask.read_only,
        minutes: within(
            "linkMinutes",
            ask.link_minutes.unwrap_or(VIEW_MINUTES),
            1,
            60,
        )?,
    };
    structured(&Value::Object(link(api, id, target, &view)?))
}

/// Makes a live view link of the tab `target` of the browser `id`.
fn link(
    api: &mut Api<'_>,
    id: &str,
    target: Option<&str>,
    view: &View,
) -> Result<Map<String, Value>, Failure> {
    let mut body = json!({ "mode": view.mode, "expiresInMs": view.minutes * 60_000 });
    if let Some(target) = target {
        body["targetId"] = json!(target);
    }
    if view.read_only {
        body["guardrails"] = json!({ "mode": "readonly" });
    }
    let path = format!("/devtools/browser/{id}/live_view");
    let answer = decode(&api.send(Method::Post, &path, Some(&body))?)?;
    let mut out = Map::new();
    put(&mut out, "sessionId", id);
    put(&mut out, "targetId", answer["id"].clone());
    put(
        &mut out,
        "liveViewUrl",
        answer["devtoolsFrontendUrl"].clone(),
    );
    put(&mut out, "readOnly", view.read_only);
    put(&mut out, "linkMinutes", view.minutes);
    Ok(out)
}

/// A tab's id, refused when it is not one.
///
/// # Errors
///
/// [`Failure::Connector`] when it holds anything but letters and digits.
pub(crate) fn target_id(id: Option<&str>) -> Result<Option<&str>, Failure> {
    match id {
        Some(id) if id.is_empty() || !id.bytes().all(|it| it.is_ascii_alphanumeric()) => {
            Err(invalid(format!(
                "targetId {id:?} is not a tab's id: listBrowsers with the sessionId shows them"
            )))
        }
        id => Ok(id),
    }
}

/// `listBrowsers`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ListBrowsers {
    session_id: Option<String>,
    limit: Option<u64>,
    offset: Option<u64>,
}

/// Lists the account's browsers, or answers one with its tabs.
pub(crate) fn list_browsers(
    api: &mut Api<'_>,
    ask: &ListBrowsers,
) -> Result<ToolResponse, Failure> {
    let browsers = if let Some(id) = &ask.session_id {
        vec![with_tabs(api, uuid("sessionId", id)?)?]
    } else {
        let limit = within("limit", ask.limit.unwrap_or(50), 1, 200)?;
        let path = with_query(
            "/devtools/session",
            [
                ("limit", Some(limit.to_string())),
                ("offset", ask.offset.map(|it| it.to_string())),
            ],
        );
        list(&api.get(&path)?).iter().map(browser).collect()
    };
    structured(&json!({ "browsers": browsers }))
}

/// The browser `id` with the tabs it has open.
fn with_tabs(api: &mut Api<'_>, id: &str) -> Result<Map<String, Value>, Failure> {
    let session = api.get(&format!("/devtools/session/{id}"))?;
    let mut out = browser(&session);
    if session["endTime"].is_null() {
        let tabs = api.get(&format!("/devtools/browser/{id}/json/list"))?;
        let tabs: Vec<Value> = list(&tabs)
            .iter()
            .map(|tab| {
                json!({
                    "targetId": tab["id"],
                    "type": tab["type"],
                    "url": tab["url"],
                    "title": tab["title"],
                })
            })
            .collect();
        out.insert("tabs".into(), Value::Array(tabs));
    }
    Ok(out)
}

/// A browser session, without the links that would let anyone in.
fn browser(session: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "sessionId", session["sessionId"].clone());
    put(&mut out, "open", session["endTime"].is_null());
    put(&mut out, "inUse", session["connectionId"].is_string());
    put(&mut out, "startedAt", moment(&session["startTime"]));
    put(&mut out, "endedAt", moment(&session["endTime"]));
    put(&mut out, "closeReason", session["closeReasonText"].clone());
    out
}

/// The ISO 8601 time of a JSON number of milliseconds since 1970, null for
/// anything else.
pub(crate) fn moment(value: &Value) -> Value {
    let Some(ms) = value.as_i64() else {
        return Value::Null;
    };
    let seconds = ms.div_euclid(1000);
    let (day, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    json!(format!(
        "{}T{:02}:{:02}:{:02}Z",
        format_day(day),
        time / 3600,
        time / 60 % 60,
        time % 60
    ))
}

/// `closeBrowsers`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct CloseBrowsers {
    session_ids: Vec<String>,
}

/// Closes browsers, each on its own.
pub(crate) fn close_all(api: &mut Api<'_>, ask: &CloseBrowsers) -> Result<ToolResponse, Failure> {
    within(
        "the number of sessionIds",
        ask.session_ids.len() as u64,
        1,
        20,
    )?;
    let ids = ask
        .session_ids
        .iter()
        .map(|id| uuid("sessionId", id))
        .collect::<Result<Vec<_>, _>>()?;
    let mut results = Vec::new();
    for id in ids {
        results.push(match close(api, id)? {
            Ok(status) => json!({ "sessionId": id, "status": status }),
            Err(error) => json!({ "sessionId": id, "error": error }),
        });
    }
    structured(&json!({ "results": results }))
}
