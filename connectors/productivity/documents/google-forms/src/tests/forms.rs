// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use mesher_sdk::http::{HttpError, Method};
use serde_json::json;

use super::*;

const CREATED: &str = r#"{"formId":"f1","revisionId":"r0","info":{"title":"Team lunch","documentTitle":"Team lunch"},
    "responderUri":"https://docs.google.com/forms/d/e/x/viewform","publishSettings":{"publishState":{}},"items":[]}"#;

const PUBLISHED: &str = r#"{"formId":"f1","publishSettings":{"publishState":{"isPublished":true,"isAcceptingResponses":true}}}"#;

const LUNCH: &str = r#"{"formId":"f1","info":{"title":"Team lunch","description":"Pick a day"},
    "publishSettings":{"publishState":{}},
    "items":[{"itemId":"i1","title":"Day","questionItem":{"question":{"questionId":"a1","required":true,
        "choiceQuestion":{"type":"RADIO","options":[{"value":"Mon"},{"value":"Fri"}]}}}}]}"#;

#[test]
fn create_form_adds_the_questions_then_publishes() {
    let batch = updated(
        LUNCH,
        r#"[{}, {"createItem":{"itemId":"i1","questionId":["a1"]}}]"#,
    );
    let mut transport =
        FakeTransport::answering([(200, CREATED), (200, batch.as_str()), (200, PUBLISHED)]);
    let body = json!({
        "title": " Team lunch ",
        "description": "Pick a day",
        "questions": [
            { "type": "multipleChoice", "title": "Day", "options": ["Mon", "Fri"], "required": true, "description": "One day" },
            { "type": "checkboxes", "title": "Food", "options": ["Soup"] },
            { "type": "dropdown", "title": "Room", "options": ["A"] },
            { "type": "text", "title": "Name", "required": false },
            { "type": "paragraph", "title": "Notes" },
            { "type": "scale", "title": "Last time", "lowLabel": "Bad", "highLabel": "Good" },
            { "type": "scale", "title": "Zero to ten", "low": 0, "high": 10 },
            { "type": "date", "title": "When" },
            { "type": "time", "title": "At" }
        ],
        "publish": true
    });
    let answer = call("createForm", &body, &mut transport).unwrap();

    assert_eq!(transport.sent[0].method, Method::Post);
    assert_eq!(
        transport.sent[0].url,
        "https://forms.googleapis.com/v1/forms?unpublished=true"
    );
    assert_eq!(
        transport.body(0),
        json!({ "info": { "title": "Team lunch", "documentTitle": "Team lunch" } })
    );
    assert_eq!(transport.sent[1].url, BATCH_URL);
    let question = |index: usize, title: &str, question: Value| json!({ "createItem": { "item": { "title": title, "questionItem": { "question": question } }, "location": { "index": index } } });
    assert_eq!(
        transport.body(1),
        json!({
            "includeFormInResponse": true,
            "requests": [
                { "updateFormInfo": { "info": { "description": "Pick a day" }, "updateMask": "description" } },
                { "createItem": {
                    "item": { "title": "Day", "description": "One day", "questionItem": { "question": {
                        "required": true,
                        "choiceQuestion": { "type": "RADIO", "options": [{ "value": "Mon" }, { "value": "Fri" }] } } } },
                    "location": { "index": 0 } } },
                question(1, "Food", json!({ "choiceQuestion": { "type": "CHECKBOX", "options": [{ "value": "Soup" }] } })),
                question(2, "Room", json!({ "choiceQuestion": { "type": "DROP_DOWN", "options": [{ "value": "A" }] } })),
                question(3, "Name", json!({ "required": false, "textQuestion": { "paragraph": false } })),
                question(4, "Notes", json!({ "textQuestion": { "paragraph": true } })),
                question(5, "Last time", json!({ "scaleQuestion": { "low": 1, "high": 5, "lowLabel": "Bad", "highLabel": "Good" } })),
                question(6, "Zero to ten", json!({ "scaleQuestion": { "low": 0, "high": 10 } })),
                question(7, "When", json!({ "dateQuestion": { "includeTime": false, "includeYear": true } })),
                question(8, "At", json!({ "timeQuestion": { "duration": false } }))
            ]
        })
    );
    assert_eq!(
        transport.sent[2].url,
        "https://forms.googleapis.com/v1/forms/f1:setPublishSettings"
    );
    assert_eq!(
        transport.body(2),
        json!({ "publishSettings": { "publishState": { "isPublished": true, "isAcceptingResponses": true } } })
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "formId": "f1", "title": "Team lunch", "description": "Pick a day",
            "published": true, "acceptingResponses": true,
            "questions": [{ "id": "i1", "title": "Day", "type": "multipleChoice", "required": true, "options": ["Mon", "Fri"] }]
        })
    );
}

