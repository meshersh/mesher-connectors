// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Zendesk Sell (formerly Base CRM) through its REST API v2: leads,
//! contacts and deals (found, read with their activity, created, updated or
//! found-or-created), deals moved between pipeline stages, notes, tasks and
//! calls, and the account's users, pipelines, stages, loss reasons and call
//! outcomes.
//!
//! The host adds the personal access token as `Authorization: Bearer
//! <token>` after a request leaves the component, so this code never sees
//! it.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod account;
mod activity;
mod deals;
mod records;
mod sell;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's host unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.getbase.com";

/// The versioned path every request goes under.
pub const API_PATH: &str = "/v2";

/// The `User-Agent` every request carries: Sell refuses a request without
/// one.
pub const USER_AGENT: &str = concat!(
    "mesher-zendesk-sell/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Zendesk Sell";

/// The connector.
#[derive(Debug)]
pub struct ZendeskSell;

impl Connector for ZendeskSell {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(ZendeskSell);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    GetAccount,
    FindRecords,
    GetRecord,
    SaveRecord,
    MoveDeal,
    AddNote,
    SaveTask,
    LogCall,
    FindActivity,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "getAccount" => Ok(Self::GetAccount),
            "findRecords" => Ok(Self::FindRecords),
            "getRecord" => Ok(Self::GetRecord),
            "saveRecord" => Ok(Self::SaveRecord),
            "moveDeal" => Ok(Self::MoveDeal),
            "addNote" => Ok(Self::AddNote),
            "saveTask" => Ok(Self::SaveTask),
            "logCall" => Ok(Self::LogCall),
            "findActivity" => Ok(Self::FindActivity),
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
        Tool::FindRecords => records::find_records(&api, transport, &request.json()?),
        Tool::GetRecord => records::get_record(&api, transport, &request.json()?),
        Tool::SaveRecord => records::save_record(&api, transport, request.json()?),
        Tool::MoveDeal => deals::move_deal(&api, transport, &request.json()?),
        Tool::AddNote => activity::add_note(&api, transport, &request.json()?),
        Tool::SaveTask => activity::save_task(&api, transport, &request.json()?),
        Tool::LogCall => activity::log_call(&api, transport, &request.json()?),
        Tool::FindActivity => activity::find_activity(&api, transport, &request.json()?),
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

    /// A request of `path` (with its query) under the versioned API path,
    /// with the headers Sell requires.
    fn request(&self, method: Method, path: &str) -> Request {
        Request::new(method, format!("{}{API_PATH}{path}", self.base))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT)
    }

    /// A GET of `path`.
    fn get(&self, path: &str) -> Request {
        self.request(Method::Get, path)
    }

    /// A request of `path` whose body is Sell's envelope: `data`, and
    /// `meta.type` naming the resource.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    fn send(&self, method: Method, path: &str, kind: &str, data: serde_json::Value) -> Request {
        let mut body = serde_json::Map::new();
        body.insert("data".into(), data);
        body.insert("meta".into(), serde_json::json!({ "type": kind }));
        self.request(method, path)
            .json(&body)
            .expect("a JSON value always encodes")
    }
}

#[cfg(test)]
mod tests;
