// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use super::{API, answering, call, fails_at_every_step, invalid_of, ok, urls, workspaces_body};

/// A review as a workspace's export gives it.
fn review(id: &str, score: &Value, passed: &Value, reviewee: &str, scorecard: &str) -> Value {
    json!({
        "created": "2026-11-16T09:00:00Z", "createdISO": "2026-11-16T09:00:00Z", "id": id,
        "passed": passed, "points": null, "received": true,
        "reviewee": { "email": format!("{reviewee}@acme.example"), "name": format!("{reviewee} Agent") },
        "reviewer": { "email": "lee@acme.example", "name": "Lee Manager" },
        "score": score, "scorecard": { "id": scorecard, "name": format!("Card {scorecard}") },
        "scoringMode": "WEIGHTED", "updated": "2026-11-16T09:30:00Z", "updatedISO": "2026-11-16T09:30:00Z",
    })
}

/// A conversation with `reviews`, in workspace `workspace`.
fn conversation(id: &str, workspace: &str, reviews: &[Value]) -> Value {
    json!({
        "createdAt": "2026-11-15T10:30:00Z", "createdAtISO": "2026-11-15T10:30:00Z",
        "externalId": id, "externalUrl": format!("https://acme.zendesk.com/agent/tickets/{id}"),
        "lastUpdated": "2026-11-16T09:30:00Z", "sourceType": "zendesk",
        "url": format!("https://acme.zendesk.com/qa/conversations/{id}"),
        "workspaceId": workspace, "workspaceName": "Support Team",
        "comments": [{ "comment": "Nice" }], "reviews": reviews,
    })
}

/// A page of a workspace's reviews.
fn page(conversations: &[Value], total: usize) -> String {
    json!({ "conversations": conversations, "pagination": { "page": 1, "pageSize": 100, "total": total } })
        .to_string()
}

/// Jane's two reviews and Sam's one, on two scorecards.
fn three_reviews() -> String {
    page(
        &[
            conversation(
                "48213",
                "12345",
                &[
                    review("1", &json!(62.5), &json!(false), "jane", "111"),
                    review("2", &json!(95), &json!(true), "sam", "112"),
                ],
            ),
            conversation(
                "48214",
                "12345",
                &[review("3", &json!("85"), &json!(true), "jane", "111")],
            ),
        ],
        2,
    )
}

#[test]
fn list_reviews_flattens_a_workspaces_reviews_with_their_conversation() {
    let mut transport = answering(&[three_reviews()]);
    let body = json!({ "fromDate": "2026-11-01", "toDate": "2026-11-30", "workspaceId": "12345" });
    let answer = ok("listReviews", &body, &mut transport);
    assert_eq!(
        urls(&transport),
        [format!(
            "{API}/export/workspace/12345/reviews?fromDate=2026-11-01T00%3A00%3A00Z\
             &toDate=2026-11-30T23%3A59%3A59Z&page=1&pageSize=100"
        )]
    );
    assert_eq!(answer["count"], 3);
    assert_eq!(answer["truncated"], false);
    assert!(answer.get("note").is_none());
    assert_eq!(
        answer["reviews"][0],
        json!({
            "id": "1", "score": 62.5, "passed": false, "points": null, "scoringMode": "WEIGHTED",
            "received": true,
            "reviewer": { "email": "lee@acme.example", "name": "Lee Manager" },
            "reviewee": { "email": "jane@acme.example", "name": "jane Agent" },
            "scorecard": { "id": "111", "name": "Card 111" },
            "created": "2026-11-16T09:00:00Z", "updated": "2026-11-16T09:30:00Z",
            "conversation": {
                "externalId": "48213", "externalUrl": "https://acme.zendesk.com/agent/tickets/48213",
                "url": "https://acme.zendesk.com/qa/conversations/48213", "sourceType": "zendesk",
                "workspaceId": "12345", "workspaceName": "Support Team",
                "createdAt": "2026-11-15T10:30:00Z",
            },
        })
    );
}

