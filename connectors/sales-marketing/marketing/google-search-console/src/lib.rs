// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Google Search Console through Google sign-in: the properties a user
//! reaches, adding and removing them, search performance (clicks,
//! impressions, CTR and position by query, page, country, device, date and
//! more, with totals and period comparisons), sitemaps and URL inspection.
//!
//! The host adds the OAuth access token after a request leaves the
//! component, so this code never sees it. A property can be named the way
//! Search Console writes it (`sc-domain:example.com`,
//! `https://www.example.com/`) or loosely (`example.com`): the tools find
//! it among the user's properties in the same call.

use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::Value;

mod dates;
mod tools;
mod wire;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://searchconsole.googleapis.com";

/// The name tool errors give the API.
const PROVIDER: &str = "Google Search Console";

/// The connector.
#[derive(Debug)]
pub struct GoogleSearchConsole;

impl Connector for GoogleSearchConsole {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GoogleSearchConsole);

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
    ListSites,
    ManageSites,
    QuerySearchAnalytics,
    ListSitemaps,
    ManageSitemaps,
    InspectUrls,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listSites" => Ok(Self::ListSites),
            "manageSites" => Ok(Self::ManageSites),
            "querySearchAnalytics" => Ok(Self::QuerySearchAnalytics),
            "listSitemaps" => Ok(Self::ListSitemaps),
            "manageSitemaps" => Ok(Self::ManageSitemaps),
            "inspectUrls" => Ok(Self::InspectUrls),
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
        Tool::ListSites => tools::sites::list(&api, transport, &request.json()?),
        Tool::ManageSites => tools::sites::manage(&api, transport, &request.json()?),
        Tool::QuerySearchAnalytics => {
            tools::analytics::query(&api, transport, &request.json()?, now)
        }
        Tool::ListSitemaps => tools::sitemaps::list(&api, transport, &request.json()?),
        Tool::ManageSitemaps => tools::sitemaps::manage(&api, transport, &request.json()?),
        Tool::InspectUrls => tools::inspect::inspect(&api, transport, &request.json()?),
    }
}

/// Where the API is and the property calls default to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    /// The `site` input: a property as Search Console writes it, or
    /// loosely.
    site: Option<String>,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            site: settings.value("site"),
        }
    }

    /// The URL of `path` under `webmasters/v3`, such as `sites`.
    fn webmasters(&self, path: &str) -> String {
        format!("{}/webmasters/v3/{path}", self.base)
    }

    /// The URL of `path` under `v1`, such as `urlInspection/index:inspect`.
    fn v1(&self, path: &str) -> String {
        format!("{}/v1/{path}", self.base)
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

/// A POST of `body` as JSON to `url`.
fn post_json(url: String, body: &Value) -> Request {
    request(Method::Post, url)
        .header("content-type", "application/json")
        .body(body.to_string())
}

#[cfg(test)]
mod tests;
