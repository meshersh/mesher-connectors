// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Questions as an agent describes them (a simple `type`, a title, its
//! choices or bounds), checked and turned into the API's items, and the
//! `forms.batchUpdate` requests the tools send.

use mesher_connectors_kit::Failure;
use serde::{Deserialize, Serialize};

use crate::tools::invalid;

/// One question as an agent describes it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct QuestionSpec {
    #[serde(rename = "type")]
    kind: QuestionType,
    title: String,
    description: Option<String>,
    required: Option<bool>,
    options: Option<Vec<String>>,
    low: Option<i64>,
    high: Option<i64>,
    low_label: Option<String>,
    high_label: Option<String>,
}

/// The kinds of question a form can be given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum QuestionType {
    Text,
    Paragraph,
    MultipleChoice,
    Checkboxes,
    Dropdown,
    Scale,
    Date,
    Time,
}

impl QuestionType {
    /// The API's choice type, for a question with choices.
    fn choice(self) -> Option<&'static str> {
        match self {
            Self::MultipleChoice => Some("RADIO"),
            Self::Checkboxes => Some("CHECKBOX"),
            Self::Dropdown => Some("DROP_DOWN"),
            _ => None,
        }
    }
}

/// One change of a `forms.batchUpdate`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(crate) enum Change {
    CreateItem {
        item: NewItem,
        location: Location,
    },
    UpdateItem {
        item: ItemPatch,
        location: Location,
        update_mask: String,
    },
    DeleteItem {
        location: Location,
    },
    UpdateFormInfo {
        info: InfoPatch,
        update_mask: String,
    },
}

/// Where an item is: its index among all the form's items.
#[derive(Debug, Serialize)]
pub(crate) struct Location {
    pub index: usize,
}

/// A new question item.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NewItem {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    question_item: NewQuestionItem,
}

#[derive(Debug, Serialize)]
struct NewQuestionItem {
    question: NewQuestion,
}

#[derive(Debug, Serialize)]
struct NewQuestion {
    #[serde(skip_serializing_if = "Option::is_none")]
    required: Option<bool>,
    #[serde(flatten)]
    kind: Kind,
}

/// A question's kind, as the API names it.
#[expect(clippy::enum_variant_names, reason = "the API's names")]
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Kind {
    TextQuestion {
        paragraph: bool,
    },
    ChoiceQuestion(Choices),
    ScaleQuestion(Scale),
    DateQuestion {
        include_time: bool,
        include_year: bool,
    },
    TimeQuestion {
        duration: bool,
    },
}

/// A question's choices.
#[derive(Debug, Serialize)]
pub(crate) struct Choices {
    #[serde(rename = "type")]
    pub kind: String,
    pub options: Vec<Choice>,
    #[serde(skip_serializing_if = "is_false")]
    pub shuffle: bool,
}

/// One choice.
#[derive(Debug, Serialize)]
pub(crate) struct Choice {
    pub value: String,
}

/// A linear scale's bounds and labels.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Scale {
    low: i64,
    high: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    low_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    high_label: Option<String>,
}

/// New values for an item; only what the update mask names is changed.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ItemPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub question_item: Option<QuestionPatchItem>,
}

/// New values for an item's question.
#[derive(Debug, Serialize)]
pub(crate) struct QuestionPatchItem {
    pub question: QuestionPatch,
}

/// New values for a question.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct QuestionPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub choice_question: Option<Choices>,
}

/// New values for the form's title and description.
#[derive(Debug, Serialize)]
pub(crate) struct InfoPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde's skip_serializing_if passes a reference"
)]
fn is_false(value: &bool) -> bool {
    !value
}

/// The API's items for `questions`, each checked, so that a bad one fails
/// before anything is sent.
pub(crate) fn new_items(questions: Vec<QuestionSpec>) -> Result<Vec<NewItem>, Failure> {
    questions
        .into_iter()
        .enumerate()
        .map(|(n, spec)| new_item(n + 1, spec))
        .collect()
}

/// `createItem` changes that put `items` in order from index `start`.
pub(crate) fn create_items(items: Vec<NewItem>, start: usize) -> Vec<Change> {
    items
        .into_iter()
        .enumerate()
        .map(|(n, item)| Change::CreateItem {
            item,
            location: Location { index: start + n },
        })
        .collect()
}

/// The API's item for question number `n`, `spec`.
fn new_item(n: usize, spec: QuestionSpec) -> Result<NewItem, Failure> {
    let title = spec.title.trim();
    if title.is_empty() {
        return Err(invalid(format!("question {n} needs a title")));
    }
    let at = format!("question {n} ({title})");
    let choice = spec.kind.choice();
    if choice.is_none() && spec.options.is_some() {
        return Err(invalid(format!(
            "{at}: options fit only multipleChoice, checkboxes and dropdown"
        )));
    }
    let bounds = spec.low.is_some()
        || spec.high.is_some()
        || spec.low_label.is_some()
        || spec.high_label.is_some();
    if spec.kind != QuestionType::Scale && bounds {
        return Err(invalid(format!(
            "{at}: low, high, lowLabel and highLabel fit only scale"
        )));
    }
    let kind = match spec.kind {
        QuestionType::Text | QuestionType::Paragraph => Kind::TextQuestion {
            paragraph: spec.kind == QuestionType::Paragraph,
        },
        QuestionType::MultipleChoice | QuestionType::Checkboxes | QuestionType::Dropdown => {
            Kind::ChoiceQuestion(Choices {
                kind: choice.unwrap_or_default().to_owned(),
                options: options(spec.options.unwrap_or_default(), &at)?,
                shuffle: false,
            })
        }
        QuestionType::Scale => {
            let (low, high) = (spec.low.unwrap_or(1), spec.high.unwrap_or(5));
            if low >= high {
                return Err(invalid(format!(
                    "{at}: a scale needs low below high, not {low} to {high}"
                )));
            }
            Kind::ScaleQuestion(Scale {
                low,
                high,
                low_label: spec.low_label,
                high_label: spec.high_label,
            })
        }
        QuestionType::Date => Kind::DateQuestion {
            include_time: false,
            include_year: true,
        },
        QuestionType::Time => Kind::TimeQuestion { duration: false },
    };
    Ok(NewItem {
        title: title.to_owned(),
        description: spec.description,
        question_item: NewQuestionItem {
            question: NewQuestion {
                required: spec.required,
                kind,
            },
        },
    })
}

/// The choices `values` make, refused when there are none or one is blank.
pub(crate) fn options(values: Vec<String>, at: &str) -> Result<Vec<Choice>, Failure> {
    if values.is_empty() {
        return Err(invalid(format!("{at}: give at least one option")));
    }
    if values.iter().any(|value| value.trim().is_empty()) {
        return Err(invalid(format!("{at}: an option cannot be blank")));
    }
    Ok(values.into_iter().map(|value| Choice { value }).collect())
}
