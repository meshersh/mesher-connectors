// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Cloudflare Browser Run (formerly Browser Rendering) through its REST API
//! at `https://api.cloudflare.com/client/v4/accounts/<account>/browser-run`:
//! rendered pages read, captured and turned into data; sites crawled;
//! scripts run in a browser; and browser sessions opened, watched and
//! closed.
//!
//! The host signs every request with `Authorization: Bearer <API token>`
//! after it leaves the component, so this code never sees the token.
//! Cloudflare refuses with `{"success": false, "errors": [{"code",
//! "message", "detail"}]}`, and answers a missing token, a wrong one and one
//! without the permission alike (401, code 10000), so a 401 is followed by
//! a token check that tells them apart.
//!
//! The host gives an API 30 seconds to start answering. Every request that
//! works in a browser therefore carries a shorter limit of its own
//! ([`MAX_TIMEOUT`]), so Cloudflare says what was slow before the host
//! hangs up.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::Duration;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, finish,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

mod capture;
mod crawl;
mod page;
mod read;
mod recording;
mod script;
mod sessions;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where Cloudflare's API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.cloudflare.com/client/v4";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-cloudflare-browser-run/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Cloudflare";

/// Where users make an API token.
const KEY_PAGE: &str = "https://dash.cloudflare.com/profile/api-tokens";

/// Seconds a page or a script gets unless the call says otherwise.
pub(crate) const DEFAULT_TIMEOUT: u64 = 25;

/// The most seconds a page or a script may take: the host stops waiting for
/// an answer after 30.
pub(crate) const MAX_TIMEOUT: u64 = 28;

/// The characters of a page's text a tool answers unless the call says
/// otherwise.
pub(crate) const DEFAULT_CHARACTERS: usize = 40_000;

/// The connector.
#[derive(Debug)]
pub struct CloudflareBrowserRun;

impl Connector for CloudflareBrowserRun {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, &mut Sleep))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(CloudflareBrowserRun);

/// Waits between checks of a running crawl.
pub trait Pause {
    /// Waits `seconds`.
    fn pause(&mut self, seconds: u64);
}

/// The real wait, on the component's clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct Sleep;

impl Pause for Sleep {
    fn pause(&mut self, seconds: u64) {
        std::thread::sleep(Duration::from_secs(seconds));
    }
}

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ReadPage,
    TakeScreenshot,
    CreatePdf,
    ExtractData,
    CrawlSite,
    GetCrawl,
    CancelCrawl,
    RunBrowserScript,
    OpenBrowser,
    GetLiveView,
    ListBrowsers,
    CloseBrowsers,
    GetRecording,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "readPage" => Ok(Self::ReadPage),
            "takeScreenshot" => Ok(Self::TakeScreenshot),
            "createPdf" => Ok(Self::CreatePdf),
            "extractData" => Ok(Self::ExtractData),
            "crawlSite" => Ok(Self::CrawlSite),
            "getCrawl" => Ok(Self::GetCrawl),
            "cancelCrawl" => Ok(Self::CancelCrawl),
            "runBrowserScript" => Ok(Self::RunBrowserScript),
            "openBrowser" => Ok(Self::OpenBrowser),
            "getLiveView" => Ok(Self::GetLiveView),
            "listBrowsers" => Ok(Self::ListBrowsers),
            "closeBrowsers" => Ok(Self::CloseBrowsers),
            "getRecording" => Ok(Self::GetRecording),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    pause: &mut dyn Pause,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut api = Api {
        base: settings.base_url("base_url", DEFAULT_BASE_URL),
        account: account(settings.value("account_id").as_deref())?,
        transport,
        pause,
    };
    match tool {
        Tool::ReadPage => read::page(&mut api, request.json()?),
        Tool::TakeScreenshot => capture::screenshot(&mut api, request.json()?),
        Tool::CreatePdf => capture::pdf(&mut api, request.json()?),
        Tool::ExtractData => read::extract(&mut api, request.json()?),
        Tool::CrawlSite => crawl::start(&mut api, request.json()?),
        Tool::GetCrawl => crawl::get(&mut api, &request.json()?),
        Tool::CancelCrawl => crawl::cancel(&mut api, &request.json()?),
        Tool::RunBrowserScript => script::run(&mut api, &request.json()?),
        Tool::OpenBrowser => sessions::open_browser(&mut api, &request.json()?),
        Tool::GetLiveView => sessions::live_view(&mut api, &request.json()?),
        Tool::ListBrowsers => sessions::list_browsers(&mut api, &request.json()?),
        Tool::CloseBrowsers => sessions::close_all(&mut api, &request.json()?),
        Tool::GetRecording => recording::get(&mut api, &request.json()?),
    }
}

