// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Google Analytics (GA4) through Google sign-in: the accounts and
//! properties a user reaches, reports and realtime reports over the Data
//! API, the dimensions and metrics a property offers, and its setup over
//! the Admin API: properties, web data streams, data retention, key events
//! and custom dimensions and metrics.
//!
//! The host adds the OAuth access token after a request leaves the
//! component, so this code never sees it. A property can be named by its
//! id or by its display name: the tools find it among the account
//! summaries in the same call.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::Value;

mod tools;
mod wire;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The Data API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://analyticsdata.googleapis.com";

/// The Admin API's base URL unless the `admin_base_url` input says
/// otherwise.
pub const DEFAULT_ADMIN_URL: &str = "https://analyticsadmin.googleapis.com";

/// The version of both APIs every request asks for.
pub const API_VERSION: &str = "v1beta";

/// The name tool errors give the API.
const PROVIDER: &str = "Google Analytics";

/// The connector.
#[derive(Debug)]
pub struct GoogleAnalytics;

impl Connector for GoogleAnalytics {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GoogleAnalytics);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListProperties,
    GetProperty,
    RunReport,
    RunRealtimeReport,
    ListFields,
    CreateProperty,
    UpdateProperty,
    ManageKeyEvents,
    ManageCustomDefinitions,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listProperties" => Ok(Self::ListProperties),
            "getProperty" => Ok(Self::GetProperty),
            "runReport" => Ok(Self::RunReport),
            "runRealtimeReport" => Ok(Self::RunRealtimeReport),
            "listFields" => Ok(Self::ListFields),
            "createProperty" => Ok(Self::CreateProperty),
            "updateProperty" => Ok(Self::UpdateProperty),
            "manageKeyEvents" => Ok(Self::ManageKeyEvents),
            "manageCustomDefinitions" => Ok(Self::ManageCustomDefinitions),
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
    match tool {
        Tool::ListProperties => tools::properties::list(&api, transport, &request.json()?),
        Tool::GetProperty => tools::properties::get_property(&api, transport, &request.json()?),
        Tool::RunReport => tools::reports::run_report(&api, transport, &request.json()?),
        Tool::RunRealtimeReport => tools::reports::run_realtime(&api, transport, &request.json()?),
        Tool::ListFields => tools::fields::list_fields(&api, transport, &request.json()?),
        Tool::CreateProperty => tools::setup::create_property(&api, transport, &request.json()?),
        Tool::UpdateProperty => tools::setup::update_property(&api, transport, &request.json()?),
        Tool::ManageKeyEvents => tools::key_events::manage(&api, transport, &request.json()?),
        Tool::ManageCustomDefinitions => {
            tools::definitions::manage(&api, transport, &request.json()?)
        }
    }
}

/// Where the APIs are and the property calls default to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    data: String,
    admin: String,
    /// The `property` input: an id or a name.
    property: Option<String>,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            data: settings.base_url("base_url", DEFAULT_BASE_URL),
            admin: settings.base_url("admin_base_url", DEFAULT_ADMIN_URL),
            property: settings.value("property"),
        }
    }

    /// The Data API URL of `path`, such as `properties/1:runReport`.
    fn data(&self, path: &str) -> String {
        format!("{}/{API_VERSION}/{path}", self.data)
    }

    /// The Admin API URL of `path`, such as `accountSummaries`.
    fn admin(&self, path: &str) -> String {
        format!("{}/{API_VERSION}/{path}", self.admin)
    }
}

/// A request to `url` that accepts JSON.
fn request(method: Method, url: String) -> Request {
    Request::new(method, url).header("accept", "application/json")
}

/// A GET of `url`.
fn get(url: String) -> Request {
    request(Method::Get, url)
}

/// A `method` request of `url` with `body` as JSON.
fn send_json(method: Method, url: String, body: &Value) -> Request {
    request(method, url)
        .header("content-type", "application/json")
        .body(body.to_string())
}

#[cfg(test)]
mod tests;
