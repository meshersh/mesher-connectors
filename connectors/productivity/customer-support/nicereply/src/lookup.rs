// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What turns Nicereply's ids into answers agents can read: the account's
//! questions (their text and scale), its rating thresholds (which scores
//! are positive, neutral or negative) and its agents (feedback objects);
//! responses shaped with them; and names resolved to ids.

use mesher_connectors_kit::Failure;
use serde_json::{Value, json};

use crate::{Api, fold, is_uuid, list, tool_error};

/// The most choices a "no such name" error lists.
const MAX_CHOICES: usize = 50;

/// The account's questions, rating thresholds and agents.
pub(crate) struct Lookup {
    questions: Vec<Value>,
    thresholds: Value,
    pub(crate) agents: Vec<Value>,
    surveys: Option<Vec<Value>>,
}

impl Lookup {
    /// Reads the questions, the rating thresholds and the agents.
    ///
    /// # Errors
    ///
    /// As [`Api::get`].
    pub(crate) fn load(api: &mut Api<'_>) -> Result<Self, Failure> {
        let questions = api.all("/questions")??.0;
        let thresholds = api.get("/rating-values")?["data"].clone();
        let agents = api.all("/feedback-objects")??.0;
        Ok(Self {
            questions,
            thresholds,
            agents,
            surveys: None,
        })
    }

    /// The account's surveys, read once.
    ///
    /// # Errors
    ///
    /// As [`Api::get`].
    pub(crate) fn surveys(&mut self, api: &mut Api<'_>) -> Result<&[Value], Failure> {
        if self.surveys.is_none() {
            self.surveys = Some(api.all("/surveys")??.0);
        }
        Ok(self.surveys.as_deref().unwrap_or_default())
    }

    /// The question with id `id`.
    pub(crate) fn question(&self, id: &Value) -> Option<&Value> {
        self.questions.iter().find(|question| question["id"] == *id)
    }

    /// The name of the agent with id `id`, or null.
    pub(crate) fn agent_name(&self, id: &Value) -> Value {
        self.agents
            .iter()
            .find(|agent| agent["id"] == *id)
            .map_or(Value::Null, |agent| agent["full_name"].clone())
    }

    /// Whether `score` on `scale` is `positive`, `neutral` or `negative`
    /// by the account's thresholds (at or above `positive`, else at or
    /// above `neutral`); `None` for a scale with none.
    pub(crate) fn sentiment(&self, scale: &str, score: i64) -> Option<&'static str> {
        let levels = &self.thresholds[scale];
        let positive = levels["positive"].as_i64()?;
        Some(if score >= positive {
            "positive"
        } else if levels["neutral"]
            .as_i64()
            .is_some_and(|neutral| score >= neutral)
        {
            "neutral"
        } else {
            "negative"
        })
    }

    /// An answer with its question's text and scale, its score or text,
    /// and the score's sentiment.
    pub(crate) fn answer(&self, answer: &Value) -> Value {
        let question = self.question(&answer["question_id"]);
        let scale = question.and_then(|question| question["scale"]["scale"].as_str());
        let score = answer["scale"]["value"].as_i64();
        let text = answer["open_ended"]["value"]
            .as_str()
            .or_else(|| answer["scale"]["value"].as_str());
        let sentiment = scale
            .zip(score)
            .and_then(|(scale, score)| self.sentiment(scale, score));
        json!({
            "id": answer["id"],
            "questionId": answer["question_id"],
            "question": question.map_or(Value::Null, |question| question["question"].clone()),
            "type": answer["question_type"],
            "scale": scale,
            "score": score,
            "text": text,
            "sentiment": sentiment,
        })
    }

    /// A response as tools answer it: who rated whom, the main score (the
    /// first scale answer) with its scale and sentiment, the first comment,
    /// every answer and the tag names.
    pub(crate) fn response(&self, response: &Value) -> Value {
        let answers: Vec<Value> = list(response.get("answers"))
            .iter()
            .map(|answer| self.answer(answer))
            .collect();
        let main = answers.iter().find(|answer| answer["score"].is_i64());
        let field = |name: &str| main.map_or(Value::Null, |main| main[name].clone());
        let comment = answers
            .iter()
            .find_map(|answer| answer["text"].as_str())
            .map_or(Value::Null, Value::from);
        let tags: Vec<Value> = list(response.get("tags"))
            .iter()
            .map(|tag| tag["name"].clone())
            .collect();
        json!({
            "id": response["id"],
            "createdAt": response["created_at"],
            "updatedAt": response["updated_at"],
            "status": response["status"],
            "surveyId": response["survey_id"],
            "agentId": response["feedback_object_id"],
            "agent": self.agent_name(&response["feedback_object_id"]),
            "customerId": response["customer_id"],
            "from": response["from"],
            "ticketId": response["ticket_id"],
            "location": response["location"],
            "score": field("score"),
            "scale": field("scale"),
            "sentiment": field("sentiment"),
            "comment": comment,
            "answers": answers,
            "tags": tags,
        })
    }

    /// The id of the agent `name` names: an id as given, else the one agent
    /// whose full name, username or email it is.
    ///
    /// # Errors
    ///
    /// A tool error listing the agents when none or several match.
    pub(crate) fn agent_id(&self, name: &str) -> Result<String, Failure> {
        named(
            "agent",
            name,
            &self.agents,
            &["full_name", "username", "email"],
        )
    }

    /// The id of the survey `name` names: an id as given, else the one
    /// survey with that name (read from the account's surveys).
    ///
    /// # Errors
    ///
    /// A tool error listing the surveys when none or several match; else as
    /// [`Api::get`].
    pub(crate) fn survey_id(&mut self, api: &mut Api<'_>, name: &str) -> Result<String, Failure> {
        if is_uuid(name.trim()) {
            return Ok(fold(name));
        }
        named("survey", name, self.surveys(api)?, &["name"])
    }
}

/// The id of the one item of `items` (`kind`s) one of whose `fields` is
/// `name`, case ignored; `name` itself when it is an id.
///
/// # Errors
///
/// A tool error listing the items (`id (first field)`) when none match,
/// and the matches when several do.
pub(crate) fn named(
    kind: &str,
    name: &str,
    items: &[Value],
    fields: &[&str],
) -> Result<String, Failure> {
    if is_uuid(name.trim()) {
        return Ok(fold(name));
    }
    let wanted = fold(name);
    let matches: Vec<&Value> = items
        .iter()
        .filter(|item| {
            fields.iter().any(|field| {
                item[*field]
                    .as_str()
                    .is_some_and(|value| fold(value) == wanted)
            })
        })
        .collect();
    let label = |item: &&Value| {
        format!(
            "{} ({})",
            item["id"].as_str().unwrap_or_default(),
            item[fields[0]].as_str().unwrap_or_default()
        )
    };
    match matches.as_slice() {
        [one] => Ok(one["id"].as_str().unwrap_or_default().to_owned()),
        [] => {
            let choices: Vec<String> = items
                .iter()
                .take(MAX_CHOICES)
                .map(|item| label(&item))
                .collect();
            Err(tool_error(format!(
                "no {kind} is named {name:?}; the {kind}s are: {}",
                if choices.is_empty() {
                    "none".to_owned()
                } else {
                    choices.join(", ")
                }
            )))
        }
        several => {
            let choices: Vec<String> = several.iter().map(label).collect();
            Err(tool_error(format!(
                "{} {kind}s are named {name:?}: {}; give the id",
                several.len(),
                choices.join(", ")
            )))
        }
    }
}
