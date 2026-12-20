// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Geckoboard's Datasets API at `https://api.geckoboard.com`: the datasets
//! that power Geckoboard dashboards, defined (fields and unique keys),
//! filled (append, upsert, replace or clear) and deleted, and the API key
//! checked.
//!
//! The host signs every request with HTTP Basic `<API key>:` (the
//! manifest's `basic` scheme with an empty password) after it leaves the
//! component, so this code never sees the key. Geckoboard refuses with
//! `{"error": {"message": "…"}}`, and a missing or refused key with
//! `{"errors": [{"message": "…"}]}`. The API cannot list datasets or read
//! rows back, so the tools check what they send against the fields first.

use std::fmt::Write as _;
use std::str::FromStr;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, finish,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde_json::Value;

mod datasets;
mod schema;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where the API is unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.geckoboard.com";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-geckoboard-datasets/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Geckoboard";

/// Where users learn where their API key is.
const KEY_PAGE: &str = "https://developer.geckoboard.com/";

/// The connector.
#[derive(Debug)]
pub struct GeckoboardDatasets;

impl Connector for GeckoboardDatasets {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GeckoboardDatasets);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    PushRows,
    DefineDataset,
    DeleteDataset,
    CheckKey,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "pushRows" => Ok(Self::PushRows),
            "defineDataset" => Ok(Self::DefineDataset),
            "deleteDataset" => Ok(Self::DeleteDataset),
            "checkKey" => Ok(Self::CheckKey),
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
    let mut api = Api {
        base: settings.base_url("base_url", DEFAULT_BASE_URL),
        transport,
    };
    match tool {
        Tool::PushRows => datasets::push_rows(&mut api, &request.json()?),
        Tool::DefineDataset => datasets::define_dataset(&mut api, &request.json()?),
        Tool::DeleteDataset => datasets::delete_dataset(&mut api, &request.json()?),
        Tool::CheckKey => datasets::check_key(&mut api, &request.json()?),
    }
}

/// A refusal of the tool's input, before anything is sent.
pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A tool error the model can act on.
pub(crate) fn tool_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// The API and the transport that reaches it.
pub(crate) struct Api<'a> {
    /// The API's address, such as `https://api.geckoboard.com`.
    base: String,
    transport: &'a mut dyn Transport,
}

/// A refusal: the status Geckoboard answered and what the tool error says.
pub(crate) type Refusal = (u16, String);

impl Api<'_> {
    /// Sends `body` as JSON (none when `None`) to `path`: the decoded 2xx
    /// answer (null when blank), or the refusal.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or a 2xx answer is not
    /// JSON.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    pub(crate) fn send(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Result<Value, Refusal>, Failure> {
        let mut request = Request::new(method, format!("{}{path}", self.base))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT);
        if let Some(body) = body {
            request = request.json(body).expect("a JSON value always encodes");
        }
        let response = self.transport.send(request)?;
        if !(200..300).contains(&response.status) {
            return Ok(Err((response.status, refusal(&response))));
        }
        if response.body.iter().all(u8::is_ascii_whitespace) {
            return Ok(Ok(Value::Null));
        }
        serde_json::from_slice(&response.body)
            .map(Ok)
            .map_err(|err| {
                Failure::Connector(ConnectorError::Upstream(format!(
                    "{PROVIDER} sent an answer that could not be read: {err}"
                )))
            })
    }
}

/// What a refusal says: `Geckoboard answered <status>: <message>`, with a
/// hint for a refused key and for the rate limit.
fn refusal(response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let message = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|value| message_of(&value))
        .unwrap_or_else(|| body.trim().to_owned());
    let mut text = format!("{PROVIDER} answered {}", response.status);
    if !message.is_empty() {
        let _ = write!(text, ": {}", cut(&message, MAX_ERROR_CHARS));
    }
    if text.ends_with('.') {
        text.pop();
    }
    match response.status {
        401 => {
            let _ = write!(
                text,
                ". The API key was refused: copy it from Geckoboard (your initials at the top \
                 right, then Account, then API Key; {KEY_PAGE}), then run mesher \
                 geckoboard-datasets tools auth logout and auth login again"
            );
        }
        429 => {
            let wait = response.header("retry-after").unwrap_or("60");
            let _ = write!(
                text,
                ". Geckoboard takes 60 requests a minute per API key: wait {wait} seconds, then \
                 retry"
            );
        }
        _ => {}
    }
    text
}

/// The message in a Geckoboard error body: each `errors` entry's
/// `message`, else `error.message` (or an `error` text), else `message`.
fn message_of(value: &Value) -> Option<String> {
    let texts: Vec<&str> = if let Some(items) = value.get("errors").and_then(Value::as_array) {
        items.iter().filter_map(text_in).collect()
    } else {
        value
            .get("error")
            .or_else(|| value.get("message").map(|_| value))
            .and_then(text_in)
            .into_iter()
            .collect()
    };
    let text = texts
        .iter()
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    (!text.is_empty()).then_some(text)
}

/// The `message` of an error entry, or the entry itself when it is text.
fn text_in(entry: &Value) -> Option<&str> {
    entry
        .get("message")
        .and_then(Value::as_str)
        .or_else(|| entry.as_str())
}

#[cfg(test)]
mod tests;
