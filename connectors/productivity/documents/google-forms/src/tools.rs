// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The tools: their inputs, the requests they make and the answers they
//! give. Field names follow the manifest's schemas.

use mesher_connectors_kit::Failure;
use mesher_sdk::{ConnectorError, ToolResponse};
use serde_json::Value;

use crate::form::{Form, Item};

pub mod forms;
pub mod questions;
pub mod responses;

/// Input the API would refuse, refused before anything is sent.
pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// The form id in `input`: the id itself, or a form's edit link
/// (`…/forms/d/<id>/edit`). A responder link (`…/forms/d/e/<id>/…`)
/// carries another id, which the API does not take.
pub(crate) fn form_id(input: &str) -> Result<String, Failure> {
    let input = input.trim();
    if input.contains("/forms/d/e/") {
        return Err(invalid(
            "that is the form's responder link, whose id the API does not take: give the edit link (…/forms/d/<id>/edit) or the form id",
        ));
    }
    let id = match input.split_once("/forms/d/") {
        Some((_, rest)) => rest.split(['/', '?', '#']).next().unwrap_or_default(),
        None => input,
    };
    if id.is_empty() {
        return Err(invalid("give formId: the form id or its edit link"));
    }
    Ok(id.to_owned())
}

/// The item `wanted` names on `form`, and its index among all the form's
/// items (which is what the API's locations count): a question or grid
/// found by item id, question id or title (any case). A title that
/// matches nothing or several items is refused with what the form has,
/// so the agent can pick.
pub(crate) fn find<'a>(form: &'a Form, wanted: &str) -> Result<(usize, &'a Item), Failure> {
    let wanted = wanted.trim();
    let asking: Vec<(usize, &Item)> = form
        .items
        .iter()
        .enumerate()
        .filter(|(_, item)| item.asks())
        .collect();
    let by_id = asking.iter().find(|(_, item)| {
        item.item_id == wanted
            || item
                .question_item
                .as_ref()
                .is_some_and(|question| question.question.question_id == wanted)
    });
    if let Some(found) = by_id {
        return Ok(*found);
    }
    let lower = wanted.to_lowercase();
    let titled: Vec<&(usize, &Item)> = asking
        .iter()
        .filter(|(_, item)| item.title.trim().to_lowercase() == lower)
        .collect();
    match titled.as_slice() {
        [found] => Ok(**found),
        [] if asking.is_empty() => Err(invalid(format!(
            "no question {wanted:?} on the form, which has no questions"
        ))),
        [] => {
            let questions: Vec<String> = asking
                .iter()
                .map(|(_, item)| format!("{:?} ({})", item.title, item.item_id))
                .collect();
            Err(invalid(format!(
                "no question {wanted:?} on the form; its questions are {}",
                questions.join(", ")
            )))
        }
        many => {
            let ids: Vec<&str> = many.iter().map(|(_, item)| item.item_id.as_str()).collect();
            Err(invalid(format!(
                "several questions are titled {wanted:?}: give one of their ids, {}",
                ids.join(", ")
            )))
        }
    }
}

/// `failure` with `note` after the API's refusal, for a step that fails
/// after an earlier one changed something.
pub(crate) fn noting(failure: Failure, note: &str) -> Failure {
    match failure {
        Failure::Api(refused) => {
            Failure::Api(ToolResponse::error(format!("{}; {note}", said(&refused))))
        }
        Failure::Connector(err) => {
            Failure::Connector(ConnectorError::Upstream(format!("{err}; {note}")))
        }
    }
}

/// The text of a tool answer's content blocks.
fn said(answer: &ToolResponse) -> String {
    let blocks: Vec<Value> = serde_json::from_str(&answer.content).unwrap_or_default();
    blocks
        .iter()
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join(" ")
}
