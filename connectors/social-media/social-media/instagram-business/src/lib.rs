// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Instagram business and creator accounts through Meta's Graph API on
//! `graph.facebook.com` (the instagram_* permissions of Facebook Login for
//! Business and of the Instagram API with Unified Login): the accounts a
//! token reaches, their posts, reels and stories, publishing (container,
//! processing and publish in one call), comments and their moderation,
//! account and media insights, tagged media, hashtag search and business
//! discovery.
//!
//! Instagram Login (`graph.instagram.com`) is not used: its code exchange
//! answers without the `token_type` the host's OAuth client requires, and
//! its 60-day tokens renew through a grant of its own rather than a refresh
//! token.
//!
//! The host adds the stored token as `Authorization: Bearer` after a
//! request leaves the component, so this code never sees it.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::Duration;

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, finish,
    refusal, with_query,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

mod accounts;
mod comments;
mod hashtags;
mod insights;
mod media;
mod publish;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The Graph API host unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://graph.facebook.com";

/// The Graph API version unless the `api_version` input says otherwise:
/// the newest, released 2026-11-04.
pub const DEFAULT_API_VERSION: &str = "v27.0";

/// The name tool errors give the API.
const PROVIDER: &str = "Instagram";

/// The most items one Graph request asks for: comments and hashtag media
/// stop at 50 a page.
const PAGE_SIZE: usize = 50;

/// The connector.
#[derive(Debug)]
pub struct InstagramBusiness;

impl Connector for InstagramBusiness {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(
            &request,
            &mut HostTransport,
            &HostSettings,
            &mut HostPause,
        ))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(InstagramBusiness);

/// Waits, while Instagram processes media before it can be published.
pub trait Pause {
    /// Waits `seconds`.
    fn pause(&mut self, seconds: u64);
}

/// Sleeps on the host's clock.
#[derive(Debug, Clone, Copy, Default)]
pub struct HostPause;

impl Pause for HostPause {
    fn pause(&mut self, seconds: u64) {
        std::thread::sleep(Duration::from_secs(seconds));
    }
}

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListAccounts,
    ListMedia,
    PublishPost,
    ManageMedia,
    ListComments,
    ManageComment,
    GetInsights,
    SearchHashtag,
    LookupAccount,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "listAccounts" => Self::ListAccounts,
            "listMedia" => Self::ListMedia,
            "publishPost" => Self::PublishPost,
            "manageMedia" => Self::ManageMedia,
            "listComments" => Self::ListComments,
            "manageComment" => Self::ManageComment,
            "getInsights" => Self::GetInsights,
            "searchHashtag" => Self::SearchHashtag,
            "lookupAccount" => Self::LookupAccount,
            other => return Err(ConnectorError::NotFound(format!("no tool {other}"))),
        })
    }
}

/// Runs the tool `request` names.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    pause: &mut impl Pause,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let api = Api::new(settings)?;
    match tool {
        Tool::ListAccounts => accounts::list_accounts(&api, transport, &request.json()?),
        Tool::ListMedia => media::list_media(&api, transport, &request.json()?),
        Tool::PublishPost => publish::publish_post(&api, transport, pause, &request.json()?),
        Tool::ManageMedia => media::manage_media(&api, transport, &request.json()?),
        Tool::ListComments => comments::list_comments(&api, transport, &request.json()?),
        Tool::ManageComment => comments::manage_comment(&api, transport, &request.json()?),
        Tool::GetInsights => insights::get_insights(&api, transport, &request.json()?),
        Tool::SearchHashtag => hashtags::search_hashtag(&api, transport, &request.json()?),
        Tool::LookupAccount => accounts::lookup_account(&api, transport, &request.json()?),
    }
}

/// Input the API would refuse, refused before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A tool error the model can act on.
fn tool_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// `value` when it is an Instagram object id (digits); else an error that
/// names `field`.
fn ig_id<'a>(value: &'a str, field: &str) -> Result<&'a str, Failure> {
    let value = value.trim();
    if is_number(value) && value.len() <= 40 {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} {value:?}: use the id Instagram gives it, such as 17841405822304914"
        )))
    }
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// An Instagram username without its `@`: letters, digits, `.` and `_`,
/// at most 30; else an error naming `field`.
fn username(value: &str, field: &str) -> Result<String, Failure> {
    let name = value.trim().trim_start_matches('@');
    let ok = (1..=30).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'));
    if ok {
        Ok(name.to_owned())
    } else {
        Err(invalid(format!(
            "{field} {value:?}: use an Instagram username, such as examplebakery"
        )))
    }
}