#[test]
fn list_reviews_reads_every_workspace_when_none_is_named() {
    let legacy = json!({
        "externalId": "9", "createdAt": "2026-11-02", "comments": [{ "comment": "Nice" }],
        "reviews": [{ "id": "9", "created": "2026-11-03", "updated": null }],
    });
    let mut transport = answering(&[workspaces_body(), three_reviews(), page(&[legacy], 1)]);
    let body = json!({ "fromDate": "2026-11-01", "includeComments": true });
    let answer = ok("listReviews", &body, &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/export/workspaces"),
            format!(
                "{API}/export/workspace/12345/reviews?fromDate=2026-11-01T00%3A00%3A00Z&page=1&pageSize=100"
            ),
            format!(
                "{API}/export/workspace/12346/reviews?fromDate=2026-11-01T00%3A00%3A00Z&page=1&pageSize=100"
            ),
        ]
    );
    assert_eq!(answer["count"], 4);
    assert_eq!(
        answer["reviews"][3],
        json!({
            "id": "9", "created": "2026-11-03",
            "conversation": { "externalId": "9", "createdAt": "2026-11-02", "comments": [{ "comment": "Nice" }] },
        })
    );
    assert_eq!(
        answer["reviews"][0]["conversation"]["comments"],
        json!([{ "comment": "Nice" }])
    );
    fails_at_every_step(
        "listReviews",
        &body,
        &[workspaces_body(), three_reviews(), page(&[], 0)],
    );
}

#[test]
fn list_reviews_filters_by_person_scorecard_pass_and_score() {
    for (filters, ids) in [
        (json!({ "reviewee": "JANE@acme.example" }), vec!["1", "3"]),
        (json!({ "reviewee": "sam agent" }), vec!["2"]),
        (json!({ "reviewer": "Lee Manager" }), vec!["1", "2", "3"]),
        (json!({ "reviewer": "someone" }), vec![]),
        (json!({ "scorecard": "112" }), vec!["2"]),
        (json!({ "scorecard": "card 111" }), vec!["1", "3"]),
        (json!({ "passed": false }), vec!["1"]),
        (json!({ "minScore": 85 }), vec!["2", "3"]),
        (json!({ "maxScore": 85 }), vec!["1", "3"]),
        (json!({ "reviewee": "jane", "maxScore": 70 }), vec![]),
        (
            json!({ "reviewee": "jane@acme.example", "maxScore": 70 }),
            vec!["1"],
        ),
    ] {
        let mut body = json!({ "fromDate": "2026-11-01", "workspaceId": "12345" });
        for (key, value) in filters.as_object().unwrap() {
            body[key] = value.clone();
        }
        let mut transport = answering(&[three_reviews()]);
        let answer = ok("listReviews", &body, &mut transport);
        let found: Vec<&str> = answer["reviews"]
            .as_array()
            .unwrap()
            .iter()
            .map(|review| review["id"].as_str().unwrap())
            .collect();
        assert_eq!(found, ids, "{filters}");
    }
    // A review without a score matches no score filter.
    let unscored = page(
        &[conversation(
            "1",
            "12345",
            &[review("7", &Value::Null, &Value::Null, "jane", "111")],
        )],
        1,
    );
    for filter in [json!({ "minScore": 0 }), json!({ "maxScore": 100 })] {
        let mut body = json!({ "fromDate": "2026-11-01", "workspaceId": "12345" });
        body.as_object_mut()
            .unwrap()
            .extend(filter.as_object().unwrap().clone());
        let mut transport = answering(std::slice::from_ref(&unscored));
        assert_eq!(ok("listReviews", &body, &mut transport)["count"], 0);
    }
}

