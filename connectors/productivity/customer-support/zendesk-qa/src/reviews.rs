// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Manual reviews and what comes of them: reviews found by agent, reviewer,
//! scorecard or score; the IQS (the average review score) and pass rate by
//! agent, reviewer, scorecard or workspace; disputes; and calibration
//! sessions, where several reviewers score the same conversations.
//!
//! Reviews come from each workspace's export, which names the reviewee and
//! the scorecard (the account's export does not), so a call without a
//! workspace lists the workspaces first and reads each.

use std::collections::BTreeMap;

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::Api;
use crate::qa::{
    Budget, Collected, Id, Listing, Window, cut_note, id_text, items, limit_of, number, pick,
    round, scope, text,
};

/// Who or what reviews must match: each set filter, ignoring case.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Filters {
    /// The agent reviewed: an email or a name.
    #[serde(default)]
    reviewee: Option<String>,
    /// The reviewer: an email or a name.
    #[serde(default)]
    reviewer: Option<String>,
    /// The scorecard: an id or a name.
    #[serde(default)]
    scorecard: Option<String>,
    /// Only passed (or failed) reviews.
    #[serde(default)]
    passed: Option<bool>,
    /// The lowest score.
    #[serde(default)]
    min_score: Option<f64>,
    /// The highest score.
    #[serde(default)]
    max_score: Option<f64>,
}

impl Filters {
    /// Whether any filter is set.
    fn any(&self) -> bool {
        self.reviewee.is_some()
            || self.reviewer.is_some()
            || self.scorecard.is_some()
            || self.passed.is_some()
            || self.min_score.is_some()
            || self.max_score.is_some()
    }

    /// Whether the flattened `review` matches every filter.
    fn matches(&self, review: &Value) -> bool {
        let person = |key: &str, wanted: &Option<String>| {
            wanted.as_deref().is_none_or(|wanted| {
                let who = &review[key];
                text(who, "email").eq_ignore_ascii_case(wanted.trim())
                    || text(who, "name").eq_ignore_ascii_case(wanted.trim())
            })
        };
        let scorecard = self.scorecard.as_deref().is_none_or(|wanted| {
            let card = &review["scorecard"];
            id_text(card.get("id")) == wanted.trim()
                || text(card, "name").eq_ignore_ascii_case(wanted.trim())
        });
        let passed = self
            .passed
            .is_none_or(|wanted| review["passed"].as_bool() == Some(wanted));
        let score = number(&review["score"]);
        let min = self
            .min_score
            .is_none_or(|min| score.is_some_and(|score| score >= min));
        let max = self
            .max_score
            .is_none_or(|max| score.is_some_and(|score| score <= max));
        person("reviewee", &self.reviewee)
            && person("reviewer", &self.reviewer)
            && scorecard
            && passed
            && min
            && max
    }
}

/// `listReviews`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReviewsInput {
    from_date: String,
    #[serde(default)]
    to_date: Option<String>,
    #[serde(default)]
    workspace_id: Option<Id>,
    #[serde(default)]
    reviewee: Option<String>,
    #[serde(default)]
    reviewer: Option<String>,
    #[serde(default)]
    scorecard: Option<String>,
    #[serde(default)]
    passed: Option<bool>,
    #[serde(default)]
    min_score: Option<f64>,
    #[serde(default)]
    max_score: Option<f64>,
    #[serde(default)]
    include_comments: bool,
    #[serde(default)]
    limit: Option<usize>,
}

