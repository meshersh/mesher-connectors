// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What else Zendesk QA measures: customer satisfaction (CSAT), the
//! `AutoQA` reviews and per-category ratings it generates, the
//! conversations of a customer, and quizzes with their leaderboard.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Api;
use crate::qa::{
    Budget, Id, Listing, Window, cut_note, fetch, id_text, invalid, limit_of, list_at, number,
    round, text,
};

/// `listCsat`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CsatInput {
    from_date: String,
    #[serde(default)]
    to_date: Option<String>,
    #[serde(default)]
    workspace_id: Option<Id>,
    #[serde(default)]
    limit: Option<usize>,
}

/// `listCsat`'s answer.
#[derive(Debug, Serialize)]
struct Csat {
    tickets: Vec<Value>,
    count: usize,
    summary: Value,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// The rows a list returns unless `limit` says otherwise.
const DEFAULT_ROWS: usize = 200;

/// The most rows a list returns.
const MAX_ROWS: usize = 5000;

/// `listCsat`: the CSAT answers on tickets created in the window, with
/// their average and their count by score.
pub fn list_csat(
    api: &Api,
    transport: &mut impl Transport,
    input: &CsatInput,
) -> Result<ToolResponse, Failure> {
    let limit = limit_of(input.limit, DEFAULT_ROWS, MAX_ROWS)?;
    let window = Window::new(Some(&input.from_date), input.to_date.as_deref())?;
    let mut query = window.pairs().to_vec();
    query.push((
        "workspace",
        input.workspace_id.as_ref().map(|Id(id)| id.clone()),
    ));
    let listing = Listing {
        path: "/export/csat".to_owned(),
        query,
        key: "tickets",
    };
    let found = listing.collect(api, transport, limit, &mut Budget::default())?;
    let mut by_score = BTreeMap::new();
    let mut sum = 0.0;
    let mut scored = 0_u32;
    for ticket in &found.items {
        let score = &ticket["csatScore"];
        if let Some(value) = number(score) {
            sum += value;
            scored += 1;
        }
        let key = match score {
            Value::Null => "none".to_owned(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };
        *by_score.entry(key).or_insert(0_u32) += 1;
    }
    let summary = json!({
        "responses": found.items.len(),
        "averageScore": (scored > 0).then(|| round(sum / f64::from(scored))),
        "byScore": by_score,
    });
    structured(&Csat {
        count: found.items.len(),
        tickets: found.items,
        summary,
        truncated: found.more,
        note: found.more.then(|| cut_note(limit)),
    })
}

/// What `listAutoqa` lists.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AutoqaKind {
    /// The `AutoQA` review of each conversation.
    #[default]
    Reviews,
    /// The score of each category of each review.
    Ratings,
}

/// `listAutoqa`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AutoqaInput {
    #[serde(default)]
    kind: AutoqaKind,
    from_date: String,
    #[serde(default)]
    to_date: Option<String>,
    #[serde(default)]
    workspace_id: Option<Id>,
    #[serde(default)]
    connection_id: Option<Id>,
    #[serde(default)]
    reviewee_external_id: Option<String>,
    #[serde(default)]
    latest_only: Option<bool>,
    #[serde(default)]
    rating_category_id: Option<Id>,
    #[serde(default)]
    root_cause_code: Option<String>,
    #[serde(default)]
    autoqa_category_type: Option<String>,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

/// `listAutoqa`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Autoqa {
    kind: AutoqaKind,
    rows: Vec<Value>,
    count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    by_category: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_cursor: Option<String>,
    truncated: bool,
}

/// The most rows the `AutoQA` exports give in one page.
const AUTOQA_PAGE: usize = 1000;

/// `listAutoqa`: the `AutoQA` reviews or ratings of conversations created in
/// the window; ratings come with their average by category.
pub fn list_autoqa(
    api: &Api,
    transport: &mut impl Transport,
    input: &AutoqaInput,
) -> Result<ToolResponse, Failure> {
    let limit = limit_of(input.limit, DEFAULT_ROWS, MAX_ROWS)?;
    let window = Window::new(Some(&input.from_date), input.to_date.as_deref())?;
    let ratings_only = [
        ("ratingCategoryId", input.rating_category_id.is_some()),
        ("rootCauseCode", input.root_cause_code.is_some()),
        ("autoqaCategoryType", input.autoqa_category_type.is_some()),
    ];
    if input.kind == AutoqaKind::Reviews
        && let Some((name, _)) = ratings_only.iter().find(|(_, set)| *set)
    {
        return Err(invalid(format!(
            "{name} filters ratings: set kind to \"ratings\""
        )));
    }
    let path = match input.kind {
        AutoqaKind::Reviews => "/export/autoqa/reviews",
        AutoqaKind::Ratings => "/export/autoqa/ratings",
    };
    let id = |id: &Option<Id>| id.as_ref().map(|Id(id)| id.clone());
    let mut query = window.pairs().to_vec();
    query.extend([
        ("workspaceId", id(&input.workspace_id)),
        ("connectionId", id(&input.connection_id)),
        ("revieweeExternalId", input.reviewee_external_id.clone()),
        ("latestOnly", input.latest_only.map(|on| on.to_string())),
        ("ratingCategoryId", id(&input.rating_category_id)),
        ("rootCauseCode", input.root_cause_code.clone()),
        ("autoqaCategoryType", input.autoqa_category_type.clone()),
    ]);
    let mut budget = Budget::default();
    let mut rows = Vec::new();
    let mut cursor = input.cursor.clone().filter(|cursor| !cursor.is_empty());
    let mut truncated = false;
    loop {
        if !budget.take() {
            truncated = true;
            break;
        }
        let mut page = query.clone();
        page.push(("cursor", cursor.clone()));
        let size = (limit - rows.len()).min(AUTOQA_PAGE);
        page.push(("pageSize", Some(size.to_string())));
        let body = fetch(transport, api.get(&with_query(path, page)))?;
        let read = list_at(&body, "rows")?;
        let got = read.len();
        rows.extend(read);
        cursor = Some(text(&body, "nextCursor").to_owned()).filter(|next| !next.is_empty());
        if got == 0 || cursor.is_none() {
            cursor = None;
            break;
        }
        if rows.len() >= limit {
            truncated = true;
            break;
        }
    }
    let by_category = (input.kind == AutoqaKind::Ratings).then(|| categories(&rows));
    structured(&Autoqa {
        kind: input.kind,
        count: rows.len(),
        rows,
        by_category,
        next_cursor: cursor,
        truncated,
    })
}

