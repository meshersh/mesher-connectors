// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::*;

const RESPONSES: &str = r#"{"responses":[
    {"responseId":"r1","lastSubmittedTime":"2026-12-02T09:14:31Z","createTime":"2026-12-02T09:10:00Z",
     "respondentEmail":"sam@example.com","totalScore":3,
     "answers":{
        "zz":{"questionId":"zz","fileUploadAnswers":{"answers":[{"fileId":"d1","fileName":"cv.pdf","mimeType":"application/pdf"}]}},
        "b2":{"questionId":"b2","textAnswers":{"answers":[{"value":"Bad"}]}},
        "a2":{"questionId":"a2","textAnswers":{"answers":[{"value":"Red"},{"value":"Blue"}]}},
        "b1":{"questionId":"b1","textAnswers":{"answers":[{"value":"Good"}]}},
        "a1":{"questionId":"a1","textAnswers":{"answers":[{"value":"Sam"}]}}}},
    {"responseId":"r2"}],
  "nextPageToken":"next"}"#;

#[test]
fn get_responses_keys_answers_by_title_in_form_order() {
    let mut transport = FakeTransport::answering([(200, FORM), (200, RESPONSES)]);
    let answer = call(
        "getResponses",
        &json!({ "formId": "f1", "since": " 2026-12-01T00:00:00Z ", "pageSize": 10, "pageToken": "abc" }),
        &mut transport,
    )
    .unwrap();

    assert_eq!(transport.sent[0].url, FORM_URL);
    assert_eq!(
        transport.sent[1].url,
        "https://forms.googleapis.com/v1/forms/f1/responses?filter=timestamp%20%3E%3D%202026-12-01T00%3A00%3A00Z&pageSize=10&pageToken=abc"
    );
    let page = structured_of(&answer);
    assert_eq!(
        page,
        json!({
            "formId": "f1",
            "responses": [
                {
                    "responseId": "r1", "submittedAt": "2026-12-02T09:14:31Z",
                    "respondentEmail": "sam@example.com", "totalScore": 3.0,
                    "answers": {
                        "Your name": "Sam",
                        "Favorite color": "Red, Blue",
                        "Rate [Food]": "Good",
                        "Rate [Service]": "Bad",
                        "zz": "cv.pdf (d1)"
                    }
                },
                { "responseId": "r2", "answers": {} }
            ],
            "nextPageToken": "next"
        })
    );
    let keys: Vec<&String> = page["responses"][0]["answers"]
        .as_object()
        .unwrap()
        .keys()
        .collect();
    assert_eq!(
        keys,
        [
            "Your name",
            "Favorite color",
            "Rate [Food]",
            "Rate [Service]",
            "zz"
        ]
    );
}

#[test]
fn repeated_and_blank_titles_get_the_question_id() {
    let form = r#"{"formId":"f1","items":[
        {"itemId":"i1","title":"Same","questionItem":{"question":{"questionId":"a","textQuestion":{}}}},
        {"itemId":"i2","title":"Same","questionItem":{"question":{"questionId":"b","textQuestion":{}}}},
        {"itemId":"i3","title":" ","questionItem":{"question":{"questionId":"c","textQuestion":{}}}}]}"#;
    let responses = r#"{"responses":[{"responseId":"r","answers":{
        "a":{"textAnswers":{"answers":[{"value":"1"}]}},
        "b":{"textAnswers":{"answers":[{"value":"2"}]}},
        "c":{}}}]}"#;
    let mut transport = FakeTransport::answering([(200, form), (200, responses)]);
    let answer = call("getResponses", &json!({ "formId": "f1" }), &mut transport).unwrap();
    assert_eq!(
        transport.sent[1].url,
        "https://forms.googleapis.com/v1/forms/f1/responses"
    );
    assert_eq!(
        structured_of(&answer),
        json!({
            "formId": "f1",
            "responses": [{ "responseId": "r", "answers": { "Same": "1", "Same (b)": "2", "(c)": "" } }]
        })
    );
}

#[test]
fn get_responses_refuses_a_bad_filter_or_page_size() {
    let mut transport = FakeTransport::default();
    for since in ["2026-12-01", "2026-12-01T00:00:00+01:00"] {
        let answer = call(
            "getResponses",
            &json!({ "formId": "f1", "since": since }),
            &mut transport,
        );
        assert!(
            matches!(&answer, Err(ConnectorError::InvalidInput(m)) if m.starts_with("since is an RFC 3339 time in UTC")),
            "{answer:?}"
        );
    }
    assert_eq!(
        call(
            "getResponses",
            &json!({ "formId": "f1", "pageSize": 0 }),
            &mut transport
        ),
        refused("pageSize is at least 1")
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}
