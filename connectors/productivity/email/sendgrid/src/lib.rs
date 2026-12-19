// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Twilio `SendGrid` through its v3 Web API: email sent (plain, HTML or a
//! dynamic template with its data), transactional templates read,
//! Marketing Campaigns contacts saved, searched and removed, lists and
//! segments, Single Sends created, scheduled and listed with their stats,
//! global and category email stats, and suppressions (bounces, blocks,
//! invalid emails, spam reports, unsubscribes) checked and lifted.
//!
//! The host adds the API key as `Authorization: Bearer <key>` after a
//! request leaves the component, so this code never sees it. The `region`
//! input sends everything to the EU host (`api.eu.sendgrid.com`), which
//! EU regional subusers must use.

use std::str::FromStr;

use mesher_connectors_kit::{Failure, HostSettings, HostTransport, Settings, Transport, finish};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Serialize;

mod campaigns;
mod contacts;
mod mail;
mod sendgrid;
mod stats;
mod suppressions;
mod time;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The global API host, unless the `base_url` or `region` input says
/// otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.sendgrid.com";

/// The host EU regional subusers must use.
pub const EU_BASE_URL: &str = "https://api.eu.sendgrid.com";

/// The name tool errors give the API.
const PROVIDER: &str = "SendGrid";

/// The connector.
#[derive(Debug)]
pub struct SendGrid;

impl Connector for SendGrid {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(SendGrid);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    SendEmail,
    FindTemplates,
    GetMarketingSetup,
    SaveContacts,
    FindContacts,
    RemoveContacts,
    GetContactJob,
    CreateSingleSend,
    ScheduleSingleSend,
    ListSingleSends,
    GetEmailStats,
    FindSuppressions,
    RemoveSuppression,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "sendEmail" => Ok(Self::SendEmail),
            "findTemplates" => Ok(Self::FindTemplates),
            "getMarketingSetup" => Ok(Self::GetMarketingSetup),
            "saveContacts" => Ok(Self::SaveContacts),
            "findContacts" => Ok(Self::FindContacts),
            "removeContacts" => Ok(Self::RemoveContacts),
            "getContactJob" => Ok(Self::GetContactJob),
            "createSingleSend" => Ok(Self::CreateSingleSend),
            "scheduleSingleSend" => Ok(Self::ScheduleSingleSend),
            "listSingleSends" => Ok(Self::ListSingleSends),
            "getEmailStats" => Ok(Self::GetEmailStats),
            "findSuppressions" => Ok(Self::FindSuppressions),
            "removeSuppression" => Ok(Self::RemoveSuppression),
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
        Tool::SendEmail => mail::send_email(&api, transport, &request.json()?),
        Tool::FindTemplates => mail::find_templates(&api, transport, &request.json()?),
        Tool::GetMarketingSetup => contacts::get_marketing_setup(&api, transport, &request.json()?),
        Tool::SaveContacts => contacts::save_contacts(&api, transport, request.json()?),
        Tool::FindContacts => contacts::find_contacts(&api, transport, request.json()?),
        Tool::RemoveContacts => contacts::remove_contacts(&api, transport, &request.json()?),
        Tool::GetContactJob => contacts::get_contact_job(&api, transport, &request.json()?),
        Tool::CreateSingleSend => campaigns::create_single_send(&api, transport, &request.json()?),
        Tool::ScheduleSingleSend => {
            campaigns::schedule_single_send(&api, transport, &request.json()?)
        }
        Tool::ListSingleSends => campaigns::list_single_sends(&api, transport, &request.json()?),
        Tool::GetEmailStats => stats::get_email_stats(&api, transport, &request.json()?),
        Tool::FindSuppressions => {
            suppressions::find_suppressions(&api, transport, &request.json()?)
        }
        Tool::RemoveSuppression => {
            suppressions::remove_suppression(&api, transport, &request.json()?)
        }
    }
}

/// Where the API is.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
}

impl Api {
    /// The host the inputs name: `base_url` when it was moved from the
    /// global host, else the EU host when `region` is `eu`.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when `region` is neither `global` nor `eu`.
    fn new(settings: &impl Settings) -> Result<Self, Failure> {
        let base = settings.base_url("base_url", DEFAULT_BASE_URL);
        let region = settings.value("region").map(|r| r.to_ascii_lowercase());
        let eu = match region.as_deref() {
            None | Some("global") => false,
            Some("eu") => true,
            Some(other) => {
                return Err(sendgrid::invalid(format!(
                    "the region input must be global or eu, not {other:?}: \
                     change it in the connector's settings"
                )));
            }
        };
        let base = if eu && base == DEFAULT_BASE_URL {
            EU_BASE_URL.to_owned()
        } else {
            base
        };
        Ok(Self { base })
    }

    /// A request of `path` (from `/v3`).
    fn request(&self, method: Method, path: &str) -> Request {
        Request::new(method, format!("{}{path}", self.base)).header("accept", "application/json")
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
    /// Never: the bodies are JSON values or derived `Serialize` structs of
    /// strings, numbers and maps with string keys, which always encode.
    fn send(&self, method: Method, path: &str, body: &impl Serialize) -> Request {
        let body = serde_json::to_vec(body).expect("a JSON body always encodes");
        self.request(method, path)
            .header("content-type", "application/json")
            .body(body)
    }
}

#[cfg(test)]
mod tests;