/// The `AutoQA` `ratings` by category: how many, how many critical, and the
/// average score of those evaluated, most ratings first.
fn categories(ratings: &[Value]) -> Vec<Value> {
    #[derive(Default)]
    struct Category {
        name: String,
        max: Value,
        ratings: u32,
        evaluated: u32,
        critical: u32,
        sum: f64,
    }
    let mut groups: BTreeMap<String, Category> = BTreeMap::new();
    for rating in ratings {
        let id = id_text(rating.get("ratingCategoryId"));
        let group = groups.entry(id).or_default();
        if group.name.is_empty() {
            let shown = text(rating, "categoryDisplayName");
            let name = if shown.is_empty() {
                text(rating, "ratingCategoryName")
            } else {
                shown
            };
            name.clone_into(&mut group.name);
            group.max = rating.get("ratingMax").cloned().unwrap_or_default();
        }
        group.ratings += 1;
        group.critical += u32::from(rating["isCritical"].as_bool() == Some(true));
        if rating["evaluated"].as_bool() != Some(false)
            && let Some(score) = number(&rating["score"])
        {
            group.evaluated += 1;
            group.sum += score;
        }
    }
    let mut out: Vec<(u32, Value)> = groups
        .into_iter()
        .map(|(id, group)| {
            let average =
                (group.evaluated > 0).then(|| round(group.sum / f64::from(group.evaluated)));
            let value = json!({
                "ratingCategoryId": id,
                "name": group.name,
                "ratings": group.ratings,
                "evaluated": group.evaluated,
                "critical": group.critical,
                "averageScore": average,
                "ratingMax": group.max,
            });
            (group.ratings, value)
        })
        .collect();
    out.sort_by_key(|(ratings, _)| Reverse(*ratings));
    out.into_iter().map(|(_, value)| value).collect()
}

/// `searchConversations`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SearchInput {
    customer_email: String,
}

/// `searchConversations`: the conversations of the customer with
/// `customerEmail`, with their links in the help desk.
pub fn search_conversations(
    api: &Api,
    transport: &mut impl Transport,
    input: &SearchInput,
) -> Result<ToolResponse, Failure> {
    let email = input.customer_email.trim();
    if !email.contains('@') {
        return Err(invalid(format!("customerEmail {email:?} is not an email")));
    }
    let body = fetch(
        transport,
        api.send(
            Method::Post,
            "/export/conversations/search",
            &json!({ "endUserEmail": email }),
        ),
    )?;
    let conversations = list_at(&body, "conversations")?;
    structured(&json!({
        "count": conversations.len(),
        "conversations": conversations,
    }))
}

/// `getQuizzes`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct QuizzesInput {
    #[serde(default)]
    quiz_id: Option<Id>,
    #[serde(default)]
    response_id: Option<Id>,
}

/// `getQuizzes`: every quiz with the leaderboard; or one quiz's overview
/// with who answered and their scores; or one answer.
pub fn get_quizzes(
    api: &Api,
    transport: &mut impl Transport,
    input: &QuizzesInput,
) -> Result<ToolResponse, Failure> {
    let mut out = Map::new();
    match (&input.quiz_id, &input.response_id) {
        (None, Some(_)) => {
            return Err(invalid("responseId needs the quizId it belongs to"));
        }
        (None, None) => {
            let quizzes = fetch(transport, api.get("/export/quizzes"))?;
            out.insert("quizzes".into(), list_at(&quizzes, "quizzes")?.into());
            let board = fetch(transport, api.get("/export/quizzes/leaderboard"))?;
            out.insert(
                "leaderboard".into(),
                list_at(&board, "leaderboardUsers")?.into(),
            );
        }
        (Some(Id(quiz)), None) => {
            let path = format!("/export/quizzes/{}", encode(quiz));
            let overview = fetch(transport, api.get(&format!("{path}/overview")))?;
            out.insert("quiz".into(), overview);
            let responses = fetch(transport, api.get(&format!("{path}/responses")))?;
            out.insert("responses".into(), list_at(&responses, "responses")?.into());
        }
        (Some(Id(quiz)), Some(Id(response))) => {
            let path = format!(
                "/export/quizzes/{}/responses/{}",
                encode(quiz),
                encode(response)
            );
            out.insert("response".into(), fetch(transport, api.get(&path))?);
        }
    }
    structured(&Value::Object(out))
}
