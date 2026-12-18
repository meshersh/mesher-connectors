// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Google Forms through a Google sign-in with the connector's own OAuth
//! client: create a form with its questions, read it, add, change and
//! delete questions by item id or title, change its title and description,
//! publish it, and read its responses with answers keyed by question title.
//!
//! The tools are task-shaped, not one per API method: one tool may read
//! the form first (to find a question by title, or the titles answers are
//! keyed by) and then write it. The host adds the signed-in user's access
//! token after a request leaves the component, so this code never sees it.

use std::str::FromStr;

use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, encode, fetch, finish,
};
use mesher_sdk::http::Request;
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::{Deserialize, Serialize};

mod form;
mod question;
mod tools;

use form::Form;
use question::Change;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// The API's host unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://forms.googleapis.com";

/// The OAuth scopes the sign-in asks for, as the manifest's `auth` names
/// them: `forms.body` creates, reads, edits and publishes forms;
/// `forms.responses.readonly` reads their responses.
pub const SCOPES: [&str; 2] = [
    "https://www.googleapis.com/auth/forms.body",
    "https://www.googleapis.com/auth/forms.responses.readonly",
];

/// The name tool errors give the API.
const PROVIDER: &str = "Google Forms";

/// The connector.
#[derive(Debug)]
pub struct GoogleForms;

impl Connector for GoogleForms {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(GoogleForms);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    CreateForm,
    GetForm,
    AddQuestions,
    UpdateFormInfo,
    UpdateQuestion,
    DeleteQuestion,
    PublishForm,
    GetResponses,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "createForm" => Ok(Self::CreateForm),
            "getForm" => Ok(Self::GetForm),
            "addQuestions" => Ok(Self::AddQuestions),
            "updateFormInfo" => Ok(Self::UpdateFormInfo),
            "updateQuestion" => Ok(Self::UpdateQuestion),
            "deleteQuestion" => Ok(Self::DeleteQuestion),
            "publishForm" => Ok(Self::PublishForm),
            "getResponses" => Ok(Self::GetResponses),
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
        Tool::CreateForm => tools::forms::create_form(&api, transport, request.json()?),
        Tool::GetForm => tools::forms::get_form(&api, transport, &request.json()?),
        Tool::UpdateFormInfo => tools::forms::update_form_info(&api, transport, request.json()?),
        Tool::PublishForm => tools::forms::publish_form(&api, transport, &request.json()?),
        Tool::AddQuestions => tools::questions::add_questions(&api, transport, request.json()?),
        Tool::UpdateQuestion => tools::questions::update_question(&api, transport, request.json()?),
        Tool::DeleteQuestion => {
            tools::questions::delete_question(&api, transport, &request.json()?)
        }
        Tool::GetResponses => tools::responses::get_responses(&api, transport, &request.json()?),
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

    /// The collection of forms: `forms.create` posts here.
    fn forms_url(&self) -> String {
        format!("{}/v1/forms", self.base)
    }

    /// The URL of one form.
    fn form_url(&self, form_id: &str) -> String {
        format!("{}/v1/forms/{}", self.base, encode(form_id))
    }

    /// A GET of `url`, asking for JSON.
    fn get(url: String) -> Request {
        Request::get(url).header("accept", "application/json")
    }

    /// A POST of `body` as JSON to `url`.
    ///
    /// # Panics
    ///
    /// Never: every body is a derived `Serialize` of strings, numbers,
    /// booleans and lists of them, which always encodes.
    fn post(url: String, body: &impl Serialize) -> Request {
        Request::post(url)
            .json(body)
            .expect("request bodies always encode as JSON")
            .header("accept", "application/json")
    }

    /// The form `form_id`, as `forms.get` answers it.
    fn form(&self, transport: &mut impl Transport, form_id: &str) -> Result<Form, Failure> {
        fetch(transport, PROVIDER, Self::get(self.form_url(form_id)))
    }

    /// Applies `changes` to the form in one `forms.batchUpdate` and answers
    /// the form as it is after them. With `revision` (the `revisionId` of
    /// the form the changes were planned on), the API moves the changes'
    /// item indexes past whatever changed since.
    fn batch_update(
        &self,
        transport: &mut impl Transport,
        form_id: &str,
        changes: Vec<Change>,
        revision: Option<String>,
    ) -> Result<Updated, Failure> {
        let body = BatchUpdate {
            include_form_in_response: true,
            requests: changes,
            write_control: revision.map(|target_revision_id| WriteControl { target_revision_id }),
        };
        let url = format!("{}:batchUpdate", self.form_url(form_id));
        fetch(transport, PROVIDER, Self::post(url, &body))
    }
}

/// The body of `forms.batchUpdate`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BatchUpdate {
    include_form_in_response: bool,
    requests: Vec<Change>,
    #[serde(skip_serializing_if = "Option::is_none")]
    write_control: Option<WriteControl>,
}

/// Which revision a batch of changes was planned on.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct WriteControl {
    target_revision_id: String,
}

/// What `forms.batchUpdate` answers: the form after the changes, and one
/// reply per change (a `createItem` reply names the item it made).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Updated {
    form: Form,
    replies: Vec<Reply>,
}

/// One change's reply.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Reply {
    create_item: Option<CreatedItem>,
}

/// The item a `createItem` made.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct CreatedItem {
    item_id: String,
}

#[cfg(test)]
mod tests;
