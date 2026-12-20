// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Input the API would refuse, refused before anything is sent.

use serde_json::Value;

use crate::tests::refused;

/// A response id.
const R: &str = "018a88f2-c3bf-777b-ac48-f53263563fe0";

/// `(tool, body, what the refusal says)`: `QID` in a body is a question id.
const CASES: &[(&str, &str, &str)] = &[
    ("findResponses", r#"{"limit": 0}"#, "limit must be 1 to 100"),
    (
        "findResponses",
        r#"{"limit": 101}"#,
        "limit must be 1 to 100",
    ),
    ("findResponses", r#"{"page": 0}"#, "page counts from 1"),
    (
        "findResponses",
        r#"{"from": "soon"}"#,
        r#"from "soon" is not a time"#,
    ),
    (
        "findResponses",
        r#"{"to": "later"}"#,
        r#"to "later" is not a time"#,
    ),
    (
        "findResponses",
        r#"{"agent": "Kate", "group": "Support"}"#,
        "give agent or group, not both",
    ),
    (
        "findResponses",
        r#"{"from": "2026-12-10", "to": "2026-12-01"}"#,
        "from (2026-12-10T00:00:00Z) comes after to (2026-12-01T23:59:59Z)",
    ),
    (
        "findResponses",
        r#"{"minScore": 5, "maxScore": 2}"#,
        "minScore 5 is above maxScore 2",
    ),
    (
        "findResponses",
        r#"{"customerId": "mia"}"#,
        r#"customerId "mia" is not a Nicereply id"#,
    ),
    (
        "getResponse",
        r#"{"id": "4512"}"#,
        r#"id "4512" is not a Nicereply id"#,
    ),
    (
        "getScoreSummary",
        r#"{"from": "soon"}"#,
        r#"from "soon" is not a time"#,
    ),
    (
        "getScoreSummary",
        r#"{"to": "later"}"#,
        r#"to "later" is not a time"#,
    ),
    (
        "getScoreSummary",
        r#"{"agent": "Kate", "group": "Support"}"#,
        "give agent or group",
    ),
    (
        "getScoreSummary",
        r#"{"from": "today", "to": "yesterday"}"#,
        "comes after",
    ),
    (
        "createResponse",
        r#"{"survey": "S", "agent": "A"}"#,
        "give a score, a comment or answers",
    ),
    (
        "createResponse",
        r#"{"survey": "S", "agent": "A", "comment": " "}"#,
        "comment is blank",
    ),
    (
        "createResponse",
        r#"{"survey": "S", "agent": "A", "answers": [{"questionId": "q1", "score": 1}]}"#,
        r#"answers[0].questionId "q1" is not a Nicereply id"#,
    ),
    (
        "createResponse",
        r#"{"survey": "S", "agent": "A", "answers": [{"questionId": "QID", "score": 1, "comment": "x"}]}"#,
        "answers[0] needs a score or a comment (not blank), not both",
    ),
    (
        "createResponse",
        r#"{"survey": "S", "agent": "A", "answers": [{"questionId": "QID", "comment": " "}]}"#,
        "answers[0] needs a score or a comment",
    ),
    (
        "createResponse",
        r#"{"survey": "S", "agent": "A", "answers": [{"questionId": "QID"}]}"#,
        "answers[0] needs a score or a comment",
    ),
    (
        "createResponse",
        r#"{"survey": "S", "agent": "A", "score": 5, "customerId": "mia"}"#,
        r#"customerId "mia" is not a Nicereply id"#,
    ),
    (
        "updateResponse",
        r#"{"id": "4512", "score": 5}"#,
        r#"id "4512" is not a Nicereply id"#,
    ),
    (
        "updateResponse",
        r#"{"id": "RID"}"#,
        "nothing to change: give score, comment, answers",
    ),
    (
        "updateResponse",
        r#"{"id": "RID", "comment": ""}"#,
        "comment is blank",
    ),
    (
        "updateResponse",
        r#"{"id": "RID", "addTags": [" "]}"#,
        "addTags holds a blank tag",
    ),
    (
        "updateResponse",
        r#"{"id": "RID", "removeTags": [""]}"#,
        "removeTags holds a blank tag",
    ),
    ("createAgent", r#"{"fullName": " "}"#, "fullName is blank"),
    (
        "createAgent",
        r#"{"fullName": "李雷"}"#,
        "give a username: fullName has no letters",
    ),
    (
        "createAgent",
        r#"{"fullName": "Jamie Hill", "username": " "}"#,
        "give a username",
    ),
    (
        "createAgent",
        r#"{"fullName": "Jamie Hill", "email": "jamie"}"#,
        r#"email "jamie" is not an email address"#,
    ),
    ("findCustomers", r#"{"limit": 0}"#, "limit must be 1 to 100"),
    (
        "findCustomers",
        r#"{"id": "RID", "query": "mia"}"#,
        "give id or query, not both",
    ),
    (
        "findCustomers",
        r#"{"id": "mia"}"#,
        r#"id "mia" is not a Nicereply id"#,
    ),
];

#[test]
fn input_the_api_would_refuse_is_refused_before_anything_is_sent() {
    for (tool, body, part) in CASES {
        let body = body
            .replace("QID", "7a9ecf44-dfe1-4f7f-8f99-c612cd815033")
            .replace("RID", R);
        let body: Value = serde_json::from_str(&body).unwrap();
        refused(tool, &body, part);
    }
}
