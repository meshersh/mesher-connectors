// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Gmail through Google sign-in, shaped around what agents do with mail:
//! search and read whole messages in one call, send, reply and forward
//! without building MIME, keep drafts, organize mail by outcome (archive,
//! trash, mark read...), download attachments and manage labels.
//!
//! The host runs the OAuth 2.0 sign-in, refreshes the token and adds
//! `Authorization: Bearer …` after a request leaves the component, so this
//! code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, encode, finish, refusal, with_query,
};
use mesher_sdk::http::{Method, Request};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Serialize;
use serde_json::Value;

mod mime;
mod read;
mod tools;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's base URL unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://gmail.googleapis.com";

/// The one OAuth scope every tool needs: read, send, drafts, labels and
/// trash, but never permanent deletion.
pub const SCOPE: &str = "https://www.googleapis.com/auth/gmail.modify";

/// The name tool errors give the API.
const PROVIDER: &str = "Gmail";

/// The connector.
#[derive(Debug)]
pub struct Gmail;

impl Connector for Gmail {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Gmail);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    SearchEmails,
    ReadThread,
    SendEmail,
    ReplyToEmail,
    ForwardEmail,
    SaveDraft,
    SendDraft,
    DiscardDraft,
    OrganizeEmail,
    GetAttachment,
    ManageLabels,
    GetProfile,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "searchEmails" => Self::SearchEmails,
            "readThread" => Self::ReadThread,
            "sendEmail" => Self::SendEmail,
            "replyToEmail" => Self::ReplyToEmail,
            "forwardEmail" => Self::ForwardEmail,
            "saveDraft" => Self::SaveDraft,
            "sendDraft" => Self::SendDraft,
            "discardDraft" => Self::DiscardDraft,
            "organizeEmail" => Self::OrganizeEmail,
            "getAttachment" => Self::GetAttachment,
            "manageLabels" => Self::ManageLabels,
            "getProfile" => Self::GetProfile,
            other => return Err(ConnectorError::NotFound(format!("no tool {other}"))),
        })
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
        Tool::SearchEmails => tools::search::search_emails(&api, transport, &request.json()?),
        Tool::ReadThread => tools::search::read_thread(&api, transport, &request.json()?),
        Tool::SendEmail => tools::send::send_email(&api, transport, request.json()?),
        Tool::ReplyToEmail => tools::send::reply_to_email(&api, transport, request.json()?),
        Tool::ForwardEmail => tools::send::forward_email(&api, transport, request.json()?),
        Tool::SaveDraft => tools::drafts::save_draft(&api, transport, request.json()?),
        Tool::SendDraft => tools::drafts::send_draft(&api, transport, &request.json()?),
        Tool::DiscardDraft => tools::drafts::discard_draft(&api, transport, &request.json()?),
        Tool::OrganizeEmail => tools::organize::organize_email(&api, transport, request.json()?),
        Tool::GetAttachment => {
            tools::attachments::get_attachment(&api, transport, &request.json()?)
        }
        Tool::ManageLabels => tools::labels::manage_labels(&api, transport, &request.json()?),
        Tool::GetProfile => tools::labels::get_profile(&api, transport, &request.json()?),
    }
}

/// Where the API is.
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

    /// `/gmail/v1/users/{user}/{path}` under the base URL.
    fn url(&self, user: &str, path: &str) -> String {
        format!("{}/gmail/v1/users/{}/{path}", self.base, encode(user))
    }

    /// A GET of `path` for `user`, with `query` pairs that have a value.
    fn get<'a>(
        &self,
        user: &str,
        path: &str,
        query: impl IntoIterator<Item = (&'a str, Option<String>)>,
    ) -> Request {
        Request::get(with_query(&self.url(user, path), query)).header("accept", "application/json")
    }

    /// A DELETE of `path` for `user`.
    fn delete(&self, user: &str, path: &str) -> Request {
        Request::new(Method::Delete, self.url(user, path)).header("accept", "application/json")
    }

    /// A `method` with `body` as JSON to `path` for `user`.
    ///
    /// # Panics
    ///
    /// Never: every body is a derived `Serialize` of strings, numbers and
    /// lists, or a JSON value, which always encodes.
    fn send_json(&self, method: Method, user: &str, path: &str, body: &impl Serialize) -> Request {
        Request::new(method, self.url(user, path))
            .json(body)
            .expect("request bodies always encode as JSON")
            .header("accept", "application/json")
    }

    /// A media upload of the RFC 5322 message `raw` with the resource
    /// `metadata`, to the upload URI of `path` (`uploadType=multipart`): the
    /// way the API takes a message of up to 35 MB.
    fn upload(
        &self,
        method: Method,
        user: &str,
        path: &str,
        metadata: &Value,
        raw: &str,
    ) -> Request {
        let boundary = mime::boundary("upload", &[raw]);
        let body = format!(
            "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n\
             --{boundary}\r\nContent-Type: message/rfc822\r\n\r\n{raw}\r\n--{boundary}--\r\n"
        );
        let url = format!(
            "{}/upload/gmail/v1/users/{}/{path}?uploadType=multipart",
            self.base,
            encode(user)
        );
        Request::new(method, url)
            .header("accept", "application/json")
            .header(
                "content-type",
                format!("multipart/related; boundary=\"{boundary}\""),
            )
            .body(body)
    }
}

/// The user a call acts for: `userId`, else `me`, the signed-in user.
fn user(user_id: Option<&str>) -> &str {
    user_id
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .unwrap_or("me")
}

/// Sends `request`, whose 2xx answer has no body (a delete, a batch
/// change), and stops with the API's refusal outside 2xx.
fn send_empty(transport: &mut impl Transport, request: Request) -> Result<(), Failure> {
    let response = transport.send(request)?;
    if (200..300).contains(&response.status) {
        Ok(())
    } else {
        Err(api_error(refusal(PROVIDER, &response)))
    }
}

/// Input the API would refuse, refused before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A tool error the model reads and can act on.
fn api_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message))
}

#[cfg(test)]
mod tests;