#[test]
fn list_reviews_stops_at_the_limit() {
    let mut transport = answering(&[three_reviews()]);
    let body = json!({ "fromDate": "2026-11-01", "workspaceId": "12345", "limit": 2 });
    let answer = ok("listReviews", &body, &mut transport);
    assert_eq!(answer["count"], 2);
    assert_eq!(answer["truncated"], true);
    assert_eq!(
        answer["note"],
        "more matched than returned (limit 2, or 60 requests per call): narrow the dates, \
         name a workspace or raise limit"
    );
    let mut transport = FakeTransport::default();
    for limit in [0, 2001] {
        let body = json!({ "fromDate": "2026-11-01", "limit": limit });
        assert_eq!(
            invalid_of(call("listReviews", &body, &mut transport)),
            "limit must be 1 to 2000"
        );
    }
    let body = json!({ "fromDate": "2026-11-31" });
    let message = invalid_of(call("listReviews", &body, &mut transport));
    assert!(message.starts_with("fromDate \"2026-11-31\""), "{message}");
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn review_stats_gives_the_iqs_and_pass_rate_by_reviewee() {
    let mut transport = answering(&[three_reviews()]);
    let body = json!({ "fromDate": "2026-11-01", "toDate": "2026-11-30", "workspaceId": "12345" });
    let answer = ok("reviewStats", &body, &mut transport);
    assert_eq!(
        answer,
        json!({
            "fromDate": "2026-11-01T00:00:00Z", "toDate": "2026-11-30T23:59:59Z",
            "groupBy": "reviewee",
            "overall": { "reviews": 3, "scored": 3, "iqs": 80.83, "passRate": 66.67, "lowest": 62.5, "highest": 95.0 },
            "groups": [
                { "id": "sam@acme.example", "name": "sam Agent", "reviews": 1, "scored": 1, "iqs": 95.0, "passRate": 100.0, "lowest": 95.0, "highest": 95.0 },
                { "id": "jane@acme.example", "name": "jane Agent", "reviews": 2, "scored": 2, "iqs": 73.75, "passRate": 50.0, "lowest": 62.5, "highest": 85.0 },
            ],
            "truncated": false,
        })
    );
}

#[test]
fn review_stats_groups_by_reviewer_scorecard_or_workspace() {
    let odd = page(
        &[
            conversation(
                "1",
                "12345",
                &[
                    json!({ "id": "8", "score": null, "passed": null, "reviewee": { "name": "Nameless" } }),
                    json!({ "id": "9", "score": 50 }),
                ],
            ),
            json!({ "externalId": "2", "reviews": [{ "id": "10", "score": 70, "scorecard": { "id": 111, "name": "Card" } }] }),
        ],
        2,
    );
    for (group_by, groups) in [
        (
            "reviewee",
            json!([
                { "id": "none", "name": "(none)", "reviews": 2, "scored": 2, "iqs": 60.0, "lowest": 50.0, "highest": 70.0 },
                { "id": "Nameless", "name": "Nameless", "reviews": 1, "scored": 0 },
            ]),
        ),
        (
            "scorecard",
            json!([
                { "id": "111", "name": "Card", "reviews": 1, "scored": 1, "iqs": 70.0, "lowest": 70.0, "highest": 70.0 },
                { "id": "none", "name": "(none)", "reviews": 2, "scored": 1, "iqs": 50.0, "lowest": 50.0, "highest": 50.0 },
            ]),
        ),
        (
            "workspace",
            json!([
                { "id": "none", "name": "(none)", "reviews": 1, "scored": 1, "iqs": 70.0, "lowest": 70.0, "highest": 70.0 },
                { "id": "12345", "name": "Support Team", "reviews": 2, "scored": 1, "iqs": 50.0, "lowest": 50.0, "highest": 50.0 },
            ]),
        ),
        (
            "reviewer",
            json!([{ "id": "none", "name": "(none)", "reviews": 3, "scored": 2, "iqs": 60.0, "lowest": 50.0, "highest": 70.0 }]),
        ),
    ] {
        let mut transport = answering(std::slice::from_ref(&odd));
        let body = json!({ "fromDate": "2026-11-01", "workspaceId": "12345", "groupBy": group_by });
        let answer = ok("reviewStats", &body, &mut transport);
        assert_eq!(answer["groups"], groups, "{group_by}");
        assert_eq!(answer["groupBy"], group_by);
        assert!(answer.get("toDate").is_none());
    }
    // Ties on the IQS go to the group with more reviews.
    let tied = page(
        &[conversation(
            "1",
            "12345",
            &[
                review("1", &json!(80), &json!(true), "jane", "111"),
                review("2", &json!(80), &json!(true), "sam", "111"),
                review("3", &json!(80), &json!(true), "sam", "111"),
            ],
        )],
        1,
    );
    let mut transport = answering(&[tied]);
    let body =
        json!({ "fromDate": "2026-11-01", "workspaceId": "12345", "reviewer": "lee@acme.example" });
    let answer = ok("reviewStats", &body, &mut transport);
    assert_eq!(answer["groups"][0]["id"], "sam@acme.example");
}

#[test]
fn review_stats_says_when_the_window_was_cut_short() {
    let big = page(
        &[conversation(
            "1",
            "12345",
            &[review("1", &json!(80), &json!(true), "jane", "111")],
        )],
        100_000,
    );
    let mut transport = answering(&vec![big; 60]);
    let body = json!({ "fromDate": "2026-11-01", "workspaceId": "12345" });
    let answer = ok("reviewStats", &body, &mut transport);
    assert_eq!(transport.sent.len(), 60);
    assert_eq!(answer["overall"]["reviews"], 60);
    assert_eq!(answer["truncated"], true);
    assert_eq!(
        answer["note"],
        "only part of the window was read (60 requests per call): narrow the dates or name a \
         workspace"
    );
}

fn disputes_body() -> String {
    json!({ "disputes": [
        {
            "account": "1001", "connectionId": "5001", "conversationId": "48213",
            "createdAt": "2026-11-17T10:00:00Z", "createdBy": { "avatar": "a.png", "id": "1001", "name": "Jane Agent" },
            "disputeId": "8812", "passed": false, "points": null, "reviewId": "1", "score": 62.5,
            "scoringMode": "WEIGHTED", "status": "open", "type": "rating_disagreement", "workspace": "12345",
        },
        { "disputeId": "8813", "status": "resolved" },
        { "disputeId": "8814", "status": "Open" },
    ] })
    .to_string()
}

#[test]
fn list_disputes_reads_every_workspace_and_counts_by_status() {
    let mut transport = answering(&[workspaces_body(), disputes_body(), "{}".to_owned()]);
    let answer = ok("listDisputes", &json!({}), &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/export/workspaces"),
            format!("{API}/export/workspace/12345/disputes?page=1&pageSize=100"),
            format!("{API}/export/workspace/12346/disputes?page=1&pageSize=100"),
        ]
    );
    assert_eq!(answer["count"], 3);
    assert_eq!(
        answer["byStatus"],
        json!({ "open": 1, "resolved": 1, "Open": 1 })
    );
    assert_eq!(
        answer["disputes"][0],
        json!({
            "disputeId": "8812", "status": "open", "type": "rating_disagreement", "reviewId": "1",
            "conversationId": "48213", "score": 62.5, "passed": false, "points": null,
            "scoringMode": "WEIGHTED", "createdAt": "2026-11-17T10:00:00Z",
            "createdBy": { "avatar": "a.png", "id": "1001", "name": "Jane Agent" },
            "connectionId": "5001", "workspaceId": "12345", "workspaceName": "Support Team",
        })
    );
    assert_eq!(
        answer["disputes"][1],
        json!({ "disputeId": "8813", "status": "resolved", "workspaceId": "12345", "workspaceName": "Support Team" })
    );
    fails_at_every_step(
        "listDisputes",
        &json!({}),
        &[workspaces_body(), disputes_body()],
    );
}

