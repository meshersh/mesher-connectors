// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createResponse` (a rating recorded for an agent, with its comment),
//! `updateResponse` (answers, tags, agent and issue status changed in one
//! call) and `createAgent` (a feedback object customers can rate).

use mesher_connectors_kit::{Failure, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::lookup::{Lookup, named};
use crate::{Api, invalid, is_uuid, list, tool_error, uuid};

/// One answer to give: a question and its score or text.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct AnswerIn {
    question_id: String,
    score: Option<i64>,
    comment: Option<String>,
}

/// What an answer holds.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Given {
    Score(i64),
    Text(String),
}

/// An answer to send: the question's id and what it holds.
#[derive(Debug, Clone)]
struct Planned {
    question: String,
    given: Given,
}

impl Planned {
    /// The answer as `POST /responses` and `POST /answers` take it.
    fn body(&self) -> Map<String, Value> {
        let mut out = Map::new();
        out.insert("question_id".into(), Value::from(self.question.clone()));
        match &self.given {
            Given::Score(score) => out.insert("scale".into(), json!({ "value": score })),
            Given::Text(text) => out.insert("open_ended".into(), json!({ "value": text })),
        };
        out
    }

    /// The change as `POST /answers/<id>` takes it.
    fn change(&self) -> Value {
        match &self.given {
            Given::Score(score) => json!({ "scale": { "value": score }, "open_ended": null }),
            Given::Text(text) => json!({ "scale": null, "open_ended": { "value": text } }),
        }
    }
}

/// The answers given: `score` and `comment` (for the survey's main
/// questions) and `answers` (by question id), checked.
struct Answers {
    score: Option<i64>,
    comment: Option<String>,
    listed: Vec<Planned>,
}

impl Answers {
    fn check(
        score: Option<i64>,
        comment: Option<&str>,
        answers: Option<&[AnswerIn]>,
    ) -> Result<Self, Failure> {
        let comment = comment.map(str::trim).map(str::to_owned);
        if comment.as_deref() == Some("") {
            return Err(invalid("comment is blank"));
        }
        let mut listed = Vec::new();
        for (at, answer) in answers.unwrap_or_default().iter().enumerate() {
            let question = uuid(&format!("answers[{at}].questionId"), &answer.question_id)?;
            let given = match (answer.score, answer.comment.as_deref().map(str::trim)) {
                (Some(score), None) => Given::Score(score),
                (None, Some(text)) if !text.is_empty() => Given::Text(text.to_owned()),
                _ => {
                    return Err(invalid(format!(
                        "answers[{at}] needs a score or a comment (not blank), not both"
                    )));
                }
            };
            listed.push(Planned { question, given });
        }
        Ok(Self {
            score,
            comment,
            listed,
        })
    }

    fn is_empty(&self) -> bool {
        self.score.is_none() && self.comment.is_none() && self.listed.is_empty()
    }

    /// Every answer to send: `score` to the survey's main scale question
    /// and `comment` to its first open question (read from the survey,
    /// only when given), then `answers`.
    ///
    /// # Errors
    ///
    /// A tool error when the survey has no such question; else as
    /// [`Api::get`].
    fn plan(
        &self,
        api: &mut Api<'_>,
        lookup: &Lookup,
        survey: &str,
    ) -> Result<Vec<Planned>, Failure> {
        let mut planned = Vec::new();
        if self.score.is_some() || self.comment.is_some() {
            let answer = api.get(&format!("/surveys/{survey}"))?;
            let mut asked: Vec<&Value> = list(answer["data"].get("questions"))
                .iter()
                .filter(|asked| asked["is_active"] != false)
                .collect();
            asked.sort_by_key(|asked| (asked["is_main"] != true, asked["position"].as_i64()));
            let of_type = |kind: &str| {
                asked
                    .iter()
                    .find(|asked| {
                        lookup
                            .question(&asked["question_id"])
                            .is_some_and(|question| question["type"] == kind)
                    })
                    .and_then(|asked| asked["question_id"].as_str())
                    .map(str::to_owned)
                    .ok_or_else(|| {
                        tool_error(format!(
                            "survey {survey} has no active {kind} question: give answers with \
                             questionId (getAccount lists each survey's questions)"
                        ))
                    })
            };
            if let Some(score) = self.score {
                planned.push(Planned {
                    question: of_type("SCALE")?,
                    given: Given::Score(score),
                });
            }
            if let Some(text) = &self.comment {
                planned.push(Planned {
                    question: of_type("OPEN_ENDED")?,
                    given: Given::Text(text.clone()),
                });
            }
        }
        planned.extend(self.listed.iter().cloned());
        Ok(planned)
    }
}

/// An optional id, checked.
fn optional_id(field: &str, value: Option<&str>) -> Result<Option<String>, Failure> {
    value.map(|value| uuid(field, value)).transpose()
}

