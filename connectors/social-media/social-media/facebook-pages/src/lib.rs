// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Facebook Pages through Meta's Graph API: the Pages a person manages,
//! their posts (published, scheduled or the whole feed), publishing and
//! scheduling text, link and photo posts, editing and deleting them, the
//! comments on them (reply, hide, delete), Page and post insights, and
//! Messenger conversations with replies.
//!
//! The host adds the signed-in user's token (or a pasted Page token) as
//! `Authorization: Bearer` after a request leaves the component, so this
//! code never sees it. Meta asks for a Page access token for Page work, so
//! every tool given a Page first asks Graph for that Page's token (`GET
//! /{page-id}?fields=access_token`, the Page node's documented field) and
//! sends it as the `access_token` query parameter, which Graph reads before
//! the header.

use std::fmt::Write as _;
use std::str::FromStr;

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

mod comments;
mod insights;
mod messenger;
mod pages;
mod posts;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The Graph API host unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://graph.facebook.com";

/// The Graph API version unless the `api_version` input says otherwise:
/// the newest, released 2026-11-04.
pub const DEFAULT_API_VERSION: &str = "v27.0";

/// The name tool errors give the API.
const PROVIDER: &str = "Facebook";

/// The most items one Graph request asks for: `limit` above 100 is an
/// error on Page feeds.
const PAGE_SIZE: usize = 100;

/// The connector.
#[derive(Debug)]
pub struct FacebookPages;

impl Connector for FacebookPages {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(FacebookPages);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListPages,
    ListPosts,
    PublishPost,
    ManagePost,
    ListComments,
    ManageComment,
    GetInsights,
    ListConversations,
    SendMessage,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "listPages" => Self::ListPages,
            "listPosts" => Self::ListPosts,
            "publishPost" => Self::PublishPost,
            "managePost" => Self::ManagePost,
            "listComments" => Self::ListComments,
            "manageComment" => Self::ManageComment,
            "getInsights" => Self::GetInsights,
            "listConversations" => Self::ListConversations,
            "sendMessage" => Self::SendMessage,
            other => return Err(ConnectorError::NotFound(format!("no tool {other}"))),
        })
    }
}

/// Runs the tool `request` names.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let api = Api::new(settings)?;
    match tool {
        Tool::ListPages => pages::list_pages(&api, transport, &request.json()?),
        Tool::ListPosts => posts::list_posts(&api, transport, &request.json()?),
        Tool::PublishPost => posts::publish_post(&api, transport, &request.json()?),
        Tool::ManagePost => posts::manage_post(&api, transport, &request.json()?),
        Tool::ListComments => comments::list_comments(&api, transport, &request.json()?),
        Tool::ManageComment => comments::manage_comment(&api, transport, &request.json()?),
        Tool::GetInsights => insights::get_insights(&api, transport, &request.json()?),
        Tool::ListConversations => messenger::list_conversations(&api, transport, &request.json()?),
        Tool::SendMessage => messenger::send_message(&api, transport, &request.json()?),
    }
}

/// Input the API would refuse, refused before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// `value` when it is a Graph object id: digits, or digit groups joined by
/// `_` as post and comment ids are (`{page-id}_{post-id}`); else an error
/// that names `field`.
fn graph_id<'a>(value: &'a str, field: &str) -> Result<&'a str, Failure> {
    let value = value.trim();
    let groups_ok = value.split('_').all(is_number);
    if groups_ok && value.len() <= 64 {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} {value:?}: use the id Facebook gives it, such as 104729381234567 or 104729381234567_122101234567890123"
        )))
    }
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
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
                "{field}: use Unix seconds or an ISO 8601 date or date-time, such as 2026-12-24 or 2026-12-24T09:00:00+01:00"
            ))
        })
    }
}

/// Which token a request carries: the stored credential the host adds,
/// or a Page token fetched for the call.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Token(Option<String>);

impl Token {
    /// The stored credential alone.
    const OWN: Self = Self(None);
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

    /// The URL of `path` with the `query` pairs that have a value, and the
    /// Page token when there is one.
    fn url(&self, path: &str, query: Vec<(&str, Option<String>)>, token: &Token) -> String {
        let mut pairs = query;
        pairs.push(("access_token", token.0.clone()));
        with_query(&format!("{}/{path}", self.base), pairs)
    }

