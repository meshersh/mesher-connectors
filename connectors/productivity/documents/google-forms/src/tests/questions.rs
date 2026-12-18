// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::*;

const ADDED: &str = r#"{"formId":"f1","items":[
    {"itemId":"q1","title":"Your name","questionItem":{"question":{"textQuestion":{}}}},
    {"itemId":"n1","title":"Email","questionItem":{"question":{"required":true,"textQuestion":{}}}},
    {"itemId":"n2","title":"Intro","textItem":{}}]}"#;

#[test]
fn add_questions_appends_after_the_last_item_on_the_revision_read() {
    let batch = updated(
        ADDED,
        r#"[{"createItem":{"itemId":"n1","questionId":["e1"]}},{}]"#,
    );
    let mut transport = FakeTransport::answering([(200, FORM), (200, batch.as_str())]);
    let answer = call(
        "addQuestions",
        &json!({ "formId": "f1", "questions": [
            { "type": "text", "title": "Email", "required": true },
            { "type": "time", "title": "Arrival" }
        ] }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(transport.sent[0].url, FORM_URL);
    assert_eq!(transport.sent[1].url, BATCH_URL);
    let body = transport.body(1);
    assert_eq!(body["writeControl"], json!({ "targetRevisionId": "r1" }));
    assert_eq!(body["requests"][0]["createItem"]["location"]["index"], 4);
    assert_eq!(body["requests"][1]["createItem"]["location"]["index"], 5);
    assert_eq!(
        structured_of(&answer),
        json!({ "formId": "f1", "added": [{ "id": "n1", "title": "Email", "type": "text", "required": true }] })
    );
}

#[test]
fn add_questions_needs_good_questions() {
    let mut transport = FakeTransport::default();
    assert_eq!(
        call(
            "addQuestions",
            &json!({ "formId": "f1", "questions": [] }),
            &mut transport
        ),
        refused("give at least one question")
    );
    assert_eq!(
        call(
            "addQuestions",
            &json!({ "formId": "f1", "questions": [{ "type": "dropdown", "title": "Q" }] }),
            &mut transport
        ),
        refused("question 1 (Q): give at least one option")
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn update_question_finds_it_by_title_and_keeps_its_choice_type() {
    let batch = updated(FORM, "[{}]");
    let mut transport = FakeTransport::answering([(200, FORM), (200, batch.as_str())]);
    let answer = call(
        "updateQuestion",
        &json!({ "formId": "f1", "question": " favorite COLOR ", "required": true, "options": ["Green", "Red"] }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(
        transport.body(1),
        json!({
            "includeFormInResponse": true,
            "requests": [{ "updateItem": {
                "item": { "questionItem": { "question": {
                    "required": true,
                    "choiceQuestion": { "type": "RADIO", "options": [{ "value": "Green" }, { "value": "Red" }], "shuffle": true }
                } } },
                "location": { "index": 1 },
                "updateMask": "questionItem.question.required,questionItem.question.choiceQuestion"
            } }],
            "writeControl": { "targetRevisionId": "r1" }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "formId": "f1", "question": form_view()["questions"][1] })
    );
}

#[test]
fn update_question_by_id_changes_only_what_is_given() {
    let batch = updated(FORM, "[{}]");
    let mut transport = FakeTransport::answering([
        (200, FORM),
        (200, batch.as_str()),
        (200, FORM),
        (200, batch.as_str()),
    ]);
    call(
        "updateQuestion",
        &json!({ "formId": "f1", "question": "a1", "title": " Full name ", "description": "" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1)["requests"][0]["updateItem"],
        json!({ "item": { "title": "Full name", "description": "" }, "location": { "index": 0 }, "updateMask": "title,description" })
    );

    call(
        "updateQuestion",
        &json!({ "formId": "f1", "question": "q2", "required": false }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(3)["requests"][0]["updateItem"],
        json!({
            "item": { "questionItem": { "question": { "required": false } } },
            "location": { "index": 1 },
            "updateMask": "questionItem.question.required"
        })
    );
}

#[test]
fn update_question_refuses_what_the_api_would() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "formId": "f1", "question": "q1" }),
            "give title, description, required or options",
        ),
        (
            json!({ "formId": "f1", "question": "q1", "title": "" }),
            "a question's title cannot be blank",
        ),
    ] {
        assert_eq!(
            call("updateQuestion", &body, &mut transport),
            refused(message)
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");

    for (body, message) in [
        (
            json!({ "formId": "f1", "question": "Rate", "required": true }),
            "\"Rate\" is a grid: updateQuestion changes single questions; delete the grid and add questions instead",
        ),
        (
            json!({ "formId": "f1", "question": "q1", "options": ["a"] }),
            "\"Your name\" is a text question: options fit only multipleChoice, checkboxes and dropdown",
        ),
        (
            json!({ "formId": "f1", "question": "q2", "options": [] }),
            "question \"Favorite color\": give at least one option",
        ),
    ] {
        let mut transport = FakeTransport::answering([(200, FORM)]);
        assert_eq!(
            call("updateQuestion", &body, &mut transport),
            refused(message)
        );
        assert_eq!(transport.sent.len(), 1, "only the form is read");
    }
}

#[test]
fn a_question_that_is_not_there_is_refused_with_what_is() {
    let mut transport = FakeTransport::answering([(200, FORM)]);
    assert_eq!(
        call(
            "deleteQuestion",
            &json!({ "formId": "f1", "question": "Welcome" }),
            &mut transport
        ),
        refused(
            "no question \"Welcome\" on the form; its questions are \"Your name\" (q1), \"Favorite color\" (q2), \"Rate\" (g1)"
        )
    );

    let empty = r#"{"formId":"f1","items":[{"itemId":"t","title":"Hi","textItem":{}}]}"#;
    let mut transport = FakeTransport::answering([(200, empty)]);
    assert_eq!(
        call(
            "updateQuestion",
            &json!({ "formId": "f1", "question": "Hi", "required": true }),
            &mut transport
        ),
        refused("no question \"Hi\" on the form, which has no questions")
    );

    let twice = r#"{"formId":"f1","items":[
        {"itemId":"x1","title":"Name","questionItem":{"question":{"textQuestion":{}}}},
        {"itemId":"x2","title":"name ","questionItem":{"question":{"textQuestion":{}}}}]}"#;
    let mut transport = FakeTransport::answering([(200, twice)]);
    assert_eq!(
        call(
            "deleteQuestion",
            &json!({ "formId": "f1", "question": "NAME" }),
            &mut transport
        ),
        refused("several questions are titled \"NAME\": give one of their ids, x1, x2")
    );
}

#[test]
fn an_answer_without_the_updated_question_is_an_error_of_the_call() {
    let batch = updated(r#"{"formId":"f1","items":[]}"#, "[{}]");
    let mut transport = FakeTransport::answering([(200, FORM), (200, batch.as_str())]);
    let answer = call(
        "updateQuestion",
        &json!({ "formId": "f1", "question": "q1", "required": true }),
        &mut transport,
    );
    assert_eq!(
        answer,
        Err(ConnectorError::Upstream(
            "Google Forms answered without the question q1 it updated".into()
        ))
    );
}

#[test]
fn delete_question_deletes_the_item_found() {
    let batch = updated(FORM, "[{}]");
    let mut transport = FakeTransport::answering([(200, FORM), (200, batch.as_str())]);
    let answer = call(
        "deleteQuestion",
        &json!({ "formId": "f1", "question": "rate" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1),
        json!({
            "includeFormInResponse": true,
            "requests": [{ "deleteItem": { "location": { "index": 3 } } }],
            "writeControl": { "targetRevisionId": "r1" }
        })
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "formId": "f1", "deleted": "g1", "title": "Rate" })
    );
}