/// `createResponse` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Create {
    survey: String,
    agent: String,
    score: Option<i64>,
    comment: Option<String>,
    answers: Option<Vec<AnswerIn>>,
    customer_id: Option<String>,
    ticket_id: Option<String>,
    from: Option<String>,
    ip_address: Option<String>,
}

/// `createResponse`: a response for `agent` in `survey`, with the score
/// and comment (or listed answers) given.
pub(crate) fn create(api: &mut Api<'_>, input: &Create) -> Result<ToolResponse, Failure> {
    let answers = Answers::check(
        input.score,
        input.comment.as_deref(),
        input.answers.as_deref(),
    )?;
    if answers.is_empty() {
        return Err(invalid("give a score, a comment or answers"));
    }
    let customer = optional_id("customerId", input.customer_id.as_deref())?;
    let mut lookup = Lookup::load(api)?;
    let survey = lookup.survey_id(api, &input.survey)?;
    let agent = lookup.agent_id(&input.agent)?;
    let planned = answers.plan(api, &lookup, &survey)?;
    let body = json!({
        "survey_id": survey,
        "feedback_object_id": agent,
        "customer_id": customer,
        "ticket_id": input.ticket_id,
        "from": input.from,
        "ip_address": input.ip_address,
        "answers": planned.iter().map(Planned::body).collect::<Vec<_>>(),
    });
    let created = api.write(Method::Post, "/responses", Some(&body), &[])?;
    structured(&json!({ "response": lookup.response(&created["data"]) }))
}

/// What to do with the issue a response raised.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Issue {
    Resolve,
    Ignore,
}

/// `updateResponse` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Update {
    id: String,
    score: Option<i64>,
    comment: Option<String>,
    answers: Option<Vec<AnswerIn>>,
    add_tags: Option<Vec<String>>,
    remove_tags: Option<Vec<String>>,
    issue: Option<Issue>,
    agent: Option<String>,
}

/// Tag names or ids, trimmed.
fn tags_of(field: &str, tags: Option<&[String]>) -> Result<Vec<String>, Failure> {
    tags.unwrap_or_default()
        .iter()
        .map(|tag| {
            let tag = tag.trim();
            if tag.is_empty() {
                Err(invalid(format!("{field} holds a blank tag")))
            } else {
                Ok(tag.to_owned())
            }
        })
        .collect()
}

/// `updateResponse`: moves the response to `agent`, saves the answers
/// (changing the one a question has, else adding it), adds tags (making
/// the ones no tag is named yet) and removes tags, settles the issue, then
/// reads the response back.
pub(crate) fn update(api: &mut Api<'_>, input: &Update) -> Result<ToolResponse, Failure> {
    let id = uuid("id", &input.id)?;
    let answers = Answers::check(
        input.score,
        input.comment.as_deref(),
        input.answers.as_deref(),
    )?;
    let add = tags_of("addTags", input.add_tags.as_deref())?;
    let remove = tags_of("removeTags", input.remove_tags.as_deref())?;
    if answers.is_empty()
        && add.is_empty()
        && remove.is_empty()
        && input.issue.is_none()
        && input.agent.is_none()
    {
        return Err(invalid(
            "nothing to change: give score, comment, answers, addTags, removeTags, issue or agent",
        ));
    }
    let response = api.get(&format!("/responses/{id}"))?["data"].clone();
    let lookup = Lookup::load(api)?;
    let agent = input
        .agent
        .as_deref()
        .map(|agent| lookup.agent_id(agent))
        .transpose()?;
    let survey = response["survey_id"].as_str().unwrap_or_default();
    let planned = answers.plan(api, &lookup, survey)?;
    let known = if add.iter().chain(&remove).any(|tag| !is_uuid(tag)) {
        api.all("/tags")??.0
    } else {
        Vec::new()
    };
    let removing = remove
        .iter()
        .map(|tag| named("tag", tag, &known, &["name"]).map(|id| (id, tag.clone())))
        .collect::<Result<Vec<_>, _>>()?;
    let adding: Vec<(Option<String>, String)> = add
        .iter()
        .map(|tag| (named("tag", tag, &known, &["name"]).ok(), tag.clone()))
        .collect();
    let on: Vec<&str> = list(response.get("tags"))
        .iter()
        .filter_map(|tag| tag["id"].as_str())
        .collect();
    let mut done = Vec::new();
    if let Some(agent) = agent {
        let body = json!({ "feedback_object_id": agent });
        let path = format!("/responses/{id}/feedback-object");
        api.write(Method::Put, &path, Some(&body), &done)?;
        let name = lookup.agent_name(&Value::from(agent.clone()));
        done.push(format!(
            "moved to agent {}",
            name.as_str().unwrap_or(agent.as_str())
        ));
    }
    for answer in &planned {
        let existing = list(response.get("answers"))
            .iter()
            .find(|given| given["question_id"].as_str() == Some(&answer.question))
            .and_then(|given| given["id"].as_str());
        if let Some(existing) = existing {
            let path = format!("/answers/{existing}");
            api.write(Method::Post, &path, Some(&answer.change()), &done)?;
        } else {
            let mut body = Map::new();
            body.insert("response_id".into(), Value::from(id.clone()));
            body.extend(answer.body());
            api.write(Method::Post, "/answers", Some(&Value::Object(body)), &done)?;
        }
        done.push(format!("answer to question {} saved", answer.question));
    }
    tag_writes(api, &id, adding, removing, &on, &mut done)?;
    if let Some(issue) = input.issue {
        let (action, word) = match issue {
            Issue::Resolve => ("resolve", "resolved"),
            Issue::Ignore => ("ignore", "ignored"),
        };
        let path = format!("/responses/{id}/issue-status/{action}");
        api.write(Method::Post, &path, None, &done)?;
        done.push(format!("issue {word}"));
    }
    read_back(api, &lookup, &id, input.issue.is_some(), &done)
}

