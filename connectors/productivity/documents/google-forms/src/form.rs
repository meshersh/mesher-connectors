// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! A form as the API answers it (the `Form` resource, only the fields the
//! tools read), and the shape the tools answer with: questions with a
//! simple `type`, their choices and bounds, and the form's publish state.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A form, as `forms.get` and `forms.batchUpdate` answer it.
#[expect(clippy::struct_field_names, reason = "the API's field names")]
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Form {
    pub form_id: String,
    pub info: Info,
    pub items: Vec<Item>,
    pub revision_id: Option<String>,
    pub responder_uri: Option<String>,
    pub linked_sheet_id: Option<String>,
    /// Missing on legacy forms, which cannot be published through the API.
    pub publish_settings: Option<PublishSettings>,
}

/// The form's title and description.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Info {
    pub title: String,
    pub document_title: Option<String>,
    pub description: Option<String>,
}

/// One item of a form: a question, a grid of questions, or something
/// that asks nothing (text, an image, a video, a page break).
#[expect(clippy::struct_field_names, reason = "the API's field names")]
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Item {
    pub item_id: String,
    pub title: String,
    pub description: Option<String>,
    pub question_item: Option<QuestionItem>,
    pub question_group_item: Option<QuestionGroupItem>,
}

impl Item {
    /// Whether the item asks something: a question or a grid.
    pub fn asks(&self) -> bool {
        self.question_item.is_some() || self.question_group_item.is_some()
    }
}

/// An item's single question.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct QuestionItem {
    pub question: Question,
}

/// A question, of one kind.
#[expect(clippy::struct_field_names, reason = "the API's field names")]
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Question {
    pub question_id: String,
    pub required: bool,
    pub choice_question: Option<ChoiceQuestion>,
    pub text_question: Option<TextQuestion>,
    pub scale_question: Option<ScaleQuestion>,
    pub date_question: Option<Value>,
    pub time_question: Option<Value>,
    pub rating_question: Option<RatingQuestion>,
    pub file_upload_question: Option<Value>,
    pub row_question: Option<RowQuestion>,
}

/// Choices: radio buttons, checkboxes or a dropdown.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ChoiceQuestion {
    #[serde(rename = "type")]
    pub kind: String,
    pub options: Vec<ChoiceOption>,
    pub shuffle: bool,
}

/// One choice. An `isOther` choice is the "Other:" box.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ChoiceOption {
    pub value: String,
    pub is_other: bool,
}

/// A line or a paragraph of text.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct TextQuestion {
    pub paragraph: bool,
}

/// A linear scale.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct ScaleQuestion {
    pub low: i64,
    pub high: i64,
    pub low_label: Option<String>,
    pub high_label: Option<String>,
}

/// A rating with icons.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct RatingQuestion {
    pub rating_scale_level: i64,
}

/// One row of a grid.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct RowQuestion {
    pub title: String,
}

/// A grid: one question per row, the same choices in every column.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct QuestionGroupItem {
    pub questions: Vec<Question>,
    pub grid: Option<Grid>,
}

/// A grid's columns.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Grid {
    pub columns: ChoiceQuestion,
}

/// Whether the form is published and takes responses.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PublishSettings {
    pub publish_state: PublishState,
}

/// The publish state; the API leaves out a flag that is false.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct PublishState {
    pub is_published: bool,
    pub is_accepting_responses: bool,
}

/// A form as the tools answer it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FormView {
    form_id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    document_title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    responder_uri: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    linked_sheet_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    published: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    accepting_responses: Option<bool>,
    questions: Vec<QuestionView>,
}

impl FormView {
    /// `form` with its questions and grids, in form order; items that ask
    /// nothing are left out.
    pub fn of(form: Form) -> Self {
        let state = form.publish_settings.map(|settings| settings.publish_state);
        Self {
            questions: form.items.iter().filter_map(QuestionView::of).collect(),
            form_id: form.form_id,
            title: form.info.title,
            description: form.info.description,
            document_title: form.info.document_title,
            responder_uri: form.responder_uri,
            linked_sheet_id: form.linked_sheet_id,
            published: state.as_ref().map(|state| state.is_published),
            accepting_responses: state.map(|state| state.is_accepting_responses),
        }
    }
}

/// A question (or a grid) as the tools answer it.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QuestionView {
    id: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(rename = "type")]
    kind: &'static str,
    required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    options: Option<Vec<String>>,
    #[serde(skip_serializing_if = "is_false")]
    other: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    rows: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    low: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    high: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    low_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    high_label: Option<String>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !value
}

impl QuestionView {
    /// The question or grid `item` asks, if it asks one.
    pub fn of(item: &Item) -> Option<Self> {
        let mut view = Self {
            id: item.item_id.clone(),
            title: item.title.clone(),
            description: item.description.clone(),
            kind: "other",
            required: false,
            options: None,
            other: false,
            rows: None,
            low: None,
            high: None,
            low_label: None,
            high_label: None,
        };
        if let Some(group) = &item.question_group_item {
            let columns = group.grid.as_ref().map(|grid| &grid.columns);
            view.kind = match columns.map(|columns| columns.kind.as_str()) {
                Some("CHECKBOX") => "checkboxGrid",
                _ => "grid",
            };
            view.required = group.questions.iter().any(|row| row.required);
            view.options = columns.map(|columns| choices(columns).0);
            view.rows = Some(
                group
                    .questions
                    .iter()
                    .map(|row| row_title(row).to_owned())
                    .collect(),
            );
            return Some(view);
        }
        let question = &item.question_item.as_ref()?.question;
        view.kind = kind_of(question);
        view.required = question.required;
        if let Some(choice) = &question.choice_question {
            let (options, other) = choices(choice);
            view.options = Some(options);
            view.other = other;
        }
        if let Some(scale) = &question.scale_question {
            view.low = Some(scale.low);
            view.high = Some(scale.high);
            view.low_label.clone_from(&scale.low_label);
            view.high_label.clone_from(&scale.high_label);
        }
        if let Some(rating) = &question.rating_question {
            view.high = Some(rating.rating_scale_level);
        }
        Some(view)
    }
}

/// The values of a question's choices, and whether one is "Other:".
fn choices(choice: &ChoiceQuestion) -> (Vec<String>, bool) {
    let values = choice
        .options
        .iter()
        .filter(|option| !option.is_other)
        .map(|option| option.value.clone())
        .collect();
    (values, choice.options.iter().any(|option| option.is_other))
}

/// A grid row's title.
pub(crate) fn row_title(row: &Question) -> &str {
    row.row_question
        .as_ref()
        .map_or("", |row| row.title.as_str())
}

/// The simple type of a single question.
pub(crate) fn kind_of(question: &Question) -> &'static str {
    if let Some(text) = &question.text_question {
        return if text.paragraph { "paragraph" } else { "text" };
    }
    if let Some(choice) = &question.choice_question {
        return match choice.kind.as_str() {
            "CHECKBOX" => "checkboxes",
            "DROP_DOWN" => "dropdown",
            _ => "multipleChoice",
        };
    }
    if question.scale_question.is_some() {
        "scale"
    } else if question.date_question.is_some() {
        "date"
    } else if question.time_question.is_some() {
        "time"
    } else if question.rating_question.is_some() {
        "rating"
    } else if question.file_upload_question.is_some() {
        "fileUpload"
    } else {
        "other"
    }
}
