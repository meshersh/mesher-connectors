// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Discord through a bot's token: the servers and channels the bot sees,
//! reading and sending messages (also as direct messages, with embeds and
//! files), editing and deleting its own messages, reactions, threads and
//! forum posts, channel settings, member search and roles.
//!
//! The host adds the token as `Authorization: Bot <token>` after a request
//! leaves the component, so this code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::media::Multipart;
use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};

mod discord;
mod lookup;
mod tools;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's host unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://discord.com";

/// The versioned path every request goes under: API v10, the newest
/// available version.
pub const API_PATH: &str = "/api/v10";

/// The `User-Agent` Discord requires of every HTTP client:
/// `DiscordBot ($url, $versionNumber)`.
pub const USER_AGENT: &str = concat!(
    "DiscordBot (https://github.com/meshersh/mesher-connectors, ",
    env!("CARGO_PKG_VERSION"),
    ")"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Discord";

/// The connector.
#[derive(Debug)]
pub struct Discord;

impl Connector for Discord {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Discord);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListServers,
    ReadMessages,
    SendMessage,
    EditMessage,
    DeleteMessage,
    React,
    CreateThread,
    EditChannel,
    FindMembers,
    ManageRoles,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "listServers" => Ok(Self::ListServers),
            "readMessages" => Ok(Self::ReadMessages),
            "sendMessage" => Ok(Self::SendMessage),
            "editMessage" => Ok(Self::EditMessage),
            "deleteMessage" => Ok(Self::DeleteMessage),
            "react" => Ok(Self::React),
            "createThread" => Ok(Self::CreateThread),
            "editChannel" => Ok(Self::EditChannel),
            "findMembers" => Ok(Self::FindMembers),
            "manageRoles" => Ok(Self::ManageRoles),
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
        Tool::ListServers => tools::servers::list_servers(&api, transport, &request.json()?),
        Tool::ReadMessages => tools::messages::read_messages(&api, transport, &request.json()?),
        Tool::SendMessage => tools::messages::send_message(&api, transport, request.json()?),
        Tool::EditMessage => tools::messages::edit_message(&api, transport, &request.json()?),
        Tool::DeleteMessage => tools::messages::delete_message(&api, transport, &request.json()?),
        Tool::React => tools::messages::react(&api, transport, &request.json()?),
        Tool::CreateThread => tools::threads::create_thread(&api, transport, request.json()?),
        Tool::EditChannel => tools::threads::edit_channel(&api, transport, &request.json()?),
        Tool::FindMembers => tools::members::find_members(&api, transport, &request.json()?),
        Tool::ManageRoles => tools::members::manage_roles(&api, transport, &request.json()?),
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
    /// Discord requires.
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
    /// Never: every body is a derived `Serialize` of strings, numbers,
    /// booleans and JSON values, which always encodes.
    fn json(&self, method: Method, path: &str, body: &impl serde::Serialize) -> Request {
        self.request(method, path)
            .json(body)
            .expect("request bodies always encode as JSON")
    }

    /// A request of `path` with `form` as a `multipart/form-data` body.
    fn form(&self, method: Method, path: &str, form: Multipart) -> Request {
        form.into_request(self.request(method, path))
    }
}

#[cfg(test)]
mod tests;