#[test]
fn list_disputes_filters_by_status_and_window_and_stops_at_the_limit() {
    let mut transport = answering(&[disputes_body()]);
    let body =
        json!({ "workspaceId": "12345", "status": "OPEN", "fromDate": "2026-11-01", "limit": 1 });
    let answer = ok("listDisputes", &body, &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/export/workspace/12345/disputes?fromDate=2026-11-01T00%3A00%3A00Z&page=1&pageSize=100"
        )
    );
    assert_eq!(answer["count"], 1);
    assert_eq!(answer["truncated"], true);
    assert_eq!(answer["byStatus"], json!({ "open": 1 }));
    assert!(answer["disputes"][0].get("workspaceName").is_none());
    let mut transport = FakeTransport::default();
    let body = json!({ "fromDate": "2026-11-01", "toDate": "2026-10-01" });
    assert_eq!(
        invalid_of(call("listDisputes", &body, &mut transport)),
        "toDate is before fromDate"
    );
    assert_eq!(
        invalid_of(call("listDisputes", &json!({ "limit": 0 }), &mut transport)),
        "limit must be 1 to 2000"
    );
}

fn sessions_body() -> String {
    json!({ "calibrationSessions": [{
        "conversations": [{
            "createdAt": "2026-11-10T09:00:00Z", "createdBy": "1003", "externalId": "48213",
            "reviews": [
                { "comment": "Clear and kind", "id": "99001", "passed": null, "points": null, "score": 90 },
                { "comment": "Missed the refund policy", "id": "99002", "score": 70 },
                { "id": "99003", "score": null },
            ],
        }, { "externalId": "48214" }],
        "createdAt": "2026-11-10T08:00:00Z", "createdBy": "1003", "dueAt": "2026-11-20T17:00:00Z",
        "id": "301", "title": "November calibration", "updatedAt": "2026-11-12T10:00:00Z",
    }, { "id": "302" }], "pagination": { "page": 1, "pageSize": 100, "total": 2 } })
    .to_string()
}