/// A paging cursor, which some tools put inside a field expansion: only
/// the characters Graph's cursors use.
fn cursor(value: Option<&str>) -> Result<Option<String>, Failure> {
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    if value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'='))
    {
        Ok(Some(value.to_owned()))
    } else {
        Err(invalid(format!(
            "after {value:?}: pass the next cursor of an earlier answer as it is"
        )))
    }
}

/// A moment: Unix seconds, or an ISO 8601 date or date-time.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum Time {
    Seconds(i64),
    Text(String),
}

impl Time {
    /// The moment in Unix seconds, else an error naming `field`.
    fn seconds(&self, field: &str) -> Result<i64, Failure> {
        let seconds = match self {
            Self::Seconds(seconds) => Some(*seconds),
            Self::Text(text) => parse_time(text.trim()),
        };
        seconds.filter(|seconds| *seconds >= 0).ok_or_else(|| {
            invalid(format!(
                "{field}: use Unix seconds or an ISO 8601 date or date-time, such as 2026-12-01 or 2026-12-01T09:00:00+01:00"
            ))
        })
    }
}

/// `since` and `until` in Unix seconds, checked to be in order.
fn range(
    since: Option<&Time>,
    until: Option<&Time>,
) -> Result<(Option<i64>, Option<i64>), Failure> {
    let since = since.map(|time| time.seconds("since")).transpose()?;
    let until = until.map(|time| time.seconds("until")).transpose()?;
    if let (Some(since), Some(until)) = (since, until)
        && since >= until
    {
        return Err(invalid("since must be before until"));
    }
    Ok((since, until))
}

/// Where the Graph API is and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    /// The base URL with the version, such as `https://graph.facebook.com/v27.0`.
    base: String,
}

impl Api {
    fn new(settings: &impl Settings) -> Result<Self, Failure> {
        let version = settings
            .value("api_version")
            .unwrap_or_else(|| DEFAULT_API_VERSION.to_owned());
        let digits = version
            .strip_prefix('v')
            .and_then(|rest| rest.split_once('.'));
        if !digits.is_some_and(|(major, minor)| is_number(major) && is_number(minor)) {
            return Err(invalid(format!(
                "api_version {version}: use a Graph API version such as {DEFAULT_API_VERSION}"
            )));
        }
        Ok(Self {
            base: format!(
                "{}/{version}",
                settings.base_url("base_url", DEFAULT_BASE_URL)
            ),
        })
    }

    /// A GET of `path` with the `query` pairs that have a value.
    fn get(&self, path: &str, query: Vec<(&str, Option<String>)>) -> Request {
        accept(Request::get(with_query(
            &format!("{}/{path}", self.base),
            query,
        )))
    }

    /// A POST of `form` (`application/x-www-form-urlencoded`) to `path`.
    fn post(&self, path: &str, form: &[(&str, String)]) -> Request {
        let body = with_query(
            "",
            form.iter().map(|(key, value)| (*key, Some(value.clone()))),
        );
        accept(Request::post(format!("{}/{path}", self.base)))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body.trim_start_matches('?').as_bytes().to_vec())
    }

    /// A DELETE of `path`.
    fn delete(&self, path: &str) -> Request {
        accept(Request::new(
            Method::Delete,
            format!("{}/{path}", self.base),
        ))
    }
}

fn accept(request: Request) -> Request {
    request.header("accept", "application/json")
}

/// The `data` of a Graph answer.
#[derive(Debug, Deserialize)]
#[serde(bound = "T: DeserializeOwned")]
struct Data<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

