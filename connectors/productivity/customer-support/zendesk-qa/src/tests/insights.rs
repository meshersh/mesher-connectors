// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{API, answering, call, fails_at_every_step, invalid_of, ok, urls};

#[test]
fn list_csat_sums_up_the_scores() {
    let body = json!({ "tickets": [
        { "agentEmail": "jane@acme.example", "csatScore": "5", "csatRawScore": "good", "externalTicketId": "1" },
        { "csatScore": 3, "externalTicketId": "2" },
        { "csatScore": null, "externalTicketId": "3" },
        { "csatScore": "5", "externalTicketId": "4" },
    ], "pagination": { "page": 1, "pageSize": 100, "total": 4 } })
    .to_string();
    let mut transport = answering(&[body]);
    let input = json!({ "fromDate": "2026-11-01", "toDate": "2026-11-30", "workspaceId": 12345 });
    let answer = ok("listCsat", &input, &mut transport);
    assert_eq!(
        urls(&transport),
        [format!(
            "{API}/export/csat?fromDate=2026-11-01T00%3A00%3A00Z&toDate=2026-11-30T23%3A59%3A59Z\
             &workspace=12345&page=1&pageSize=100"
        )]
    );
    assert_eq!(answer["count"], 4);
    assert_eq!(
        answer["summary"],
        json!({ "responses": 4, "averageScore": 4.33, "byScore": { "3": 1, "5": 2, "none": 1 } })
    );
    assert_eq!(answer["tickets"][0]["csatRawScore"], "good");
    assert_eq!(answer["truncated"], false);
    let mut transport = answering(&[
        r#"{"tickets":[{"csatScore":"x"},{"csatScore":"y"}],"pagination":{"total":2}}"#.to_owned(),
    ]);
    let answer = ok(
        "listCsat",
        &json!({ "fromDate": "2026-11-01", "limit": 1 }),
        &mut transport,
    );
    assert_eq!(
        answer["summary"],
        json!({ "responses": 1, "averageScore": null, "byScore": { "x": 1 } })
    );
    assert_eq!(answer["truncated"], true);
    assert!(answer["note"].is_string());
    let mut transport = FakeTransport::default();
    let input = json!({ "fromDate": "2026-11-01", "limit": 5001 });
    assert_eq!(
        invalid_of(call("listCsat", &input, &mut transport)),
        "limit must be 1 to 5000"
    );
    assert!(
        invalid_of(call(
            "listCsat",
            &json!({ "fromDate": "x" }),
            &mut transport
        ))
        .starts_with("fromDate")
    );
}

/// An `AutoQA` rating.
fn rating(category: &str, display: &str, score: &Value, evaluated: bool, critical: bool) -> Value {
    json!({
        "autoqaRatingId": format!("r-{category}"), "ratingCategoryId": category,
        "categoryDisplayName": display, "ratingCategoryName": format!("Category {category}"),
        "score": score, "ratingMax": 100, "evaluated": evaluated, "isCritical": critical,
    })
}

