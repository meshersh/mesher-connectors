// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getResponses`: a page of responses with answers keyed by question
//! title, in the form's order, as text.

use std::collections::BTreeMap;

use mesher_connectors_kit::{Failure, Transport, fetch, structured, with_query};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{form_id, invalid};
use crate::form::{Form, row_title};
use crate::{Api, PROVIDER};

/// `getResponses`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GetResponses {
    form_id: String,
    since: Option<String>,
    page_size: Option<u32>,
    page_token: Option<String>,
}

/// What `forms.responses.list` answers.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct ResponseList {
    responses: Vec<FormResponse>,
    next_page_token: Option<String>,
}

/// One response, as the API gives it.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct FormResponse {
    response_id: String,
    last_submitted_time: Option<String>,
    respondent_email: Option<String>,
    total_score: Option<f64>,
    /// By question id.
    answers: BTreeMap<String, Answer>,
}

/// One answer: text, or uploaded files.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Answer {
    text_answers: Option<Answers<TextAnswer>>,
    file_upload_answers: Option<Answers<FileAnswer>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Answers<T> {
    answers: Vec<T>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct TextAnswer {
    value: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct FileAnswer {
    file_id: String,
    file_name: String,
}

impl Answer {
    /// The answer as one line of text: choices joined by ", ", a file as
    /// its name and Drive file id.
    fn text(&self) -> String {
        let mut parts: Vec<String> = self
            .text_answers
            .iter()
            .flat_map(|text| &text.answers)
            .map(|answer| answer.value.clone())
            .collect();
        parts.extend(
            self.file_upload_answers
                .iter()
                .flat_map(|files| &files.answers)
                .map(|file| format!("{} ({})", file.file_name, file.file_id)),
        );
        parts.join(", ")
    }
}

/// What `getResponses` answers.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    form_id: String,
    responses: Vec<ResponseView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_page_token: Option<String>,
}

/// One response as `getResponses` answers it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResponseView {
    response_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    submitted_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    respondent_email: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_score: Option<f64>,
    answers: Map<String, Value>,
}

/// Reads the form (for its question titles), then one page of responses.
pub fn get_responses(
    api: &Api,
    transport: &mut impl Transport,
    input: &GetResponses,
) -> Result<mesher_sdk::ToolResponse, Failure> {
    let id = form_id(&input.form_id)?;
    let filter = input.since.as_deref().map(since_filter).transpose()?;
    if input.page_size == Some(0) {
        return Err(invalid("pageSize is at least 1"));
    }
    let form = api.form(transport, &id)?;
    let url = with_query(
        &format!("{}/responses", api.form_url(&id)),
        [
            ("filter", filter),
            ("pageSize", input.page_size.map(|size| size.to_string())),
            ("pageToken", input.page_token.clone()),
        ],
    );
    let list: ResponseList = fetch(transport, PROVIDER, Api::get(url))?;
    let titles = titles(&form);
    let responses = list
        .responses
        .into_iter()
        .map(|response| view(response, &titles))
        .collect();
    structured(&Page {
        form_id: id,
        responses,
        next_page_token: list.next_page_token,
    })
}

/// The API's filter for responses submitted at or after `since`, an RFC
/// 3339 time in UTC ("Zulu"), as the API takes it.
fn since_filter(since: &str) -> Result<String, Failure> {
    let since = since.trim();
    if !(since.contains('T') && since.ends_with('Z')) {
        return Err(invalid(format!(
            "since is an RFC 3339 time in UTC, such as 2026-12-01T00:00:00Z, not {since:?}"
        )));
    }
    Ok(format!("timestamp >= {since}"))
}

/// Every question id on the form with the key its answers go under: the
/// question's title (a grid row's is "grid [row]"), in form order. A title
/// that is blank or already taken gets the question id after it.
fn titles(form: &Form) -> Vec<(String, String)> {
    let mut keys: Vec<(String, String)> = Vec::new();
    for item in &form.items {
        let mut asked: Vec<(&str, String)> = Vec::new();
        if let Some(question) = &item.question_item {
            asked.push((&question.question.question_id, item.title.clone()));
        }
        if let Some(group) = &item.question_group_item {
            for row in &group.questions {
                asked.push((
                    &row.question_id,
                    format!("{} [{}]", item.title, row_title(row)),
                ));
            }
        }
        for (question_id, title) in asked {
            let title = title.trim();
            let key = if title.is_empty() || keys.iter().any(|(_, key)| key == title) {
                format!("{title} ({question_id})").trim().to_owned()
            } else {
                title.to_owned()
            };
            keys.push((question_id.to_owned(), key));
        }
    }
    keys
}

/// `response` with its answers keyed by question title, in form order;
/// answers to questions no longer on the form come last, by question id.
fn view(mut response: FormResponse, titles: &[(String, String)]) -> ResponseView {
    let mut answers = Map::new();
    for (question_id, key) in titles {
        if let Some(answer) = response.answers.remove(question_id) {
            answers.insert(key.clone(), Value::String(answer.text()));
        }
    }
    for (question_id, answer) in response.answers {
        answers.insert(question_id, Value::String(answer.text()));
    }
    ResponseView {
        response_id: response.response_id,
        submitted_at: response.last_submitted_time,
        respondent_email: response.respondent_email,
        total_score: response.total_score,
        answers,
    }
}