/// Graph's paging of a list.
#[derive(Debug, Deserialize)]
struct Paging {
    cursors: Option<Cursors>,
    next: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Cursors {
    after: Option<String>,
}

impl Paging {
    /// The cursor to read on from, when more are left: Graph links a
    /// `next` page, or (on edges that give only cursors, such as tags and
    /// business discovery) the page came back full.
    fn after(paging: Option<Self>, full: bool) -> Option<String> {
        let paging = paging?;
        let after = paging.cursors?.after?;
        (paging.next.is_some() || full).then_some(after)
    }
}

/// One page of a Graph list.
#[derive(Debug, Deserialize)]
struct List {
    #[serde(default)]
    data: Vec<Value>,
    paging: Option<Paging>,
}

/// Reads up to `limit` items of a Graph list, following its cursor from
/// `after`: the items, and the cursor to continue from when more are left.
/// `request` builds the GET of one page from its size and cursor.
fn collect(
    transport: &mut impl Transport,
    limit: usize,
    after: Option<&str>,
    request: &dyn Fn(usize, Option<String>) -> Request,
) -> Result<(Vec<Value>, Option<String>), Failure> {
    let mut items = Vec::new();
    let mut cursor = cursor(after)?;
    loop {
        let size = (limit - items.len()).min(PAGE_SIZE);
        let page: List = call(transport, request(size, cursor.take()))?;
        let got = page.data.len();
        items.extend(page.data);
        match Paging::after(page.paging, got == size) {
            Some(after) if got > 0 && items.len() < limit => cursor = Some(after),
            Some(after) if got > 0 => return Ok((items, Some(after))),
            _ => return Ok((items, None)),
        }
    }
}

/// The items of a list, read as `T`.
fn items<T: DeserializeOwned>(values: Vec<Value>) -> Result<Vec<T>, Failure> {
    values
        .into_iter()
        .map(|value| serde_json::from_value(value).map_err(|err| unreadable(&err)))
        .collect()
}

/// `limit`, else `default`, when it is 1 to `max`; else an error.
fn limit(value: Option<usize>, default: usize, max: usize, field: &str) -> Result<usize, Failure> {
    let value = value.unwrap_or(default);
    if (1..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!("{field} must be 1 to {max}")))
    }
}

/// What a change answers.
#[derive(Debug, Deserialize)]
struct Success {
    #[serde(default)]
    success: bool,
}

/// Sends a change and stops with a tool error unless Graph confirms it.
fn change(transport: &mut impl Transport, request: Request) -> Result<(), Failure> {
    if call::<Success>(transport, request)?.success {
        Ok(())
    } else {
        Err(tool_error(
            "Instagram answered without success: nothing changed",
        ))
    }
}

/// What an id-returning create answers.
#[derive(Debug, Deserialize)]
struct Created {
    id: String,
}

/// Sends `request`: the body of a 2xx answer, or what Graph's refusal
/// says.
fn attempt(
    transport: &mut impl Transport,
    request: Request,
) -> Result<Result<Vec<u8>, String>, Failure> {
    let response = transport.send(request)?;
    Ok(if (200..300).contains(&response.status) {
        Ok(response.body)
    } else {
        Err(graph_refusal(&response))
    })
}

/// Reads a JSON answer.
fn decode<T: DeserializeOwned>(body: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(body).map_err(|err| unreadable(&err))
}

/// Sends `request` and decodes a 2xx JSON answer; any other status is a
/// tool error that says what Graph answered.
fn call<T: DeserializeOwned>(
    transport: &mut impl Transport,
    request: Request,
) -> Result<T, Failure> {
    let body = attempt(transport, request)?.map_err(tool_error)?;
    decode(&body)
}

fn unreadable(err: &serde_json::Error) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!(
        "{PROVIDER} sent an answer that could not be read: {err}"
    )))
}

/// What Graph's refusal says: its status, `error.message`, the code and
/// subcode that tell errors apart (190 is a bad token, 10 and 200 a
/// missing permission, 9 with 2207042 the publishing limit), and the
/// `error_user_title`/`error_user_msg` Meta writes for people, which often
/// say what to fix.
fn graph_refusal(response: &Response) -> String {
    #[derive(Deserialize)]
    struct Body {
        error: GraphError,
    }
    #[derive(Deserialize)]
    struct GraphError {
        #[serde(default)]
        message: String,
        code: Option<i64>,
        error_subcode: Option<i64>,
        error_user_title: Option<String>,
        error_user_msg: Option<String>,
    }
    let Ok(Body { error }) = serde_json::from_slice::<Body>(&response.body) else {
        return refusal(PROVIDER, response);
    };
    let mut text = error.message;
    match (error.code, error.error_subcode) {
        (Some(code), Some(subcode)) => {
            let _ = write!(text, " (code {code}, subcode {subcode})");
        }
        (Some(code), None) => {
            let _ = write!(text, " (code {code})");
        }
        _ => {}
    }
    let user = [error.error_user_title, error.error_user_msg]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(": ");
    if !user.is_empty() {
        let _ = write!(text, " — {user}");
    }
    format!(
        "{PROVIDER} answered {}: {}",
        response.status,
        cut(text.trim(), MAX_ERROR_CHARS)
    )
}

#[cfg(test)]
mod tests;