/// The account's id, from the `account_id` input: the id itself, or a
/// dashboard address that holds it.
///
/// # Errors
///
/// [`Failure::Connector`] when it is missing or holds no account id.
fn account(value: Option<&str>) -> Result<String, Failure> {
    let Some(value) = value else {
        return Err(invalid(
            "the account_id input is not set: run mesher cloudflare-browser-run tools auth login \
             and give your Cloudflare account ID, the 32 characters after dash.cloudflare.com/",
        ));
    };
    value
        .split(['/', '?', '#'])
        .find(|part| part.len() == 32 && part.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| {
            invalid(format!(
                "the account_id input {value:?} holds no Cloudflare account ID: give the 32 \
                 hexadecimal characters after dash.cloudflare.com/"
            ))
        })
}

/// A refusal of the tool's input, before anything is sent.
pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A tool error the model can act on.
pub(crate) fn tool_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// The fields of `input` as a `T`.
///
/// # Errors
///
/// [`Failure::Connector`] naming the field that is wrong.
pub(crate) fn parse<T: DeserializeOwned>(input: Map<String, Value>) -> Result<T, Failure> {
    serde_json::from_value(Value::Object(input)).map_err(|err| invalid(err.to_string()))
}

/// `value`, refused outside `least..=most`.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field`.
pub(crate) fn within(field: &str, value: u64, least: u64, most: u64) -> Result<u64, Failure> {
    if (least..=most).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} is {value}: give {least} to {most}"
        )))
    }
}

/// What Cloudflare answered: a 2xx answer, or the text of its refusal.
pub(crate) type Exchange = Result<Response, String>;

/// The account's API, the transport that reaches it and the clock.
pub(crate) struct Api<'a> {
    /// Where the API is, such as [`DEFAULT_BASE_URL`].
    base: String,
    /// The account's id.
    account: String,
    transport: &'a mut dyn Transport,
    pub(crate) pause: &'a mut dyn Pause,
}

impl Api<'_> {
    /// Sends a request of `path` (with its query) under the account's
    /// `browser-run`, with `body` as JSON when there is one: the answer, or
    /// the refusal's text.
    ///
    /// # Errors
    ///
    /// [`ConnectorError::Upstream`] when the request fails.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    pub(crate) fn exchange(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Exchange, ConnectorError> {
        let url = format!("{}/accounts/{}/browser-run{path}", self.base, self.account);
        let mut request = Request::new(method, url).header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request.json(body).expect("a JSON value always encodes");
        }
        let response = self.transport.send(request)?;
        if (200..300).contains(&response.status) {
            return Ok(Ok(response));
        }
        let mut text = refusal(&response);
        if [401, 403].contains(&response.status) {
            text.push_str(&self.token_check());
        } else {
            text.push_str(&hint(&response, path));
        }
        Ok(Err(text))
    }

    /// As [`Api::exchange`], a refusal ending the tool.
    ///
    /// # Errors
    ///
    /// [`Failure::Api`] quoting the refusal, else as [`Api::exchange`].
    pub(crate) fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Response, Failure> {
        self.exchange(method, path, body)?.map_err(tool_error)
    }

    /// GETs `path` and decodes the JSON answer.
    ///
    /// # Errors
    ///
    /// As [`Api::send`], and when the answer is not JSON.
    pub(crate) fn get(&mut self, path: &str) -> Result<Value, Failure> {
        Ok(decode(&self.send(Method::Get, path, None)?)?)
    }

    /// Why a request was refused as unauthorized: whether the token itself
    /// works, by Cloudflare's own check for a user's token, then for an
    /// account's.
    fn token_check(&mut self) -> String {
        let paths = [
            "/user/tokens/verify".to_owned(),
            format!("/accounts/{}/tokens/verify", self.account),
        ];
        let mut said = String::new();
        for path in paths {
            let request = Request::get(format!("{}{path}", self.base));
            let sent = self
                .transport
                .send(request.header("user-agent", USER_AGENT));
            let Ok(response) = sent else { continue };
            if response.status == 200 {
                let body: Value = serde_json::from_slice(&response.body).unwrap_or_default();
                let status = body["result"]["status"].as_str().unwrap_or("unknown");
                return if status == "active" {
                    format!(
                        ". The API token itself works, but not for Browser Run on account {}: \
                         give it the permission Browser Run - Edit on that account, and check \
                         the account_id input",
                        self.account
                    )
                } else {
                    format!(". The API token's status is {status}: make a new one at {KEY_PAGE}")
                };
            }
            said = refusal(&response);
        }
        if !said.is_empty() {
            said = format!(" (its token check: {said})");
        }
        format!(
            ". The API token was refused{said}: make one with the permission Browser Run - Edit \
             at {KEY_PAGE}, then run mesher cloudflare-browser-run tools auth logout and auth \
             login again"
        )
    }
}

