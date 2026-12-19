// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Copper CRM (formerly `ProsperWorks`) through its Developer API v1:
//! people, companies, leads, opportunities, tasks and projects (searched,
//! read with their related records and activity, created, updated or
//! upserted), opportunities moved through pipeline stages, leads
//! converted, and activities (notes, calls, meetings) logged and searched.
//!
//! The host adds the API key as `X-PW-AccessToken` and its owner's email
//! as `X-PW-UserEmail` (the auth scheme's second key) after a request
//! leaves the component, so this code never sees either; it adds the
//! constant `X-PW-Application: developer_api` and `Content-Type:
//! application/json` that Copper wants on every call.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod account;
mod activity;
mod copper;
mod pipeline;
mod records;
mod time;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's host unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.copper.com";

/// The versioned path every request goes under.
pub const API_PATH: &str = "/developer_api/v1";

/// The name tool errors give the API.
const PROVIDER: &str = "Copper";

/// The connector.
#[derive(Debug)]
pub struct Copper;

impl Connector for Copper {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Copper);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    GetAccount,
    FindRecords,
    GetRecord,
    SaveRecord,
    MoveOpportunity,
    ConvertLead,
    LogActivity,
    FindActivities,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "getAccount" => Ok(Self::GetAccount),
            "findRecords" => Ok(Self::FindRecords),
            "getRecord" => Ok(Self::GetRecord),
            "saveRecord" => Ok(Self::SaveRecord),
            "moveOpportunity" => Ok(Self::MoveOpportunity),
            "convertLead" => Ok(Self::ConvertLead),
            "logActivity" => Ok(Self::LogActivity),
            "findActivities" => Ok(Self::FindActivities),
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
        Tool::GetAccount => account::get_account(&api, transport, &request.json()?),
        Tool::FindRecords => records::find_records(&api, transport, request.json()?),
        Tool::GetRecord => records::get_record(&api, transport, &request.json()?),
        Tool::SaveRecord => records::save_record(&api, transport, request.json()?),
        Tool::MoveOpportunity => pipeline::move_opportunity(&api, transport, &request.json()?),
        Tool::ConvertLead => pipeline::convert_lead(&api, transport, &request.json()?),
        Tool::LogActivity => activity::log_activity(&api, transport, &request.json()?),
        Tool::FindActivities => activity::find_activities(&api, transport, &request.json()?),
    }
}

/// Where the API is and what every request carries.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
        }
    }

    /// A request of `path` under the versioned API path, with the headers
    /// Copper requires besides the two the host adds.
    fn request(&self, method: Method, path: &str) -> Request {
        Request::new(method, format!("{}{API_PATH}{path}", self.base))
            .header("x-pw-application", "developer_api")
            .header("content-type", "application/json")
            .header("accept", "application/json")
    }

    /// A GET of `path`.
    fn get(&self, path: &str) -> Request {
        self.request(Method::Get, path)
    }

    /// A request of `path` with the JSON `body`.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    fn send(&self, method: Method, path: &str, body: &serde_json::Value) -> Request {
        let body = serde_json::to_vec(body).expect("a JSON value always encodes");
        self.request(method, path).body(body)
    }
}

#[cfg(test)]
mod tests;
