// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createForm`, `getForm`, `updateFormInfo` and `publishForm`: a form as
//! a whole.

use mesher_connectors_kit::{Failure, Transport, fetch, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};

use super::{form_id, invalid, noting};
use crate::form::{Form, FormView, PublishSettings, PublishState};
use crate::question::{Change, InfoPatch, QuestionSpec, create_items, new_items};
use crate::{Api, PROVIDER};

/// `createForm`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CreateForm {
    title: String,
    description: Option<String>,
    #[serde(default)]
    questions: Vec<QuestionSpec>,
    #[serde(default)]
    publish: bool,
}

/// `forms.create`'s body: only the titles are taken.
#[derive(Debug, Serialize)]
struct NewForm<'a> {
    info: NewInfo<'a>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewInfo<'a> {
    title: &'a str,
    document_title: &'a str,
}

/// Creates a form unpublished, gives it its description and questions in
/// one `forms.batchUpdate`, then publishes it if asked: a form never takes
/// responses before its questions are on it.
pub fn create_form(
    api: &Api,
    transport: &mut impl Transport,
    input: CreateForm,
) -> Result<ToolResponse, Failure> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(invalid("give the form a title"));
    }
    let mut changes = create_items(new_items(input.questions)?, 0);
    if let Some(description) = input.description {
        changes.insert(
            0,
            Change::UpdateFormInfo {
                info: InfoPatch {
                    title: None,
                    description: Some(description),
                },
                update_mask: "description".to_owned(),
            },
        );
    }
    let body = NewForm {
        info: NewInfo {
            title,
            document_title: title,
        },
    };
    let url = format!("{}?unpublished=true", api.forms_url());
    let mut form: Form = fetch(transport, PROVIDER, Api::post(url, &body))?;
    let id = form.form_id.clone();
    if !changes.is_empty() {
        let note = format!(
            "the form {id} was made without its description and questions: add them with updateFormInfo and addQuestions"
        );
        form = api
            .batch_update(transport, &id, changes, None)
            .map_err(|failure| noting(failure, &note))?
            .form;
    }
    if input.publish {
        let note = format!("the form {id} was made but is not published: call publishForm");
        let state = set_publish_state(api, transport, &id, true, true)
            .map_err(|failure| noting(failure, &note))?;
        form.publish_settings = Some(PublishSettings {
            publish_state: state,
        });
    }
    structured(&FormView::of(form))
}

/// `getForm`'s input, and any input that names just a form.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormRef {
    form_id: String,
}

/// The form with its questions.
pub fn get_form(
    api: &Api,
    transport: &mut impl Transport,
    input: &FormRef,
) -> Result<ToolResponse, Failure> {
    let id = form_id(&input.form_id)?;
    structured(&FormView::of(api.form(transport, &id)?))
}

/// `updateFormInfo`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateFormInfo {
    form_id: String,
    title: Option<String>,
    description: Option<String>,
}

/// Changes the form's title, description or both.
pub fn update_form_info(
    api: &Api,
    transport: &mut impl Transport,
    input: UpdateFormInfo,
) -> Result<ToolResponse, Failure> {
    let id = form_id(&input.form_id)?;
    let title = input.title.map(|title| title.trim().to_owned());
    if title.as_ref().is_some_and(String::is_empty) {
        return Err(invalid("a form's title cannot be blank"));
    }
    let mask: Vec<&str> = [
        title.as_ref().map(|_| "title"),
        input.description.as_ref().map(|_| "description"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if mask.is_empty() {
        return Err(invalid("give title, description or both"));
    }
    let change = Change::UpdateFormInfo {
        info: InfoPatch {
            title,
            description: input.description,
        },
        update_mask: mask.join(","),
    };
    let updated = api.batch_update(transport, &id, vec![change], None)?;
    structured(&FormView::of(updated.form))
}

/// `publishForm`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PublishForm {
    form_id: String,
    published: bool,
    accepting_responses: Option<bool>,
}

/// `forms.setPublishSettings`' body.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetPublishSettings {
    publish_settings: NewPublishSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewPublishSettings {
    publish_state: NewPublishState,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct NewPublishState {
    is_published: bool,
    is_accepting_responses: bool,
}

/// What `forms.setPublishSettings` answers.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct PublishAnswer {
    publish_settings: PublishSettings,
}

/// What `publishForm` answers.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Publication {
    form_id: String,
    published: bool,
    accepting_responses: bool,
}

/// Publishes or unpublishes the form, and opens or closes it for
/// responses (by default with publishing).
pub fn publish_form(
    api: &Api,
    transport: &mut impl Transport,
    input: &PublishForm,
) -> Result<ToolResponse, Failure> {
    let id = form_id(&input.form_id)?;
    let accepting = input.accepting_responses.unwrap_or(input.published);
    if accepting && !input.published {
        return Err(invalid(
            "a form takes responses only while it is published: give published true, or acceptingResponses false",
        ));
    }
    let state = set_publish_state(api, transport, &id, input.published, accepting)?;
    structured(&Publication {
        form_id: id,
        published: state.is_published,
        accepting_responses: state.is_accepting_responses,
    })
}

/// Sets the form's publish state, answering it as the API now has it.
fn set_publish_state(
    api: &Api,
    transport: &mut impl Transport,
    id: &str,
    published: bool,
    accepting: bool,
) -> Result<PublishState, Failure> {
    let body = SetPublishSettings {
        publish_settings: NewPublishSettings {
            publish_state: NewPublishState {
                is_published: published,
                is_accepting_responses: accepting,
            },
        },
    };
    let url = format!("{}:setPublishSettings", api.form_url(id));
    let answer: PublishAnswer = fetch(transport, PROVIDER, Api::post(url, &body))?;
    Ok(answer.publish_settings.publish_state)
}