/// The JSON of a 2xx answer.
///
/// # Errors
///
/// [`ConnectorError::Upstream`] when it is not JSON.
pub(crate) fn decode(response: &Response) -> Result<Value, ConnectorError> {
    serde_json::from_slice(&response.body).map_err(|err| {
        ConnectorError::Upstream(format!(
            "{PROVIDER} sent an answer that could not be read: {err}"
        ))
    })
}

/// The id of what a request started.
///
/// # Errors
///
/// [`ConnectorError::Upstream`] when the answer holds none.
pub(crate) fn started(id: &Value) -> Result<String, ConnectorError> {
    id.as_str().map(str::to_owned).ok_or_else(|| {
        ConnectorError::Upstream(format!("{PROVIDER} did not say the id of what it started"))
    })
}

/// The browser time a request took, in milliseconds, as Cloudflare bills it.
pub(crate) fn browser_ms(response: &Response) -> Option<u64> {
    response.header("x-browser-ms-used")?.trim().parse().ok()
}

/// What a refusal says: `Cloudflare answered <status>: <message> (<code>)`,
/// where a script failed, and what it had written to its console.
fn refusal(response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let parsed: Value = serde_json::from_str(&body).unwrap_or_default();
    let errors: Vec<String> = list(&parsed["errors"])
        .iter()
        .filter_map(|error| {
            let message = error["message"].as_str()?.trim().trim_end_matches('.');
            let mut text = format!("{message} ({})", error["code"]);
            if let Some(detail) = error["detail"].as_str() {
                let _ = write!(text, ", {detail}");
            }
            Some(text)
        })
        .collect();
    let message = if errors.is_empty() {
        body.trim().to_owned()
    } else {
        errors.join("; ")
    };
    let mut text = format!("{PROVIDER} answered {}", response.status);
    if !message.is_empty() {
        let _ = write!(text, ": {}", cut(&message, MAX_ERROR_CHARS));
    }
    let console = script::console(&parsed["meta"]["console"]);
    if !console.is_empty() {
        let _ = write!(text, ". Its console: {}", console.join(" | "));
    }
    text
}

/// What to do about a refusal of `path`, for the statuses that have a
/// usual cause.
fn hint(response: &Response, path: &str) -> String {
    let script = path.starts_with("/script");
    match response.status {
        404 if path.starts_with("/recording") => {
            ". A recording exists only for a browser opened with recording: true, from a few \
             seconds after it closed until 30 days later"
                .to_owned()
        }
        404 | 410 if script => {
            ". The browser may have closed after its idle time: listBrowsers shows the open ones"
                .to_owned()
        }
        408 => format!(
            ". Split the work into several shorter scripts in one session (keepOpen, then \
             sessionId), or raise timeoutSeconds (at most {MAX_TIMEOUT})"
        ),
        422 if !script => format!(
            ". The page crashed or ran out of time: raise timeoutSeconds (at most {MAX_TIMEOUT}), \
             wait for less (waitUntil: \"domcontentloaded\"), or set bestEffort: true"
        ),
        429 => {
            let wait = response
                .header("retry-after")
                .map_or_else(String::new, |after| format!(" Retry after {after} s."));
            format!(
                ".{wait} The account reached a Browser Run limit; the free plan allows one page \
                 every 10 s, 3 browsers at once and 10 minutes of browser time a day"
            )
        }
        _ => String::new(),
    }
}

/// The items of a JSON list, none for anything else.
pub(crate) fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// Copies `value` to `out` as `key`, unless it is null.
pub(crate) fn put(out: &mut Map<String, Value>, key: &str, value: impl Into<Value>) {
    let value = value.into();
    if !value.is_null() {
        out.insert(key.to_owned(), value);
    }
}

/// `id`, refused unless it is a UUID, as sessions and crawls have.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field`.
pub(crate) fn uuid<'a>(field: &str, id: &'a str) -> Result<&'a str, Failure> {
    let id = id.trim();
    let groups: Vec<usize> = id.split('-').map(str::len).collect();
    let hex = id
        .bytes()
        .all(|byte| byte == b'-' || byte.is_ascii_hexdigit());
    if hex && groups == [8, 4, 4, 4, 12] {
        Ok(id)
    } else {
        Err(invalid(format!(
            "{field} {id:?} is not an id like 1909cef7-23e8-4394-bc31-27404bf4348f"
        )))
    }
}

#[cfg(test)]
mod tests;
