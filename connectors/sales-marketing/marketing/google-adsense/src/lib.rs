// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Google `AdSense` through Google sign-in, on the `AdSense` Management API
//! v2: the publisher accounts a user reaches, their status (alerts, policy
//! issues, payments and sites that need attention), sites, ad units and
//! their code, custom and URL channels, and earnings reports, ad hoc (with
//! date presets and comparisons) or saved.
//!
//! The host adds the OAuth access token after a request leaves the
//! component, so this code never sees it. An account can be named by its
//! publisher ID (`pub-1234567890123456`) or its display name; a user with
//! one account (most have one) need not name it.

use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod dates;
mod tools;
mod wire;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://adsense.googleapis.com";

/// The name tool errors give the API.
const PROVIDER: &str = "Google AdSense";

/// The connector.
#[derive(Debug)]
pub struct GoogleAdsense;

impl Connector for GoogleAdsense {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GoogleAdsense);

/// Seconds since the Unix epoch, for relative dates.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_secs()).unwrap_or_default()
        })
}

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListAccounts,
    GetAccountStatus,
    ListSites,
    ListAdUnits,
    ListChannels,
    GetAdCode,
    RunReport,
    RunSavedReport,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listAccounts" => Ok(Self::ListAccounts),
            "getAccountStatus" => Ok(Self::GetAccountStatus),
            "listSites" => Ok(Self::ListSites),
            "listAdUnits" => Ok(Self::ListAdUnits),
            "listChannels" => Ok(Self::ListChannels),
            "getAdCode" => Ok(Self::GetAdCode),
            "runReport" => Ok(Self::RunReport),
            "runSavedReport" => Ok(Self::RunSavedReport),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `now` is the time in Unix seconds.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let api = Api::new(settings);
    match tool {
        Tool::ListAccounts => tools::accounts::list(&api, transport, &request.json()?),
        Tool::GetAccountStatus => tools::accounts::status(&api, transport, &request.json()?),
        Tool::ListSites => tools::inventory::sites(&api, transport, &request.json()?),
        Tool::ListAdUnits => tools::inventory::ad_units(&api, transport, &request.json()?),
        Tool::ListChannels => tools::inventory::channels(&api, transport, &request.json()?),
        Tool::GetAdCode => tools::inventory::ad_code(&api, transport, &request.json()?),
        Tool::RunReport => tools::reports::run(&api, transport, &request.json()?, now),
        Tool::RunSavedReport => tools::reports::saved(&api, transport, &request.json()?, now),
    }
}

/// Where the API is and the account calls default to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    /// The `account` input: a publisher ID or an account's display name.
    account: Option<String>,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            account: settings.value("account"),
        }
    }

    /// The URL of `path` under `v2`, such as `accounts`.
    fn url(&self, path: &str) -> String {
        format!("{}/v2/{path}", self.base)
    }
}

/// A GET of `url` that accepts JSON.
fn get(url: String) -> Request {
    Request::new(Method::Get, url).header("accept", "application/json")
}

#[cfg(test)]
mod tests;
