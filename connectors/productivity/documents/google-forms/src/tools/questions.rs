// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `addQuestions`, `updateQuestion` and `deleteQuestion`: each reads the
//! form first (to count its items, or to find a question by id or title)
//! and then changes it in one `forms.batchUpdate`, planned on the revision
//! it read.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::{Deserialize, Serialize};

use super::{find, form_id, invalid};
use crate::Api;
use crate::form::{QuestionView, kind_of};
use crate::question::{
    Change, Choices, ItemPatch, Location, QuestionPatch, QuestionPatchItem, QuestionSpec,
    create_items, new_items, options,
};

/// `addQuestions`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddQuestions {
    form_id: String,
    questions: Vec<QuestionSpec>,
}

/// What `addQuestions` answers.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Added {
    form_id: String,
    added: Vec<QuestionView>,
}

/// Appends the questions after the form's last item.
pub fn add_questions(
    api: &Api,
    transport: &mut impl Transport,
    input: AddQuestions,
) -> Result<ToolResponse, Failure> {
    let id = form_id(&input.form_id)?;
    if input.questions.is_empty() {
        return Err(invalid("give at least one question"));
    }
    let items = new_items(input.questions)?;
    let form = api.form(transport, &id)?;
    let changes = create_items(items, form.items.len());
    let updated = api.batch_update(transport, &id, changes, form.revision_id)?;
    let made: Vec<&str> = updated
        .replies
        .iter()
        .filter_map(|reply| reply.create_item.as_ref())
        .map(|created| created.item_id.as_str())
        .collect();
    let added = updated
        .form
        .items
        .iter()
        .filter(|item| made.contains(&item.item_id.as_str()))
        .filter_map(QuestionView::of)
        .collect();
    structured(&Added { form_id: id, added })
}

/// `updateQuestion`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateQuestion {
    form_id: String,
    question: String,
    title: Option<String>,
    description: Option<String>,
    required: Option<bool>,
    options: Option<Vec<String>>,
}

/// What `updateQuestion` answers.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Updated {
    form_id: String,
    question: QuestionView,
}

/// Changes one question's title, description, required flag or choices.
pub fn update_question(
    api: &Api,
    transport: &mut impl Transport,
    input: UpdateQuestion,
) -> Result<ToolResponse, Failure> {
    let id = form_id(&input.form_id)?;
    let title = input.title.map(|title| title.trim().to_owned());
    if title.as_ref().is_some_and(String::is_empty) {
        return Err(invalid("a question's title cannot be blank"));
    }
    let mask: Vec<&str> = [
        title.as_ref().map(|_| "title"),
        input.description.as_ref().map(|_| "description"),
        input.required.map(|_| "questionItem.question.required"),
        input
            .options
            .as_ref()
            .map(|_| "questionItem.question.choiceQuestion"),
    ]
    .into_iter()
    .flatten()
    .collect();
    if mask.is_empty() {
        return Err(invalid("give title, description, required or options"));
    }
    let form = api.form(transport, &id)?;
    let (index, item) = find(&form, &input.question)?;
    let Some(question) = item.question_item.as_ref().map(|asked| &asked.question) else {
        return Err(invalid(format!(
            "{:?} is a grid: updateQuestion changes single questions; delete the grid and add questions instead",
            item.title
        )));
    };
    let choice_question = match input.options {
        None => None,
        Some(values) => {
            let Some(current) = &question.choice_question else {
                return Err(invalid(format!(
                    "{:?} is a {} question: options fit only multipleChoice, checkboxes and dropdown",
                    item.title,
                    kind_of(question)
                )));
            };
            Some(Choices {
                kind: current.kind.clone(),
                options: options(values, &format!("question {:?}", item.title))?,
                shuffle: current.shuffle,
            })
        }
    };
    let question_item =
        (input.required.is_some() || choice_question.is_some()).then_some(QuestionPatchItem {
            question: QuestionPatch {
                required: input.required,
                choice_question,
            },
        });
    let change = Change::UpdateItem {
        item: ItemPatch {
            title,
            description: input.description,
            question_item,
        },
        location: Location { index },
        update_mask: mask.join(","),
    };
    let item_id = item.item_id.clone();
    let updated = api.batch_update(transport, &id, vec![change], form.revision_id.clone())?;
    let question = updated
        .form
        .items
        .iter()
        .find(|item| item.item_id == item_id)
        .and_then(QuestionView::of)
        .ok_or_else(|| {
            Failure::Connector(ConnectorError::Upstream(format!(
                "Google Forms answered without the question {item_id} it updated"
            )))
        })?;
    structured(&Updated {
        form_id: id,
        question,
    })
}

/// `deleteQuestion`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeleteQuestion {
    form_id: String,
    question: String,
}

/// What `deleteQuestion` answers.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Removal {
    form_id: String,
    deleted: String,
    title: String,
}

/// Deletes one question or grid.
pub fn delete_question(
    api: &Api,
    transport: &mut impl Transport,
    input: &DeleteQuestion,
) -> Result<ToolResponse, Failure> {
    let id = form_id(&input.form_id)?;
    let form = api.form(transport, &id)?;
    let (index, item) = find(&form, &input.question)?;
    let change = Change::DeleteItem {
        location: Location { index },
    };
    api.batch_update(transport, &id, vec![change], form.revision_id.clone())?;
    structured(&Removal {
        form_id: id,
        deleted: item.item_id.clone(),
        title: item.title.clone(),
    })
}