#[test]
fn a_bare_form_is_made_in_one_call_and_left_unpublished() {
    let mut transport = FakeTransport::answering([(200, CREATED)]);
    let answer = call(
        "createForm",
        &json!({ "title": "Team lunch" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(transport.sent.len(), 1);
    assert_eq!(
        structured_of(&answer),
        json!({
            "formId": "f1", "title": "Team lunch", "documentTitle": "Team lunch",
            "responderUri": "https://docs.google.com/forms/d/e/x/viewform",
            "published": false, "acceptingResponses": false, "questions": []
        })
    );
}

#[test]
fn a_description_alone_takes_one_batch() {
    let batch = updated(LUNCH, "[{}]");
    let mut transport = FakeTransport::answering([(200, CREATED), (200, batch.as_str())]);
    call(
        "createForm",
        &json!({ "title": "Team lunch", "description": "", "questions": [] }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        transport.body(1)["requests"],
        json!([{ "updateFormInfo": { "info": { "description": "" }, "updateMask": "description" } }])
    );
}

#[test]
fn bad_questions_are_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    let create = |question: Value, transport: &mut FakeTransport| {
        call(
            "createForm",
            &json!({ "title": "T", "questions": [{ "type": "text", "title": "Fine" }, question] }),
            transport,
        )
    };
    for (question, message) in [
        (
            json!({ "type": "text", "title": " " }),
            "question 2 needs a title",
        ),
        (
            json!({ "type": "text", "title": "Q", "options": ["a"] }),
            "question 2 (Q): options fit only multipleChoice, checkboxes and dropdown",
        ),
        (
            json!({ "type": "multipleChoice", "title": "Q" }),
            "question 2 (Q): give at least one option",
        ),
        (
            json!({ "type": "checkboxes", "title": "Q", "options": [] }),
            "question 2 (Q): give at least one option",
        ),
        (
            json!({ "type": "dropdown", "title": "Q", "options": ["a", " "] }),
            "question 2 (Q): an option cannot be blank",
        ),
        (
            json!({ "type": "scale", "title": "Q", "low": 5, "high": 5 }),
            "question 2 (Q): a scale needs low below high, not 5 to 5",
        ),
        (
            json!({ "type": "scale", "title": "Q", "high": 1 }),
            "question 2 (Q): a scale needs low below high, not 1 to 1",
        ),
        (
            json!({ "type": "text", "title": "Q", "low": 0 }),
            "question 2 (Q): low, high, lowLabel and highLabel fit only scale",
        ),
        (
            json!({ "type": "date", "title": "Q", "high": 3 }),
            "question 2 (Q): low, high, lowLabel and highLabel fit only scale",
        ),
        (
            json!({ "type": "time", "title": "Q", "lowLabel": "a" }),
            "question 2 (Q): low, high, lowLabel and highLabel fit only scale",
        ),
        (
            json!({ "type": "paragraph", "title": "Q", "highLabel": "a" }),
            "question 2 (Q): low, high, lowLabel and highLabel fit only scale",
        ),
    ] {
        assert_eq!(
            create(question.clone(), &mut transport),
            refused(message),
            "{question}"
        );
    }
    let unknown = create(json!({ "type": "rating", "title": "Q" }), &mut transport);
    assert!(
        matches!(&unknown, Err(ConnectorError::InvalidInput(m)) if m.contains("rating")),
        "{unknown:?}"
    );
    assert_eq!(
        call("createForm", &json!({ "title": "  " }), &mut transport),
        refused("give the form a title")
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn a_failure_after_the_form_is_made_names_the_form() {
    let refused_body = r#"{"error":{"code":400,"message":"Invalid value"}}"#;
    let mut transport = FakeTransport::answering([(200, CREATED), (400, refused_body)]);
    let answer = call(
        "createForm",
        &json!({ "title": "T", "questions": [{ "type": "text", "title": "Q" }] }),
        &mut transport,
    );
    assert_eq!(
        answer,
        Ok(ToolResponse::error(
            "Google Forms answered 400: Invalid value; the form f1 was made without its description and questions: add them with updateFormInfo and addQuestions"
        ))
    );

    let mut transport = FakeTransport::answering([(200, CREATED), (403, refused_body)]);
    let answer = call(
        "createForm",
        &json!({ "title": "T", "publish": true }),
        &mut transport,
    );
    assert_eq!(
        answer,
        Ok(ToolResponse::error(
            "Google Forms answered 403: Invalid value; the form f1 was made but is not published: call publishForm"
        ))
    );

    let mut transport = FakeTransport::new([
        Ok(response(200, CREATED)),
        Err(HttpError::Transport("reset".into())),
    ]);
    let answer = call(
        "createForm",
        &json!({ "title": "T", "description": "D" }),
        &mut transport,
    );
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("reset") && m.contains("the form f1 was made")),
        "{answer:?}"
    );
}

#[test]
fn get_form_answers_its_questions_and_grids() {
    let mut transport = FakeTransport::answering([(200, FORM)]);
    let answer = call("getForm", &json!({ "formId": "f1" }), &mut transport).unwrap();
    assert_eq!(transport.sent[0].url, FORM_URL);
    assert_eq!(structured_of(&answer), form_view());
}

#[test]
fn get_form_reads_every_kind_of_question() {
    let form = r#"{"formId":"f2","info":{"title":"Kinds"},"items":[
        {"itemId":"p","title":"P","questionItem":{"question":{"textQuestion":{"paragraph":true}}}},
        {"itemId":"c","title":"C","questionItem":{"question":{"choiceQuestion":{"type":"CHECKBOX","options":[{"value":"x"}]}}}},
        {"itemId":"d","title":"D","questionItem":{"question":{"choiceQuestion":{"type":"DROP_DOWN","options":[]}}}},
        {"itemId":"s","title":"S","questionItem":{"question":{"scaleQuestion":{"low":0,"high":10,"lowLabel":"lo","highLabel":"hi"}}}},
        {"itemId":"da","title":"Da","questionItem":{"question":{"dateQuestion":{}}}},
        {"itemId":"t","title":"T","questionItem":{"question":{"timeQuestion":{"duration":true}}}},
        {"itemId":"r","title":"R","questionItem":{"question":{"ratingQuestion":{"ratingScaleLevel":7,"iconType":"STAR"}}}},
        {"itemId":"f","title":"F","questionItem":{"question":{"fileUploadQuestion":{"folderId":"x"}}}},
        {"itemId":"o","title":"O","questionItem":{"question":{}}},
        {"itemId":"cg","title":"CG","questionGroupItem":{"questions":[{"rowQuestion":{"title":"r1"}},{}],
            "grid":{"columns":{"type":"CHECKBOX","options":[{"value":"y"}]}}}},
        {"itemId":"g","title":"G","questionGroupItem":{"questions":[]}},
        {"itemId":"pb","title":"Page 2","pageBreakItem":{}}
    ]}"#;
    let mut transport = FakeTransport::answering([(200, form)]);
    let answer = call("getForm", &json!({ "formId": "f2" }), &mut transport).unwrap();
    assert_eq!(
        structured_of(&answer),
        json!({
            "formId": "f2", "title": "Kinds",
            "questions": [
                { "id": "p", "title": "P", "type": "paragraph", "required": false },
                { "id": "c", "title": "C", "type": "checkboxes", "required": false, "options": ["x"] },
                { "id": "d", "title": "D", "type": "dropdown", "required": false, "options": [] },
                { "id": "s", "title": "S", "type": "scale", "required": false, "low": 0, "high": 10, "lowLabel": "lo", "highLabel": "hi" },
                { "id": "da", "title": "Da", "type": "date", "required": false },
                { "id": "t", "title": "T", "type": "time", "required": false },
                { "id": "r", "title": "R", "type": "rating", "required": false, "high": 7 },
                { "id": "f", "title": "F", "type": "fileUpload", "required": false },
                { "id": "o", "title": "O", "type": "other", "required": false },
                { "id": "cg", "title": "CG", "type": "checkboxGrid", "required": false, "options": ["y"], "rows": ["r1", ""] },
                { "id": "g", "title": "G", "type": "grid", "required": false, "rows": [] }
            ]
        })
    );
}

#[test]
fn update_form_info_masks_what_it_changes() {
    let batch = updated(FORM, "[{}]");
    let mut transport = FakeTransport::answering([
        (200, batch.as_str()),
        (200, batch.as_str()),
        (200, batch.as_str()),
    ]);
    for (body, info, mask) in [
        (
            json!({ "formId": "f1", "title": " New ", "description": "D" }),
            json!({ "title": "New", "description": "D" }),
            "title,description",
        ),
        (
            json!({ "formId": "f1", "title": "New" }),
            json!({ "title": "New" }),
            "title",
        ),
        (
            json!({ "formId": "f1", "description": "" }),
            json!({ "description": "" }),
            "description",
        ),
    ] {
        let answer = call("updateFormInfo", &body, &mut transport).unwrap();
        assert_eq!(structured_of(&answer), form_view());
        let sent = transport.body(transport.sent.len() - 1);
        assert_eq!(
            sent,
            json!({ "includeFormInResponse": true, "requests": [{ "updateFormInfo": { "info": info, "updateMask": mask } }] })
        );
    }
    assert_eq!(transport.sent[0].url, BATCH_URL);

    let mut transport = FakeTransport::default();
    assert_eq!(
        call("updateFormInfo", &json!({ "formId": "f1" }), &mut transport),
        refused("give title, description or both")
    );
    assert_eq!(
        call(
            "updateFormInfo",
            &json!({ "formId": "f1", "title": " " }),
            &mut transport
        ),
        refused("a form's title cannot be blank")
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn publish_form_sets_both_flags() {
    let closed = r#"{"formId":"f1","publishSettings":{"publishState":{"isPublished":true}}}"#;
    let unpublished = r#"{"formId":"f1","publishSettings":{"publishState":{}}}"#;
    let mut transport =
        FakeTransport::answering([(200, PUBLISHED), (200, closed), (200, unpublished)]);
    for (n, (body, sent, answer)) in [
        (
            json!({ "formId": "f1", "published": true }),
            json!({ "isPublished": true, "isAcceptingResponses": true }),
            json!({ "formId": "f1", "published": true, "acceptingResponses": true }),
        ),
        (
            json!({ "formId": "f1", "published": true, "acceptingResponses": false }),
            json!({ "isPublished": true, "isAcceptingResponses": false }),
            json!({ "formId": "f1", "published": true, "acceptingResponses": false }),
        ),
        (
            json!({ "formId": "f1", "published": false }),
            json!({ "isPublished": false, "isAcceptingResponses": false }),
            json!({ "formId": "f1", "published": false, "acceptingResponses": false }),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let got = call("publishForm", &body, &mut transport).unwrap();
        assert_eq!(
            transport.body(n),
            json!({ "publishSettings": { "publishState": sent } })
        );
        assert_eq!(structured_of(&got), answer);
    }

    let mut transport = FakeTransport::default();
    let answer = call(
        "publishForm",
        &json!({ "formId": "f1", "published": false, "acceptingResponses": true }),
        &mut transport,
    );
    assert!(
        matches!(&answer, Err(ConnectorError::InvalidInput(m)) if m.contains("only while it is published")),
        "{answer:?}"
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn a_legacy_form_has_no_publish_state() {
    let legacy = r#"{"formId":"old","info":{"title":"Old"},"items":[]}"#;
    let mut transport = FakeTransport::answering([(200, legacy)]);
    let answer = call("getForm", &json!({ "formId": "old" }), &mut transport).unwrap();
    assert_eq!(
        structured_of(&answer),
        json!({ "formId": "old", "title": "Old", "questions": [] })
    );
}

#[test]
fn an_unreadable_answer_is_an_error_of_the_call() {
    let mut transport = FakeTransport::answering([(200, "not json")]);
    let answer = call("getForm", &json!({ "formId": "f1" }), &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("Google Forms sent an answer that could not be read")),
        "{answer:?}"
    );
}