/// Adds the tags `adding` (making the ones with no id), then removes the
/// tags `removing`, skipping what the response (holding the tags `on`)
/// already is.
fn tag_writes(
    api: &mut Api<'_>,
    id: &str,
    adding: Vec<(Option<String>, String)>,
    removing: Vec<(String, String)>,
    on: &[&str],
    done: &mut Vec<String>,
) -> Result<(), Failure> {
    for (tag, name) in adding {
        let tag = if let Some(tag) = tag {
            tag
        } else {
            let body = json!({ "name": name });
            let made = api.write(Method::Post, "/tags", Some(&body), done)?;
            done.push(format!("tag {name:?} created"));
            made["data"]["id"].as_str().unwrap_or_default().to_owned()
        };
        if on.contains(&tag.as_str()) {
            continue;
        }
        api.write(
            Method::Post,
            &format!("/responses/{id}/tags/{tag}"),
            None,
            done,
        )?;
        done.push(format!("tag {name:?} added"));
    }
    for (tag, name) in removing {
        if !on.contains(&tag.as_str()) {
            continue;
        }
        let path = format!("/responses/{id}/tags/{tag}");
        api.write(Method::Delete, &path, None, done)?;
        done.push(format!("tag {name:?} removed"));
    }
    Ok(())
}

/// The response after `done`, and its issue status when it changed; a
/// refused read is under `errors` (the writes happened).
fn read_back(
    api: &mut Api<'_>,
    lookup: &Lookup,
    id: &str,
    issue: bool,
    done: &[String],
) -> Result<ToolResponse, Failure> {
    let mut out = Map::new();
    out.insert("done".into(), json!(done));
    let mut errors = Map::new();
    match api.try_get(&format!("/responses/{id}"))? {
        Ok(answer) => {
            out.insert("response".into(), lookup.response(&answer["data"]));
        }
        Err(refused) => {
            errors.insert("response".into(), Value::from(refused.0));
        }
    }
    if issue {
        match api.try_get(&format!("/responses/{id}/issue-status"))? {
            Ok(answer) => {
                out.insert("issueStatus".into(), answer["data"]["issue_status"].clone());
            }
            Err(refused) => {
                errors.insert("issueStatus".into(), Value::from(refused.0));
            }
        }
    }
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Object(errors));
    }
    structured(&out)
}

/// `createAgent` input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CreateAgent {
    full_name: String,
    username: Option<String>,
    email: Option<String>,
}

/// `name` as a username: lowercase ASCII letters and digits, anything
/// else one hyphen (`Jamie Hill` as `jamie-hill`).
fn slug(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_owned()
}

/// `createAgent`: a feedback object (an agent, team or thing customers
/// rate), its username made from the name when left out.
pub(crate) fn create_agent(
    api: &mut Api<'_>,
    input: &CreateAgent,
) -> Result<ToolResponse, Failure> {
    let full_name = input.full_name.trim();
    if full_name.is_empty() {
        return Err(invalid("fullName is blank"));
    }
    let username = input
        .username
        .as_deref()
        .map_or_else(|| slug(full_name), |username| username.trim().to_owned());
    if username.is_empty() {
        return Err(invalid(
            "give a username: fullName has no letters or digits to make one from",
        ));
    }
    let email = input.email.as_deref().map(str::trim);
    if let Some(email) = email
        && !email.contains('@')
    {
        return Err(invalid(format!("email {email:?} is not an email address")));
    }
    let body = json!({ "full_name": full_name, "username": username, "email": email });
    let made = api.write(Method::Post, "/feedback-objects", Some(&body), &[])?;
    structured(&json!({ "agent": crate::account::agent(&made["data"]) }))
}