/// `listReviews`'s answer.
#[derive(Debug, Serialize)]
struct ReviewList {
    reviews: Vec<Value>,
    count: usize,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// The reviews a list returns unless `limit` says otherwise.
const DEFAULT_REVIEWS: usize = 100;

/// The most reviews a list returns.
const MAX_REVIEWS: usize = 2000;

/// `listReviews`: reviews updated in the window, newest export order, each
/// with its conversation, matching the filters.
pub fn list_reviews(
    api: &Api,
    transport: &mut impl Transport,
    input: &ReviewsInput,
) -> Result<ToolResponse, Failure> {
    let limit = limit_of(input.limit, DEFAULT_REVIEWS, MAX_REVIEWS)?;
    let window = Window::new(Some(&input.from_date), input.to_date.as_deref())?;
    let filters = Filters {
        reviewee: input.reviewee.clone(),
        reviewer: input.reviewer.clone(),
        scorecard: input.scorecard.clone(),
        passed: input.passed,
        min_score: input.min_score,
        max_score: input.max_score,
    };
    let mut budget = Budget::default();
    // Every conversation holds a review: unfiltered, `limit` conversations
    // are enough.
    let read = if filters.any() { usize::MAX } else { limit };
    let mut found = collect_reviews(
        api,
        transport,
        input.workspace_id.as_ref(),
        &window,
        read,
        input.include_comments,
        &mut budget,
    )?;
    found.items.retain(|review| filters.matches(review));
    if found.items.len() > limit {
        found.items.truncate(limit);
        found.more = true;
    }
    structured(&ReviewList {
        count: found.items.len(),
        reviews: found.items,
        truncated: found.more,
        note: found.more.then(|| cut_note(limit)),
    })
}

/// The reviews of the workspace `id` names (or every workspace) in
/// `window`, flattened, from at most `limit` conversations per workspace.
fn collect_reviews(
    api: &Api,
    transport: &mut impl Transport,
    id: Option<&Id>,
    window: &Window,
    limit: usize,
    comments: bool,
    budget: &mut Budget,
) -> Result<Collected, Failure> {
    let mut found = Collected::default();
    for workspace in scope(api, transport, id, budget)? {
        let listing = Listing {
            path: format!("/export/workspace/{}/reviews", encode(&workspace.id)),
            query: window.pairs().to_vec(),
            key: "conversations",
        };
        let page = listing.collect(api, transport, limit, budget)?;
        found.more |= page.more;
        for conversation in &page.items {
            found.items.extend(flatten(conversation, comments));
        }
    }
    Ok(found)
}

/// The reviews of an exported `conversation`, each with the conversation.
fn flatten(conversation: &Value, comments: bool) -> Vec<Value> {
    let mut about = pick(
        conversation,
        &[
            "externalId",
            "externalUrl",
            "url",
            "sourceType",
            "workspaceId",
            "workspaceName",
        ],
    );
    if let Some(created) = iso(conversation, "createdAtISO", "createdAt") {
        about["createdAt"] = created;
    }
    if comments && let Some(list) = conversation.get("comments") {
        about["comments"] = list.clone();
    }
    let reviews = items(conversation, "reviews");
    reviews
        .iter()
        .map(|review| {
            let mut out = pick(
                review,
                &[
                    "id",
                    "score",
                    "passed",
                    "points",
                    "scoringMode",
                    "received",
                    "reviewer",
                    "reviewee",
                    "scorecard",
                ],
            );
            if let Some(created) = iso(review, "createdISO", "created") {
                out["created"] = created;
            }
            if let Some(updated) = iso(review, "updatedISO", "updated") {
                out["updated"] = updated;
            }
            out["conversation"] = about.clone();
            out
        })
        .collect()
}

/// The ISO 8601 timestamp at `key`, else the legacy one at `legacy`.
fn iso(value: &Value, key: &str, legacy: &str) -> Option<Value> {
    value
        .get(key)
        .or_else(|| value.get(legacy))
        .filter(|found| !found.is_null())
        .cloned()
}

/// What `reviewStats` groups by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupBy {
    /// The agent reviewed.
    #[default]
    Reviewee,
    /// Who reviewed.
    Reviewer,
    /// The scorecard.
    Scorecard,
    /// The workspace.
    Workspace,
}

/// `reviewStats`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StatsInput {
    from_date: String,
    #[serde(default)]
    to_date: Option<String>,
    #[serde(default)]
    workspace_id: Option<Id>,
    #[serde(default)]
    group_by: GroupBy,
    #[serde(default)]
    reviewee: Option<String>,
    #[serde(default)]
    reviewer: Option<String>,
    #[serde(default)]
    scorecard: Option<String>,
}

/// The counts of one group, or of every review.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Tally {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    reviews: usize,
    scored: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    iqs: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pass_rate: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    lowest: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    highest: Option<f64>,
    #[serde(skip)]
    sum: f64,
    #[serde(skip)]
    judged: usize,
    #[serde(skip)]
    passes: usize,
}

impl Tally {
    /// Counts `review` in.
    fn add(&mut self, review: &Value) {
        self.reviews += 1;
        if let Some(score) = number(&review["score"]) {
            self.scored += 1;
            self.sum += score;
            self.lowest = Some(self.lowest.map_or(score, |low| low.min(score)));
            self.highest = Some(self.highest.map_or(score, |high| high.max(score)));
        }
        if let Some(passed) = review["passed"].as_bool() {
            self.judged += 1;
            self.passes += usize::from(passed);
        }
    }

