// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Campaign Monitor through its v3.3 API: clients with their subscriber
//! lists, segments and templates, lists created with their custom fields
//! and read with their stats, segments created, subscribers found, added,
//! updated, unsubscribed and deleted, campaigns listed, created (from HTML
//! or a template), previewed, sent, scheduled and unscheduled with their
//! reports, and transactional (smart and classic) email sent and reported.
//!
//! The host adds the credential after a request leaves the component, so
//! this code never sees it: an OAuth access token as `Authorization:
//! Bearer <token>`, or an API key the user pasted Base64-encoded as
//! `Authorization: Basic <base64 of key:x>`.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Serialize;

mod campaigns;
mod clients;
mod cm;
mod subscribers;
mod transactional;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API host, unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.createsend.com";

/// The path every route starts with.
const VERSION_PATH: &str = "/api/v3.3";

/// The name tool errors give the API.
const PROVIDER: &str = "Campaign Monitor";

/// The connector.
#[derive(Debug)]
pub struct CampaignMonitor;

impl Connector for CampaignMonitor {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(CampaignMonitor);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    GetClient,
    GetList,
    CreateList,
    CreateSegment,
    FindSubscribers,
    SaveSubscriber,
    RemoveSubscriber,
    ListCampaigns,
    CreateCampaign,
    SendCampaign,
    GetCampaignReport,
    SendTransactionalEmail,
    GetTransactionalEmails,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "getClient" => Ok(Self::GetClient),
            "getList" => Ok(Self::GetList),
            "createList" => Ok(Self::CreateList),
            "createSegment" => Ok(Self::CreateSegment),
            "findSubscribers" => Ok(Self::FindSubscribers),
            "saveSubscriber" => Ok(Self::SaveSubscriber),
            "removeSubscriber" => Ok(Self::RemoveSubscriber),
            "listCampaigns" => Ok(Self::ListCampaigns),
            "createCampaign" => Ok(Self::CreateCampaign),
            "sendCampaign" => Ok(Self::SendCampaign),
            "getCampaignReport" => Ok(Self::GetCampaignReport),
            "sendTransactionalEmail" => Ok(Self::SendTransactionalEmail),
            "getTransactionalEmails" => Ok(Self::GetTransactionalEmails),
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
    let api = Api::new(settings);
    let t = transport;
    match tool {
        Tool::GetClient => clients::get_client(&api, t, &request.json()?),
        Tool::GetList => clients::get_list(&api, t, &request.json()?),
        Tool::CreateList => clients::create_list(&api, t, &request.json()?),
        Tool::CreateSegment => clients::create_segment(&api, t, &request.json()?),
        Tool::FindSubscribers => subscribers::find_subscribers(&api, t, &request.json()?),
        Tool::SaveSubscriber => subscribers::save_subscriber(&api, t, &request.json()?),
        Tool::RemoveSubscriber => subscribers::remove_subscriber(&api, t, &request.json()?),
        Tool::ListCampaigns => campaigns::list_campaigns(&api, t, &request.json()?),
        Tool::CreateCampaign => campaigns::create_campaign(&api, t, &request.json()?),
        Tool::SendCampaign => campaigns::send_campaign(&api, t, &request.json()?),
        Tool::GetCampaignReport => campaigns::get_campaign_report(&api, t, &request.json()?),
        Tool::SendTransactionalEmail => transactional::send_email(&api, t, &request.json()?),
        Tool::GetTransactionalEmails => transactional::get_emails(&api, t, &request.json()?),
    }
}

/// Where the API is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
}

impl Api {
    /// The host the `base_url` input names.
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
        }
    }

    /// A request of `path` (after `/api/v3.3`).
    fn request(&self, method: Method, path: &str) -> Request {
        Request::new(method, format!("{}{VERSION_PATH}{path}", self.base))
            .header("accept", "application/json")
    }

    /// A GET of `path`.
    fn get(&self, path: &str) -> Request {
        self.request(Method::Get, path)
    }

    /// A DELETE of `path`.
    fn delete(&self, path: &str) -> Request {
        self.request(Method::Delete, path)
    }

    /// A request of `path` with the JSON `body`.
    ///
    /// # Panics
    ///
    /// Never: the bodies are JSON values, which always encode.
    fn send(&self, method: Method, path: &str, body: &impl Serialize) -> Request {
        let body = serde_json::to_vec(body).expect("a JSON body always encodes");
        self.request(method, path)
            .header("content-type", "application/json")
            .body(body)
    }
}

#[cfg(test)]
mod tests;
