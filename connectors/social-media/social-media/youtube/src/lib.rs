// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! YouTube through Google sign-in, on the YouTube Data API v3 and the
//! YouTube Analytics API v2: the user's channel, videos (listing them and
//! editing their title, description, tags, category and privacy),
//! playlists and their videos, comments (reading, replying, moderating),
//! search, and channel and video analytics reports.
//!
//! The Data API allows a project 10,000 quota units a day (reads cost 1,
//! writes 50) and 100 `search.list` calls in a bucket of their own: every
//! tool answers with the units it spent (`quotaUnits`). The host adds the
//! OAuth access token after a request leaves the component, so this code
//! never sees it.

use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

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
pub const DEFAULT_BASE_URL: &str = "https://youtube.googleapis.com";

/// The Analytics API's base URL unless the `analytics_base_url` input
/// says otherwise.
pub const DEFAULT_ANALYTICS_BASE_URL: &str = "https://youtubeanalytics.googleapis.com";

/// The name tool errors give the API.
const PROVIDER: &str = "YouTube";

/// The connector.
#[derive(Debug)]
pub struct YouTube;

impl Connector for YouTube {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings, now()))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(YouTube);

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
    ListChannels,
    ListVideos,
    UpdateVideo,
    ListPlaylists,
    ManagePlaylist,
    ListComments,
    ManageComments,
    SearchYouTube,
    QueryAnalytics,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listChannels" => Ok(Self::ListChannels),
            "listVideos" => Ok(Self::ListVideos),
            "updateVideo" => Ok(Self::UpdateVideo),
            "listPlaylists" => Ok(Self::ListPlaylists),
            "managePlaylist" => Ok(Self::ManagePlaylist),
            "listComments" => Ok(Self::ListComments),
            "manageComments" => Ok(Self::ManageComments),
            "searchYouTube" => Ok(Self::SearchYouTube),
            "queryAnalytics" => Ok(Self::QueryAnalytics),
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
    let mut client = wire::Client::new(&api, transport);
    let client = &mut client;
    match tool {
        Tool::ListChannels => tools::channels::list(client, &request.json()?),
        Tool::ListVideos => tools::videos::list(client, &request.json()?),
        Tool::UpdateVideo => tools::videos::update(client, &request.json()?),
        Tool::ListPlaylists => tools::playlists::list(client, &request.json()?),
        Tool::ManagePlaylist => tools::playlists::manage(client, &request.json()?),
        Tool::ListComments => tools::comments::list(client, &request.json()?),
        Tool::ManageComments => tools::comments::manage(client, &request.json()?),
        Tool::SearchYouTube => tools::search::search(client, &request.json()?),
        Tool::QueryAnalytics => tools::analytics::query(client, &request.json()?, now),
    }
}

/// Where the two APIs are.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    analytics: String,
}

impl Api {
    fn new(settings: &impl Settings) -> Self {
        Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            analytics: settings.base_url("analytics_base_url", DEFAULT_ANALYTICS_BASE_URL),
        }
    }

    /// The URL of a Data API resource, such as `videos`.
    fn data(&self, resource: &str) -> String {
        format!("{}/youtube/v3/{resource}", self.base)
    }

    /// The URL of the Analytics API's reports.
    fn reports(&self) -> String {
        format!("{}/v2/reports", self.analytics)
    }
}

/// A request to `url` that accepts JSON, with `body` as JSON when given.
fn request(method: Method, url: String, body: Option<&Value>) -> Request {
    let request = Request::new(method, url).header("accept", "application/json");
    match body {
        Some(body) => request
            .header("content-type", "application/json")
            .body(body.to_string()),
        None => request,
    }
}

#[cfg(test)]
mod tests;