#[test]
fn list_autoqa_follows_the_cursor_and_averages_ratings_by_category() {
    let first = json!({ "rows": [
        rating("10", "Tone", &json!(80), true, false),
        rating("10", "Tone", &json!(90), true, true),
        rating("11", "", &json!(0), false, false),
    ], "nextCursor": "abc" })
    .to_string();
    let second =
        json!({ "rows": [rating("12", "Empathy", &json!("70"), true, false)], "nextCursor": "" })
            .to_string();
    let mut transport = answering(&[first.clone(), second.clone()]);
    let input = json!({
        "kind": "ratings", "fromDate": "2026-11-01", "workspaceId": "12345", "connectionId": 300,
        "revieweeExternalId": "381992", "latestOnly": true, "ratingCategoryId": "10",
        "rootCauseCode": "tone", "autoqaCategoryType": "custom", "cursor": "",
    });
    let answer = ok("listAutoqa", &input, &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!(
                "{API}/export/autoqa/ratings?fromDate=2026-11-01T00%3A00%3A00Z&workspaceId=12345\
                 &connectionId=300&revieweeExternalId=381992&latestOnly=true&ratingCategoryId=10\
                 &rootCauseCode=tone&autoqaCategoryType=custom&pageSize=200"
            ),
            format!(
                "{API}/export/autoqa/ratings?fromDate=2026-11-01T00%3A00%3A00Z&workspaceId=12345\
                 &connectionId=300&revieweeExternalId=381992&latestOnly=true&ratingCategoryId=10\
                 &rootCauseCode=tone&autoqaCategoryType=custom&cursor=abc&pageSize=197"
            ),
        ]
    );
    assert_eq!(answer["kind"], "ratings");
    assert_eq!(answer["count"], 4);
    assert_eq!(answer["truncated"], false);
    assert!(answer.get("nextCursor").is_none());
    assert_eq!(
        answer["byCategory"],
        json!([
            { "ratingCategoryId": "10", "name": "Tone", "ratings": 2, "evaluated": 2, "critical": 1, "averageScore": 85.0, "ratingMax": 100 },
            { "ratingCategoryId": "11", "name": "Category 11", "ratings": 1, "evaluated": 0, "critical": 0, "averageScore": null, "ratingMax": 100 },
            { "ratingCategoryId": "12", "name": "Empathy", "ratings": 1, "evaluated": 1, "critical": 0, "averageScore": 70.0, "ratingMax": 100 },
        ])
    );
    fails_at_every_step("listAutoqa", &input, &[first, second]);
}

#[test]
fn list_autoqa_hands_back_the_cursor_when_it_stops_early() {
    let rows = |n: usize, next: &str| {
        json!({ "rows": vec![json!({ "autoqaReviewId": "x" }); n], "nextCursor": next }).to_string()
    };
    let mut transport = answering(&[rows(2, "next-1")]);
    let input = json!({ "fromDate": "2026-11-01", "cursor": "start", "limit": 2 });
    let answer = ok("listAutoqa", &input, &mut transport);
    assert_eq!(
        transport.sent[0].url,
        format!(
            "{API}/export/autoqa/reviews?fromDate=2026-11-01T00%3A00%3A00Z&cursor=start&pageSize=2"
        )
    );
    assert_eq!(answer["kind"], "reviews");
    assert!(answer.get("byCategory").is_none());
    assert_eq!(answer["nextCursor"], "next-1");
    assert_eq!(answer["truncated"], true);
    // An empty page ends it, whatever the cursor says.
    let mut transport = answering(&[rows(0, "more")]);
    let answer = ok(
        "listAutoqa",
        &json!({ "fromDate": "2026-11-01" }),
        &mut transport,
    );
    assert_eq!(
        (answer["count"].as_u64(), answer["truncated"].as_bool()),
        (Some(0), Some(false))
    );
    assert!(answer.get("nextCursor").is_none());
    // So does the budget.
    let mut transport = answering(&vec![rows(1, "more"); 60]);
    let answer = ok(
        "listAutoqa",
        &json!({ "fromDate": "2026-11-01" }),
        &mut transport,
    );
    assert_eq!(transport.sent.len(), 60);
    assert_eq!(answer["count"], 60);
    assert_eq!(answer["truncated"], true);
    assert_eq!(answer["nextCursor"], "more");
}