#[test]
fn list_calibration_sessions_shows_how_far_reviewers_disagree() {
    let mut transport = answering(&[sessions_body()]);
    let body = json!({ "fromDate": "2026-11-01", "workspaceId": "12345" });
    let answer = ok("listCalibrationSessions", &body, &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/export/workspace/12345/calibration-sessions?fromDate=2026-11-01T00%3A00%3A00Z&page=1&pageSize=100"
        )
    );
    assert_eq!(answer["count"], 2);
    let session = &answer["sessions"][0];
    assert_eq!(session["title"], "November calibration");
    assert_eq!(session["workspaceId"], "12345");
    assert!(session.get("workspaceName").is_none());
    assert_eq!(
        session["conversations"][0]["scores"],
        json!({ "reviews": 3, "average": 80.0, "lowest": 70.0, "highest": 90.0 })
    );
    assert_eq!(
        session["conversations"][1],
        json!({ "externalId": "48214", "scores": { "reviews": 0, "average": null, "lowest": null, "highest": null } })
    );
    assert_eq!(answer["sessions"][1]["conversations"], json!([]));
}

#[test]
fn list_calibration_sessions_reads_workspaces_until_the_limit() {
    let mut transport = answering(&[workspaces_body(), sessions_body()]);
    let body = json!({ "fromDate": "2026-11-01", "limit": 2 });
    let answer = ok("listCalibrationSessions", &body, &mut transport);
    assert_eq!(transport.sent.len(), 2, "the second workspace is not read");
    assert_eq!(answer["count"], 2);
    assert_eq!(answer["truncated"], true);
    assert_eq!(answer["sessions"][0]["workspaceName"], "Support Team");
    let mut transport = answering(&[workspaces_body(), sessions_body(), "{}".to_owned()]);
    let body = json!({ "fromDate": "2026-11-01" });
    let answer = ok("listCalibrationSessions", &body, &mut transport);
    assert_eq!(answer["truncated"], false);
    assert!(answer.get("note").is_none());
    fails_at_every_step(
        "listCalibrationSessions",
        &body,
        &[workspaces_body(), sessions_body(), "{}".to_owned()],
    );
    let mut transport = FakeTransport::default();
    let body = json!({ "fromDate": "2026-11-01", "limit": 201 });
    assert_eq!(
        invalid_of(call("listCalibrationSessions", &body, &mut transport)),
        "limit must be 1 to 200"
    );
    let body = json!({ "fromDate": "soon" });
    assert!(
        invalid_of(call("listCalibrationSessions", &body, &mut transport)).starts_with("fromDate")
    );
}