    /// Fills the averages in.
    #[expect(
        clippy::cast_precision_loss,
        reason = "review counts are far below 2^52"
    )]
    fn finish(mut self) -> Self {
        if self.scored > 0 {
            self.iqs = Some(round(self.sum / self.scored as f64));
        }
        if self.judged > 0 {
            self.pass_rate = Some(round(self.passes as f64 * 100.0 / self.judged as f64));
        }
        self
    }
}

/// `reviewStats`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Stats {
    from_date: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    to_date: Option<String>,
    group_by: GroupBy,
    overall: Tally,
    groups: Vec<Tally>,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// `reviewStats`: the IQS (average score), pass rate and score range of
/// the reviews in the window, overall and by agent, reviewer, scorecard
/// or workspace, best IQS first.
pub fn review_stats(
    api: &Api,
    transport: &mut impl Transport,
    input: &StatsInput,
) -> Result<ToolResponse, Failure> {
    let window = Window::new(Some(&input.from_date), input.to_date.as_deref())?;
    let filters = Filters {
        reviewee: input.reviewee.clone(),
        reviewer: input.reviewer.clone(),
        scorecard: input.scorecard.clone(),
        ..Filters::default()
    };
    let mut budget = Budget::default();
    let found = collect_reviews(
        api,
        transport,
        input.workspace_id.as_ref(),
        &window,
        usize::MAX,
        false,
        &mut budget,
    )?;
    let mut overall = Tally::default();
    let mut groups: BTreeMap<String, Tally> = BTreeMap::new();
    for review in found.items.iter().filter(|review| filters.matches(review)) {
        overall.add(review);
        let (id, name) = group_of(review, input.group_by);
        let group = groups.entry(id.clone()).or_insert_with(|| Tally {
            id: Some(id),
            name: Some(name),
            ..Tally::default()
        });
        group.add(review);
    }
    let mut groups: Vec<Tally> = groups.into_values().map(Tally::finish).collect();
    groups.sort_by(|a, b| {
        b.iqs
            .unwrap_or(f64::NEG_INFINITY)
            .total_cmp(&a.iqs.unwrap_or(f64::NEG_INFINITY))
            .then(b.reviews.cmp(&a.reviews))
    });
    structured(&Stats {
        from_date: window.from.unwrap_or_default(),
        to_date: window.to,
        group_by: input.group_by,
        overall: overall.finish(),
        groups,
        truncated: found.more,
        note: found.more.then(|| {
            "only part of the window was read (60 requests per call): narrow the dates or \
             name a workspace"
                .to_owned()
        }),
    })
}

/// The id and name of the group `review` falls in.
fn group_of(review: &Value, by: GroupBy) -> (String, String) {
    let (id, name) = match by {
        GroupBy::Reviewee | GroupBy::Reviewer => {
            let who = if by == GroupBy::Reviewee {
                &review["reviewee"]
            } else {
                &review["reviewer"]
            };
            let email = text(who, "email");
            let name = text(who, "name");
            (
                if email.is_empty() { name } else { email }.to_owned(),
                name.to_owned(),
            )
        }
        GroupBy::Scorecard => {
            let card = &review["scorecard"];
            (id_text(card.get("id")), text(card, "name").to_owned())
        }
        GroupBy::Workspace => {
            let about = &review["conversation"];
            (
                id_text(about.get("workspaceId")),
                text(about, "workspaceName").to_owned(),
            )
        }
    };
    if id.is_empty() {
        ("none".to_owned(), "(none)".to_owned())
    } else {
        (id, name)
    }
}

/// `listDisputes`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DisputesInput {
    #[serde(default)]
    workspace_id: Option<Id>,
    #[serde(default)]
    from_date: Option<String>,
    #[serde(default)]
    to_date: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

/// `listDisputes`'s answer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DisputeList {
    disputes: Vec<Value>,
    count: usize,
    by_status: Map<String, Value>,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// `listDisputes`: the disputes of a workspace (or every workspace), with
