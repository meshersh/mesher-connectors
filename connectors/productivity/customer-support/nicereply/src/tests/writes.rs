// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What the write tools do beyond the worked examples: questions a survey
//! lacks, refused writes (and what was done before them), tags given by
//! id, settled issues and refused read-backs.

use mesher_connectors_kit::fake::{FakeTransport, response};
use mesher_sdk::http::Response;
use serde_json::{Value, json};

use crate::tests::{call, error_of, examples, fixture, line_of, lookups, ok, page, replaying};

const R1: &str = "018a88f2-c3bf-777b-ac48-f53263563fe0";
const S_HELP: &str = "4e25a8aa-c810-49ae-95c3-01e03ac07e37";
const A_KATE: &str = "053c46d9-3fcb-4c25-815a-97d37e3cc80f";
const Q_CSAT: &str = "7a9ecf44-dfe1-4f7f-8f99-c612cd815033";
const Q_OPEN: &str = "f0f8b0f6-28e2-402c-9286-24db50120113";

/// A survey asking `questions` (`(id, active)`).
fn survey(questions: &[(&str, bool)]) -> Response {
    let asked: Vec<Value> = questions
        .iter()
        .enumerate()
        .map(|(at, (id, active))| {
            json!({ "question_id": id, "position": at + 1, "is_active": active, "is_main": false })
        })
        .collect();
    let body = json!({ "data": { "id": S_HELP, "questions": asked } });
    response(200, &body.to_string())
}

#[test]
fn a_score_or_comment_needs_a_question_of_its_kind() {
    let cases = [
        (
            json!({ "comment": "Thanks" }),
            [(Q_CSAT, true), (Q_OPEN, false)],
            "OPEN_ENDED",
        ),
        (
            json!({ "score": 5 }),
            [(Q_OPEN, true), (Q_CSAT, false)],
            "SCALE",
        ),
    ];
    for (mut input, asked, kind) in cases {
        input["survey"] = json!(S_HELP);
        input["agent"] = json!(A_KATE);
        let mut answers = lookups();
        answers.push(survey(&asked));
        let mut transport = replaying(&answers);
        let text = error_of(call("createResponse", &input, &mut transport));
        assert_eq!(
            text,
            format!(
                "survey {S_HELP} has no active {kind} question: give answers with questionId \
                 (getAccount lists each survey's questions)"
            )
        );
        assert_eq!(transport.sent.len(), 4, "nothing written");
    }
}

#[test]
fn a_refused_first_write_says_only_what_nicereply_answered() {
    let example = &examples("createResponse")[1];
    let mut answers = example.answers[..3].to_vec();
    answers.push(response(
        422,
        r#"{"errors":["Validation error in requestBody[answers]: x"]}"#,
    ));
    let mut transport = replaying(&answers);
    let text = error_of(call("createResponse", &example.input, &mut transport));
    assert_eq!(
        text,
        "Nicereply answered 422: Validation error in requestBody[answers]: x"
    );
}

