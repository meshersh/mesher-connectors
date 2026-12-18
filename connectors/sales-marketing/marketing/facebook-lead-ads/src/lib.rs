// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Facebook Lead Ads through Meta's Graph API: the Pages a person manages
//! and their lead forms, the leads of a form or an ad (flattened into
//! answers keyed by question), new forms, archiving, and the `leadgen`
//! webhook subscription of the app on a Page.
//!
//! The host adds the signed-in user's token (or a pasted system user or
//! Page token) as `Authorization: Bearer` after a request leaves the
//! component, so this code never sees it. Meta asks for a Page access token
//! for Page work (forms, webhooks) and rate-limits user tokens by the app's
//! active users, so a tool given a Page first asks Graph for that Page's
//! token (`GET /{page-id}?fields=access_token`) and sends it as the
//! `access_token` query parameter, which Graph reads before the header.

use std::fmt::Write as _;
use std::str::FromStr;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, finish,
    refusal, with_query,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde::de::DeserializeOwned;

mod forms;
mod leads;
mod pages;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The Graph API host unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://graph.facebook.com";

/// The Graph API version unless the `api_version` input says otherwise:
/// the newest, released 2026-11-04.
pub const DEFAULT_API_VERSION: &str = "v27.0";

/// The name tool errors give the API.
const PROVIDER: &str = "Facebook";

/// The connector.
#[derive(Debug)]
pub struct FacebookLeadAds;

impl Connector for FacebookLeadAds {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(FacebookLeadAds);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListPages,
    ListForms,
    GetLeads,
    GetLead,
    CreateForm,
    SetFormStatus,
    LeadWebhook,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "listPages" => Self::ListPages,
            "listForms" => Self::ListForms,
            "getLeads" => Self::GetLeads,
            "getLead" => Self::GetLead,
            "createForm" => Self::CreateForm,
            "setFormStatus" => Self::SetFormStatus,
            "leadWebhook" => Self::LeadWebhook,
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
        Tool::ListForms => forms::list_forms(&api, transport, &request.json()?),
        Tool::GetLeads => leads::get_leads(&api, transport, &request.json()?),
        Tool::GetLead => leads::get_lead(&api, transport, &request.json()?),
        Tool::CreateForm => forms::create_form(&api, transport, request.json()?),
        Tool::SetFormStatus => forms::set_form_status(&api, transport, &request.json()?),
        Tool::LeadWebhook => pages::lead_webhook(&api, transport, &request.json()?),
    }
}

/// Input the API would refuse, refused before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// `value` when it is a Graph object id (digits only), else an error that
/// names `field`.
fn graph_id<'a>(value: &'a str, field: &str) -> Result<&'a str, Failure> {
    let value = value.trim();
    if !value.is_empty() && value.len() <= 32 && value.bytes().all(|b| b.is_ascii_digit()) {
        Ok(value)
    } else {
        Err(invalid(format!(
            "{field} {value:?}: use the numeric id Facebook gives it, such as 123456789012345"
        )))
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

/// Where the Graph API is, its version and the app the tools act for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    /// The base URL with the version, such as `https://graph.facebook.com/v27.0`.
    base: String,
    /// The Meta app id: the `app_id` input, else the OAuth client id.
    app_id: Option<String>,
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
            app_id: settings
                .value("app_id")
                .or_else(|| settings.value("client_id")),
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

    /// A DELETE of `path`.
    fn delete(&self, path: &str, token: &Token) -> Request {
        accept(Request::new(
            Method::Delete,
            self.url(path, Vec::new(), token),
        ))
    }

    /// The token of Page `page_id`, which Meta asks for on Page work. A
    /// credential that gets none back (a Page token itself) is used as it
    /// is.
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

    /// The token for a call that may name a Page: its Page token, else the
    /// stored credential.
    fn token_for(
        &self,
        transport: &mut impl Transport,
        page_id: Option<&str>,
    ) -> Result<Token, Failure> {
        match page_id {
            Some(page_id) => self.page_token(transport, graph_id(page_id, "pageId")?),
            None => Ok(Token::OWN),
        }
    }
}

fn accept(request: Request) -> Request {
    request.header("accept", "application/json")
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Sends `request` and decodes a 2xx JSON answer; any other status is a
/// tool error that says what Graph answered.
fn call<T: DeserializeOwned>(
    transport: &mut impl Transport,
    request: Request,
) -> Result<T, Failure> {
    match try_call(transport, request)? {
        Ok(value) => Ok(value),
        Err(text) => Err(Failure::Api(ToolResponse::error(text))),
    }
}

/// Sends `request`: a 2xx JSON answer decoded, or what Graph's refusal says.
fn try_call<T: DeserializeOwned>(
    transport: &mut impl Transport,
    request: Request,
) -> Result<Result<T, String>, Failure> {
    let response = transport.send(request)?;
    if (200..300).contains(&response.status) {
        match serde_json::from_slice(&response.body) {
            Ok(value) => Ok(Ok(value)),
            Err(err) => Err(unreadable(&err)),
        }
    } else {
        Ok(Err(graph_refusal(&response)))
    }
}

fn unreadable(err: &serde_json::Error) -> Failure {
    Failure::Connector(ConnectorError::Upstream(format!(
        "{PROVIDER} sent an answer that could not be read: {err}"
    )))
}

/// What Graph's refusal says: its status, `error.message`, the code and
/// subcode that tell errors apart (190 is a bad token, 200 a missing
/// permission), and the `error_user_title`/`error_user_msg` Meta writes
/// for people, which often say what to fix in a form.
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