    /// A GET of `path`.
    fn get(&self, path: &str, query: Vec<(&str, Option<String>)>, token: &Token) -> Request {
        accept(Request::get(self.url(path, query, token)))
    }

    /// A POST of `form` (`application/x-www-form-urlencoded`) to `path`.
    fn post(&self, path: &str, form: &[(&str, String)], token: &Token) -> Request {
        let body = with_query(
            "",
            form.iter().map(|(key, value)| (*key, Some(value.clone()))),
        );
        accept(Request::post(self.url(path, Vec::new(), token)))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body.trim_start_matches('?').as_bytes().to_vec())
    }

    /// A POST of the JSON `body` to `path`, as the Send API takes it.
    fn post_json(&self, path: &str, body: &Value, token: &Token) -> Request {
        accept(Request::post(self.url(path, Vec::new(), token)))
            .header("content-type", "application/json")
            .body(body.to_string().into_bytes())
    }

    /// A DELETE of `path`.
    fn delete(&self, path: &str, token: &Token) -> Request {
        accept(Request::new(
            Method::Delete,
            self.url(path, Vec::new(), token),
        ))
    }

    /// The token of Page `page_id` (an id the tool checked), which Meta
    /// asks for on Page work. A credential that gets none back (a Page token itself)
    /// is used as it is.
    fn page_token(&self, transport: &mut impl Transport, page_id: &str) -> Result<Token, Failure> {
        #[derive(Deserialize)]
        struct PageAccess {
            access_token: Option<String>,
        }
        let request = self.get(
            page_id,
            vec![("fields", Some("access_token".into()))],
            &Token::OWN,
        );
        let page: PageAccess = call(transport, request)?;
        Ok(Token(page.access_token.filter(|token| !token.is_empty())))
    }
}

fn accept(request: Request) -> Request {
    request.header("accept", "application/json")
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
    /// The cursor after this page, when Graph says there is a next one.
    fn after(paging: Option<Self>) -> Option<String> {
        let paging = paging?;
        paging.next.as_ref()?;
        paging.cursors?.after
    }
}

/// One page of a Graph list.
#[derive(Debug, Deserialize)]
#[serde(bound = "T: DeserializeOwned")]
struct List<T> {
    #[serde(default = "Vec::new")]
    data: Vec<T>,
    paging: Option<Paging>,
}

/// Reads up to `limit` items of a Graph list, following its cursor from
/// `after`: the items, and the cursor to continue from when more are left.
/// `request` builds the GET of one page from its size and cursor.
fn collect<T: DeserializeOwned>(
    transport: &mut impl Transport,
    limit: usize,
    after: Option<&str>,
    request: impl Fn(usize, Option<String>) -> Request,
) -> Result<(Vec<T>, Option<String>), Failure> {
    let mut items = Vec::new();
    let mut cursor = after
        .map(str::trim)
        .filter(|after| !after.is_empty())
        .map(str::to_owned);
    loop {
        let size = (limit - items.len()).min(PAGE_SIZE);
        let page: List<T> = call(transport, request(size, cursor.take()))?;
        let got = page.data.len();
        items.extend(page.data);
        match Paging::after(page.paging) {
            Some(after) if got > 0 && items.len() < limit => cursor = Some(after),
            Some(after) if got > 0 => return Ok((items, Some(after))),
            _ => return Ok((items, None)),
        }
    }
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
        Err(Failure::Api(ToolResponse::error(
            "Facebook answered without success: nothing changed",
        )))
    }
}

/// Sends `request` and decodes a 2xx JSON answer; any other status is a
/// tool error that says what Graph answered.
fn call<T: DeserializeOwned>(
    transport: &mut impl Transport,
    request: Request,
) -> Result<T, Failure> {
    let response = transport.send(request)?;
    if (200..300).contains(&response.status) {
        serde_json::from_slice(&response.body).map_err(|err| unreadable(&err))
    } else {
        Err(Failure::Api(ToolResponse::error(graph_refusal(&response))))
    }
}

fn unreadable(err: &serde_json::Error) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!(
        "{PROVIDER} sent an answer that could not be read: {err}"
    )))
}

/// What Graph's refusal says: its status, `error.message`, the code and
/// subcode that tell errors apart (190 is a bad token, 200 and 10 a missing
/// permission), and the `error_user_title`/`error_user_msg` Meta writes
/// for people, which often say what to fix.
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