#[test]
fn a_refused_later_write_names_what_was_done() {
    let example = &examples("updateResponse")[0];
    let cases = [
        (5, "Nicereply answered 409: Conflict".to_owned()),
        (
            7,
            "Nicereply answered 409: Conflict. Already done, do not repeat it: tag \"Refund\" \
             created, tag \"Refund\" added"
                .to_owned(),
        ),
    ];
    for (step, said) in cases {
        let mut answers = example.answers[..step].to_vec();
        answers.push(response(409, r#"{"errors":["Conflict."]}"#));
        let mut transport = replaying(&answers);
        let text = error_of(call("updateResponse", &example.input, &mut transport));
        assert_eq!(text, said, "refused at {step}");
    }
}

#[test]
fn a_tag_to_remove_must_exist() {
    let mut answers = vec![response(
        200,
        &json!({ "data": fixture("getResponse", 0, 0)["data"] }).to_string(),
    )];
    answers.extend(lookups());
    answers.push(page(&fixture("getAccount", 0, 6)["data"], false));
    let mut transport = replaying(&answers);
    let input = json!({ "id": R1, "removeTags": ["Spam"], "issue": "resolve" });
    let text = error_of(call("updateResponse", &input, &mut transport));
    assert_eq!(
        text,
        "no tag is named \"Spam\"; the tags are: 022b8b1d-5479-4332-a6c3-610295f9bccf (Billing), \
         b6857bfc-2ad5-411d-af39-8ce103d11294 (Follow up)"
    );
    assert_eq!(transport.sent.len(), 5, "nothing written");
}

#[test]
fn tags_by_id_skip_what_is_already_so_and_refused_reads_land_under_errors() {
    let mut answers = vec![response(
        200,
        &json!({ "data": fixture("getResponse", 0, 0)["data"] }).to_string(),
    )];
    answers.extend(lookups());
    let empty = response(204, "");
    answers.extend([empty.clone(), empty.clone(), empty]);
    answers.push(response(404, "<html></html>"));
    answers.push(response(403, r#"{"errors":["Forbidden."]}"#));
    let mut transport = replaying(&answers);
    let stranger = "99999999-9999-4999-8999-999999999999";
    let input = json!({
        "id": R1,
        "agent": stranger,
        "answers": [{ "questionId": Q_OPEN, "comment": "Fixed now." }],
        "addTags": ["022B8B1D-5479-4332-A6C3-610295F9BCCF"],
        "removeTags": ["341ef63b-7598-4b8a-9346-2e7330418534"],
        "issue": "ignore",
    });
    let got = ok("updateResponse", &input, &mut transport);
    assert_eq!(
        got,
        json!({
            "done": [
                format!("moved to agent {stranger}"),
                format!("answer to question {Q_OPEN} saved"),
                "issue ignored",
            ],
            "errors": {
                "response": "Nicereply answered 404. Check the id: getAccount and findResponses list them",
                "issueStatus": "Nicereply answered 403: Forbidden",
            },
        })
    );
    let lines: Vec<String> = (4..transport.sent.len())
        .map(|n| line_of(&transport, n))
        .collect();
    assert_eq!(
        lines,
        [
            format!("PUT /responses/{R1}/feedback-object"),
            "POST /answers/8821e771-1a2a-48b6-8239-a1f31ebc80ba".to_owned(),
            format!("POST /responses/{R1}/issue-status/ignore"),
            format!("GET /responses/{R1}"),
            format!("GET /responses/{R1}/issue-status"),
        ]
    );
    assert_eq!(
        transport.body(5),
        json!({ "scale": null, "open_ended": { "value": "Fixed now." } })
    );
}

#[test]
fn an_agent_gets_the_username_given_or_one_made_from_the_name() {
    let cases = [
        (
            json!({ "fullName": "Jamie Hill", "username": " jhill " }),
            json!({ "full_name": "Jamie Hill", "username": "jhill", "email": null }),
        ),
        (
            json!({ "fullName": "  Ana-María O'Neil! ", "email": " ana@example.com " }),
            json!({ "full_name": "Ana-María O'Neil!", "username": "ana-mar-a-o-neil", "email": "ana@example.com" }),
        ),
    ];
    for (input, body) in cases {
        let mut transport =
            FakeTransport::answering([(422, r#"{"errors":["Username is taken."]}"#)]);
        let text = error_of(call("createAgent", &input, &mut transport));
        assert_eq!(text, "Nicereply answered 422: Username is taken");
        assert_eq!(transport.body(0), body);
    }
}

#[test]
fn a_score_alone_goes_to_the_main_scale_question_and_agents_must_exist() {
    let created = fixture("createResponse", 0, 5);
    let mut answers = lookups();
    answers.push(survey(&[(Q_OPEN, true), (Q_CSAT, true)]));
    answers.push(response(200, &created.to_string()));
    let mut transport = replaying(&answers);
    let input = json!({ "survey": S_HELP, "agent": A_KATE, "score": 4 });
    ok("createResponse", &input, &mut transport);
    assert_eq!(
        transport.body(4)["answers"],
        json!([{ "question_id": Q_CSAT, "scale": { "value": 4 } }])
    );
    let mut transport = replaying(&lookups());
    let input = json!({ "survey": S_HELP, "agent": "Nobody", "score": 4 });
    let text = error_of(call("createResponse", &input, &mut transport));
    assert!(text.starts_with("no agent is named \"Nobody\""), "{text}");
    let mut answers = vec![response(
        200,
        &json!({ "data": fixture("getResponse", 0, 0)["data"] }).to_string(),
    )];
    answers.extend(lookups());
    let mut transport = replaying(&answers);
    let input = json!({ "id": R1, "agent": "Nobody" });
    let text = error_of(call("updateResponse", &input, &mut transport));
    assert!(text.starts_with("no agent is named \"Nobody\""), "{text}");
}
