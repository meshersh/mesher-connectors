// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Zendesk QA (formerly Klaus) through its public Export and Import APIs at
//! `https://<subdomain>.zendesk.com/qa/api`: reviews and the IQS (the
//! average review score) by agent, reviewer, scorecard or workspace,
//! disputes, CSAT, `AutoQA` reviews and ratings, calibration sessions,
//! quizzes, users, workspaces and scorecards, conversations found by a
//! customer's email, and conversations imported from a help desk Zendesk QA
//! has no integration for.
//!
//! The host adds the custom integration's API token as `Authorization:
//! Bearer <token>` after a request leaves the component, so this code never
//! sees it.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod directory;
mod import;
mod insights;
mod qa;
mod reviews;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise:
/// `{subdomain}` stands for the `subdomain` input.
pub const DEFAULT_BASE_URL: &str = "https://{subdomain}.zendesk.com";

/// What `{subdomain}` in the base URL stands for.
const SUBDOMAIN_SLOT: &str = "{subdomain}";

/// The path every request goes under.
pub const API_PATH: &str = "/qa/api";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-zendesk-qa/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Zendesk QA";

/// The connector.
#[derive(Debug)]
pub struct ZendeskQa;

impl Connector for ZendeskQa {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(ZendeskQa);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListWorkspaces,
    FindUsers,
    ListReviews,
    ReviewStats,
    ListDisputes,
    ListCalibrationSessions,
    ListCsat,
    ListAutoqa,
    SearchConversations,
    GetQuizzes,
    ImportTickets,
    GetImportedTicket,
    DeleteImportedTickets,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listWorkspaces" => Ok(Self::ListWorkspaces),
            "findUsers" => Ok(Self::FindUsers),
            "listReviews" => Ok(Self::ListReviews),
            "reviewStats" => Ok(Self::ReviewStats),
            "listDisputes" => Ok(Self::ListDisputes),
            "listCalibrationSessions" => Ok(Self::ListCalibrationSessions),
            "listCsat" => Ok(Self::ListCsat),
            "listAutoqa" => Ok(Self::ListAutoqa),
            "searchConversations" => Ok(Self::SearchConversations),
            "getQuizzes" => Ok(Self::GetQuizzes),
            "importTickets" => Ok(Self::ImportTickets),
            "getImportedTicket" => Ok(Self::GetImportedTicket),
            "deleteImportedTickets" => Ok(Self::DeleteImportedTickets),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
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
        Tool::ListWorkspaces => directory::list_workspaces(&api, transport, &request.json()?),
        Tool::FindUsers => directory::find_users(&api, transport, &request.json()?),
        Tool::ListReviews => reviews::list_reviews(&api, transport, &request.json()?),
        Tool::ReviewStats => reviews::review_stats(&api, transport, &request.json()?),
        Tool::ListDisputes => reviews::list_disputes(&api, transport, &request.json()?),
        Tool::ListCalibrationSessions => {
            reviews::list_calibration_sessions(&api, transport, &request.json()?)
        }
        Tool::ListCsat => insights::list_csat(&api, transport, &request.json()?),
        Tool::ListAutoqa => insights::list_autoqa(&api, transport, &request.json()?),
        Tool::SearchConversations => {
            insights::search_conversations(&api, transport, &request.json()?)
        }
        Tool::GetQuizzes => insights::get_quizzes(&api, transport, &request.json()?),
        Tool::ImportTickets => import::import_tickets(&api, transport, &request.json()?),
        Tool::GetImportedTicket => import::get_imported_ticket(&api, transport, &request.json()?),
        Tool::DeleteImportedTickets => {
            import::delete_imported_tickets(&api, transport, &request.json()?)
        }
    }
}

/// Where the API is and what every request carries.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
}

impl Api {
    /// The API of the account the `subdomain` input names, or at the
    /// `base_url` input.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the base URL needs a subdomain and none
    /// that Zendesk could have is set.
    fn new(settings: &impl Settings) -> Result<Self, Failure> {
        let base = settings.base_url("base_url", DEFAULT_BASE_URL);
        if !base.contains(SUBDOMAIN_SLOT) {
            return Ok(Self { base });
        }
        let subdomain = subdomain(settings.value("subdomain").as_deref())?;
        Ok(Self {
            base: base.replace(SUBDOMAIN_SLOT, &subdomain),
        })
    }

    /// A request of `path` (with its query) under the API path.
    fn request(&self, method: Method, path: &str) -> Request {
        Request::new(method, format!("{}{API_PATH}{path}", self.base))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT)
    }

    /// A GET of `path`.
    fn get(&self, path: &str) -> Request {
        self.request(Method::Get, path)
    }

    /// A request of `path` with `body` as JSON.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    fn send(&self, method: Method, path: &str, body: &serde_json::Value) -> Request {
        self.request(method, path)
            .json(body)
            .expect("a JSON value always encodes")
    }
}

/// The account's subdomain, from `acme`, `acme.zendesk.com` or
/// `https://acme.zendesk.com/…`, lowercased.
///
/// # Errors
///
/// [`Failure::Connector`] when it is missing or not a host label.
fn subdomain(value: Option<&str>) -> Result<String, Failure> {
    let Some(value) = value else {
        return Err(qa::invalid(
            "the subdomain input is not set: run mesher zendesk-qa auth login and give your \
             Zendesk subdomain, the acme of acme.zendesk.com",
        ));
    };
    let lower = value.to_ascii_lowercase();
    let host = lower
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let host = host.split('/').next().unwrap_or_default();
    let label = host.strip_suffix(".zendesk.com").unwrap_or(host);
    let valid = !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if valid {
        Ok(label.to_owned())
    } else {
        Err(qa::invalid(format!(
            "the subdomain input {value:?} is not a Zendesk subdomain: give the acme of \
             acme.zendesk.com"
        )))
    }
}

#[cfg(test)]
mod tests;