/// their counts by status.
pub fn list_disputes(
    api: &Api,
    transport: &mut impl Transport,
    input: &DisputesInput,
) -> Result<ToolResponse, Failure> {
    let limit = limit_of(input.limit, DEFAULT_REVIEWS, MAX_REVIEWS)?;
    let window = Window::new(input.from_date.as_deref(), input.to_date.as_deref())?;
    let status = input.status.as_deref().map(str::trim);
    let read = if status.is_some() { usize::MAX } else { limit };
    let mut budget = Budget::default();
    let mut found = Collected::default();
    for workspace in scope(api, transport, input.workspace_id.as_ref(), &mut budget)? {
        let listing = Listing {
            path: format!("/export/workspace/{}/disputes", encode(&workspace.id)),
            query: window.pairs().to_vec(),
            key: "disputes",
        };
        let page = listing.collect(api, transport, read, &mut budget)?;
        found.more |= page.more;
        for dispute in &page.items {
            let mut out = pick(
                dispute,
                &[
                    "disputeId",
                    "status",
                    "type",
                    "reviewId",
                    "conversationId",
                    "score",
                    "passed",
                    "points",
                    "scoringMode",
                    "createdAt",
                    "createdBy",
                    "connectionId",
                ],
            );
            let id = id_text(dispute.get("workspace"));
            out["workspaceId"] = json!(if id.is_empty() { &workspace.id } else { &id });
            if let Some(name) = &workspace.name {
                out["workspaceName"] = json!(name);
            }
            found.items.push(out);
        }
    }
    if let Some(status) = status {
        found
            .items
            .retain(|dispute| text(dispute, "status").eq_ignore_ascii_case(status));
    }
    if found.items.len() > limit {
        found.items.truncate(limit);
        found.more = true;
    }
    let mut by_status = Map::new();
    for dispute in &found.items {
        let status = text(dispute, "status");
        let count = by_status.get(status).and_then(Value::as_u64).unwrap_or(0);
        by_status.insert(status.to_owned(), json!(count + 1));
    }
    structured(&DisputeList {
        count: found.items.len(),
        disputes: found.items,
        by_status,
        truncated: found.more,
        note: found.more.then(|| cut_note(limit)),
    })
}

/// `listCalibrationSessions`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CalibrationInput {
    from_date: String,
    #[serde(default)]
    to_date: Option<String>,
    #[serde(default)]
    workspace_id: Option<Id>,
    #[serde(default)]
    limit: Option<usize>,
}

/// `listCalibrationSessions`'s answer.
#[derive(Debug, Serialize)]
struct SessionList {
    sessions: Vec<Value>,
    count: usize,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

/// The sessions a list returns unless `limit` says otherwise.
const DEFAULT_SESSIONS: usize = 20;

/// The most sessions a list returns.
const MAX_SESSIONS: usize = 200;

/// `listCalibrationSessions`: the calibration sessions created in the
/// window, each conversation with its reviews and how far their scores
/// spread.
pub fn list_calibration_sessions(
    api: &Api,
    transport: &mut impl Transport,
    input: &CalibrationInput,
) -> Result<ToolResponse, Failure> {
    let limit = limit_of(input.limit, DEFAULT_SESSIONS, MAX_SESSIONS)?;
    let window = Window::new(Some(&input.from_date), input.to_date.as_deref())?;
    let mut budget = Budget::default();
    let mut found = Collected::default();
    for workspace in scope(api, transport, input.workspace_id.as_ref(), &mut budget)? {
        let left = limit.saturating_sub(found.items.len());
        if left == 0 {
            found.more = true;
            break;
        }
        let listing = Listing {
            path: format!(
                "/export/workspace/{}/calibration-sessions",
                encode(&workspace.id)
            ),
            query: window.pairs().to_vec(),
            key: "calibrationSessions",
        };
        let page = listing.collect(api, transport, left, &mut budget)?;
        found.more |= page.more;
        for session in &page.items {
            let mut out = pick(
                session,
                &[
                    "id",
                    "title",
                    "createdAt",
                    "createdBy",
                    "dueAt",
                    "updatedAt",
                ],
            );
            out["workspaceId"] = json!(workspace.id);
            if let Some(name) = &workspace.name {
                out["workspaceName"] = json!(name);
            }
            out["conversations"] = items(session, "conversations").iter().map(spread).collect();
            found.items.push(out);
        }
    }
    structured(&SessionList {
        count: found.items.len(),
        sessions: found.items,
        truncated: found.more,
        note: found.more.then(|| cut_note(limit)),
    })
}

/// A calibration `conversation` with its reviews and their score spread.
fn spread(conversation: &Value) -> Value {
    let mut out = pick(
        conversation,
        &["externalId", "createdAt", "createdBy", "reviews"],
    );
    let mut tally = Tally::default();
    for review in items(conversation, "reviews") {
        tally.add(review);
    }
    let tally = tally.finish();
    out["scores"] = json!({
        "reviews": tally.reviews,
        "average": tally.iqs,
        "lowest": tally.lowest,
        "highest": tally.highest,
    });
    out
}