#[test]
fn list_autoqa_refuses_rating_filters_on_reviews() {
    let mut transport = FakeTransport::default();
    for key in ["ratingCategoryId", "rootCauseCode", "autoqaCategoryType"] {
        let input = json!({ "fromDate": "2026-11-01", key: "1" });
        assert_eq!(
            invalid_of(call("listAutoqa", &input, &mut transport)),
            format!("{key} filters ratings: set kind to \"ratings\"")
        );
    }
    let input = json!({ "fromDate": "2026-11-01", "limit": 0 });
    assert!(invalid_of(call("listAutoqa", &input, &mut transport)).starts_with("limit"));
    let input = json!({ "fromDate": "2026-11-01", "toDate": "2028-01-01" });
    assert!(invalid_of(call("listAutoqa", &input, &mut transport)).contains("366 days"));
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn search_conversations_posts_the_customers_email() {
    let body = r#"{"conversations":[{"externalId":"48213","externalLink":"https://acme.zendesk.com/agent/tickets/48213"}]}"#;
    let mut transport = FakeTransport::answering([(200, body)]);
    let answer = ok(
        "searchConversations",
        &json!({ "customerEmail": " alice@example.com " }),
        &mut transport,
    );
    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/export/conversations/search")
    );
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        transport.body(0),
        json!({ "endUserEmail": "alice@example.com" })
    );
    assert_eq!(answer["count"], 1);
    assert_eq!(answer["conversations"][0]["externalId"], "48213");
    let mut transport = FakeTransport::answering([(200, r#"{"conversations":"x"}"#)]);
    let answer = call(
        "searchConversations",
        &json!({ "customerEmail": "alice@example.com" }),
        &mut transport,
    );
    assert!(answer.is_err());
    let mut transport = FakeTransport::default();
    assert_eq!(
        invalid_of(call(
            "searchConversations",
            &json!({ "customerEmail": "alice" }),
            &mut transport
        )),
        "customerEmail \"alice\" is not an email"
    );
}

#[test]
fn get_quizzes_lists_quizzes_with_the_leaderboard() {
    let quizzes = r#"{"quizzes":[{"id":"5001","name":"Refund policy"}]}"#.to_owned();
    let board =
        r#"{"leaderboardUsers":[{"id":"1001","name":"Jane Agent","ranking":"1"}]}"#.to_owned();
    let mut transport = answering(&[quizzes.clone(), board.clone()]);
    let answer = ok("getQuizzes", &json!({}), &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/export/quizzes"),
            format!("{API}/export/quizzes/leaderboard"),
        ]
    );
    assert_eq!(
        answer,
        json!({
            "quizzes": [{ "id": "5001", "name": "Refund policy" }],
            "leaderboard": [{ "id": "1001", "name": "Jane Agent", "ranking": "1" }],
        })
    );
    fails_at_every_step("getQuizzes", &json!({}), &[quizzes, board]);
}

#[test]
fn get_quizzes_reads_one_quiz_or_one_answer() {
    let overview = r#"{"id":"5001","name":"Refund policy","responseCount":"25"}"#.to_owned();
    let responses = r#"{"responses":[{"responseId":"7001","userName":"Jane Agent","correctAnswerPercentage":"85"}]}"#.to_owned();
    let mut transport = answering(&[overview.clone(), responses.clone()]);
    let answer = ok("getQuizzes", &json!({ "quizId": 5001 }), &mut transport);
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/export/quizzes/5001/overview"),
            format!("{API}/export/quizzes/5001/responses"),
        ]
    );
    assert_eq!(answer["quiz"]["responseCount"], "25");
    assert_eq!(answer["responses"][0]["correctAnswerPercentage"], "85");
    fails_at_every_step(
        "getQuizzes",
        &json!({ "quizId": "5001" }),
        &[overview, responses],
    );
    let one = r#"{"quizId":"5001","responseId":"7001","userName":"Jane Agent"}"#;
    let mut transport = FakeTransport::answering([(200, one)]);
    let answer = ok(
        "getQuizzes",
        &json!({ "quizId": "5001", "responseId": "7001" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/export/quizzes/5001/responses/7001")
    );
    assert_eq!(answer["response"]["userName"], "Jane Agent");
    let mut transport = FakeTransport::default();
    assert_eq!(
        invalid_of(call(
            "getQuizzes",
            &json!({ "responseId": "7001" }),
            &mut transport
        )),
        "responseId needs the quizId it belongs to"
    );
}
