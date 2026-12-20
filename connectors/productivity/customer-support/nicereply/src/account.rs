// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getAccount`: the account's surveys with their questions, its rating
//! thresholds, agents (feedback objects), groups, users, tags and
//! integrations.

use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Api, list, pick};

/// A part of the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Part {
    Surveys,
    RatingValues,
    Agents,
    Groups,
    Users,
    Tags,
    Integrations,
}

/// Every part, in the order they are read.
const ALL: [Part; 7] = [
    Part::Surveys,
    Part::RatingValues,
    Part::Agents,
    Part::Groups,
    Part::Users,
    Part::Tags,
    Part::Integrations,
];

/// `getAccount` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Get {
    include: Option<Vec<Part>>,
}

/// `getAccount`: each part `include` names (all when left out); a refused
/// part is under `errors`, a list cut at 1,000 items is named in
/// `truncated`.
pub(crate) fn get(api: &mut Api<'_>, input: &Get) -> Result<ToolResponse, Failure> {
    let parts = input.include.clone().unwrap_or_else(|| ALL.to_vec());
    let mut out = Map::new();
    let mut errors = Map::new();
    let mut truncated = Vec::new();
    for part in parts {
        if part == Part::RatingValues {
            match api.try_get("/rating-values")? {
                Ok(answer) => {
                    out.insert("ratingValues".into(), answer["data"].clone());
                }
                Err(refused) => {
                    errors.insert("ratingValues".into(), Value::from(refused.0));
                }
            }
            continue;
        }
        let (name, path, shape): (&str, &str, fn(&Value) -> Value) = match part {
            Part::Agents => ("agents", "/feedback-objects", agent),
            Part::Groups => ("groups", "/feedback-object-groups", group),
            Part::Users => ("users", "/users", user),
            Part::Tags => ("tags", "/tags", tag),
            Part::Integrations => ("integrations", "/integrations", integration),
            Part::Surveys | Part::RatingValues => ("surveys", "/surveys", Value::clone),
        };
        let (items, more) = match api.all(path)? {
            Ok(found) => found,
            Err(refused) => {
                errors.insert(name.into(), Value::from(refused.0));
                continue;
            }
        };
        if more {
            truncated.push(Value::from(name));
        }
        let shaped: Vec<Value> = if part == Part::Surveys {
            let questions = match api.all("/questions")? {
                Ok((questions, _)) => questions,
                Err(refused) => {
                    errors.insert("questions".into(), Value::from(refused.0));
                    Vec::new()
                }
            };
            items.iter().map(|item| survey(item, &questions)).collect()
        } else {
            items.iter().map(shape).collect()
        };
        out.insert(name.into(), Value::Array(shaped));
    }
    if !truncated.is_empty() {
        out.insert("truncated".into(), Value::Array(truncated));
    }
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&out)
}

/// A survey with its questions in order: each one's text, type and scale,
/// and whether it is required and still active.
fn survey(survey: &Value, questions: &[Value]) -> Value {
    let mut out = pick(
        survey,
        &[
            "id",
            "name",
            "distribution",
            "integration_id",
            "ticket_link",
            "created_at",
        ],
    );
    out.insert("archived".into(), survey["is_archived"].clone());
    let mut asked: Vec<&Value> = list(survey.get("questions")).iter().collect();
    asked.sort_by_key(|asked| asked["position"].as_i64());
    let asked: Vec<Value> = asked
        .iter()
        .map(|asked| {
            let question = questions
                .iter()
                .find(|question| question["id"] == asked["question_id"]);
            let field = |name: &str| question.map_or(Value::Null, |question| question[name].clone());
            json!({
                "id": asked["question_id"],
                "question": field("question"),
                "type": field("type"),
                "scale": question.map_or(Value::Null, |question| question["scale"]["scale"].clone()),
                "position": asked["position"],
                "required": asked["is_required"],
                "active": asked["is_active"],
                "main": asked["is_main"],
            })
        })
        .collect();
    out.insert("questions".into(), Value::Array(asked));
    Value::Object(out)
}

/// An agent (a feedback object: a person, team or thing customers rate).
pub(crate) fn agent(agent: &Value) -> Value {
    let mut out = pick(
        agent,
        &["id", "type", "username", "full_name", "email", "created_at"],
    );
    out.insert("archived".into(), agent["is_archived"].clone());
    let groups: Vec<Value> = list(agent.get("feedback_object_groups"))
        .iter()
        .map(|group| group["name"].clone())
        .collect();
    out.insert("groups".into(), Value::Array(groups));
    let names: Vec<Value> = list(agent.get("integration_usernames"))
        .iter()
        .map(|name| json!({ "type": name["type"], "username": name["username"] }))
        .collect();
    out.insert("integrationUsernames".into(), Value::Array(names));
    Value::Object(out)
}

/// A group of agents.
fn group(group: &Value) -> Value {
    json!({
        "id": group["id"],
        "name": group["name"],
        "agentIds": group["feedback_object_ids"],
    })
}

/// A Nicereply user (someone who signs in to Nicereply).
fn user(user: &Value) -> Value {
    Value::Object(pick(user, &["id", "full_name", "email", "role"]))
}

/// A response tag.
fn tag(tag: &Value) -> Value {
    Value::Object(pick(tag, &["id", "name"]))
}

/// An integration (the help desk or platform surveys come from).
fn integration(integration: &Value) -> Value {
    Value::Object(pick(integration, &["id", "name", "type"]))
}
