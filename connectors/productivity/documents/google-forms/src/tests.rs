// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::*;

mod forms;
mod questions;
mod responses;

pub(crate) const FORM_URL: &str = "https://forms.googleapis.com/v1/forms/f1";
pub(crate) const BATCH_URL: &str = "https://forms.googleapis.com/v1/forms/f1:batchUpdate";

/// A form with a question, a choice question, a text item and a grid.
pub(crate) const FORM: &str = r#"{
    "formId": "f1",
    "revisionId": "r1",
    "info": {"title": "Survey", "description": "A survey", "documentTitle": "Survey file"},
    "responderUri": "https://docs.google.com/forms/d/e/x/viewform",
    "linkedSheetId": "s1",
    "publishSettings": {"publishState": {"isPublished": true}},
    "items": [
        {"itemId": "q1", "title": "Your name",
         "questionItem": {"question": {"questionId": "a1", "required": true, "textQuestion": {}}}},
        {"itemId": "q2", "title": "Favorite color", "description": "Pick one",
         "questionItem": {"question": {"questionId": "a2", "choiceQuestion": {"type": "RADIO", "shuffle": true,
             "options": [{"value": "Red"}, {"value": "Blue"}, {"isOther": true}]}}}},
        {"itemId": "t1", "title": "Welcome", "textItem": {}},
        {"itemId": "g1", "title": "Rate",
         "questionGroupItem": {"questions": [
             {"questionId": "b1", "required": true, "rowQuestion": {"title": "Food"}},
             {"questionId": "b2", "rowQuestion": {"title": "Service"}}],
           "grid": {"columns": {"type": "RADIO", "options": [{"value": "Good"}, {"value": "Bad"}]}}}}
    ]
}"#;

/// `FORM` as the tools answer it.
pub(crate) fn form_view() -> Value {
    json!({
        "formId": "f1", "title": "Survey", "description": "A survey", "documentTitle": "Survey file",
        "responderUri": "https://docs.google.com/forms/d/e/x/viewform", "linkedSheetId": "s1",
        "published": true, "acceptingResponses": false,
        "questions": [
            { "id": "q1", "title": "Your name", "type": "text", "required": true },
            { "id": "q2", "title": "Favorite color", "description": "Pick one", "type": "multipleChoice",
              "required": false, "options": ["Red", "Blue"], "other": true },
            { "id": "g1", "title": "Rate", "type": "grid", "required": true,
              "options": ["Good", "Bad"], "rows": ["Food", "Service"] }
        ]
    })
}

/// `FORM` as `forms.batchUpdate` answers it, with `replies`.
pub(crate) fn updated(form: &str, replies: &str) -> String {
    format!(r#"{{"form": {form}, "replies": {replies}}}"#)
}

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(
        &request(tool, body),
        transport,
        &FakeSettings::default(),
    ))
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

pub(crate) fn refused(message: &str) -> Result<ToolResponse, ConnectorError> {
    Err(ConnectorError::InvalidInput(message.into()))
}

const NOT_FOUND: &str =
    r#"{"error":{"code":404,"message":"Requested entity was not found.","status":"NOT_FOUND"}}"#;

#[test]
fn every_tool_reports_google_refusing() {
    let error = Ok(ToolResponse::error(
        "Google Forms answered 404: Requested entity was not found.",
    ));
    let questions = json!([{ "type": "text", "title": "Name" }]);
    for (tool, body, answers) in [
        (
            "createForm",
            json!({ "title": "T" }),
            vec![(404, NOT_FOUND)],
        ),
        ("getForm", json!({ "formId": "f1" }), vec![(404, NOT_FOUND)]),
        (
            "addQuestions",
            json!({ "formId": "f1", "questions": questions }),
            vec![(404, NOT_FOUND)],
        ),
        (
            "addQuestions",
            json!({ "formId": "f1", "questions": questions }),
            vec![(200, FORM), (404, NOT_FOUND)],
        ),
        (
            "updateFormInfo",
            json!({ "formId": "f1", "title": "T" }),
            vec![(404, NOT_FOUND)],
        ),
        (
            "updateQuestion",
            json!({ "formId": "f1", "question": "q1", "required": false }),
            vec![(404, NOT_FOUND)],
        ),
        (
            "updateQuestion",
            json!({ "formId": "f1", "question": "q1", "required": false }),
            vec![(200, FORM), (404, NOT_FOUND)],
        ),
        (
            "deleteQuestion",
            json!({ "formId": "f1", "question": "q1" }),
            vec![(404, NOT_FOUND)],
        ),
        (
            "deleteQuestion",
            json!({ "formId": "f1", "question": "q1" }),
            vec![(200, FORM), (404, NOT_FOUND)],
        ),
        (
            "publishForm",
            json!({ "formId": "f1", "published": true }),
            vec![(404, NOT_FOUND)],
        ),
        (
            "getResponses",
            json!({ "formId": "f1" }),
            vec![(404, NOT_FOUND)],
        ),
        (
            "getResponses",
            json!({ "formId": "f1" }),
            vec![(200, FORM), (404, NOT_FOUND)],
        ),
    ] {
        let mut transport = FakeTransport::answering(answers);
        assert_eq!(call(tool, &body, &mut transport), error, "{tool} {body}");
    }
}

#[test]
fn unknown_fields_are_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    for tool in [
        "createForm",
        "getForm",
        "addQuestions",
        "updateFormInfo",
        "updateQuestion",
        "deleteQuestion",
        "publishForm",
        "getResponses",
    ] {
        let answer = call(tool, &json!({ "unknown": 1 }), &mut transport);
        assert!(
            matches!(answer, Err(ConnectorError::InvalidInput(_))),
            "{tool}: {answer:?}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn a_form_is_named_by_id_or_edit_link_but_not_by_responder_link() {
    let mut transport = FakeTransport::answering([(200, FORM), (200, FORM)]);
    for form_id in [
        " f1 ",
        "https://docs.google.com/forms/d/f1/edit?usp=sharing",
    ] {
        call("getForm", &json!({ "formId": form_id }), &mut transport).unwrap();
    }
    assert_eq!(transport.sent[0].url, FORM_URL);
    assert_eq!(transport.sent[1].url, FORM_URL);

    let mut transport = FakeTransport::default();
    let responder = call(
        "getForm",
        &json!({ "formId": "https://docs.google.com/forms/d/e/1FAIpQ/viewform" }),
        &mut transport,
    );
    assert!(
        matches!(&responder, Err(ConnectorError::InvalidInput(m)) if m.contains("responder link")),
        "{responder:?}"
    );
    for form_id in ["", "  ", "https://docs.google.com/forms/d/"] {
        assert_eq!(
            call("getForm", &json!({ "formId": form_id }), &mut transport),
            refused("give formId: the form id or its edit link"),
            "{form_id:?}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn every_tool_on_a_form_needs_its_id() {
    let mut transport = FakeTransport::default();
    for (tool, body) in [
        ("updateFormInfo", json!({ "formId": " ", "title": "T" })),
        ("publishForm", json!({ "formId": "", "published": true })),
        (
            "addQuestions",
            json!({ "formId": "", "questions": [{ "type": "text", "title": "Q" }] }),
        ),
        (
            "updateQuestion",
            json!({ "formId": "", "question": "q1", "required": true }),
        ),
        ("deleteQuestion", json!({ "formId": "", "question": "q1" })),
        ("getResponses", json!({ "formId": "" })),
    ] {
        assert_eq!(
            call(tool, &body, &mut transport),
            refused("give formId: the form id or its edit link"),
            "{tool}"
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn form_ids_are_encoded_and_the_base_url_is_an_input() {
    let settings = FakeSettings::new([("base_url", "https://proxy.test/")]);
    let mut transport = FakeTransport::answering([(200, FORM)]);
    finish(run(
        &request("getForm", &json!({ "formId": "a b" })),
        &mut transport,
        &settings,
    ))
    .unwrap();
    assert_eq!(transport.sent[0].url, "https://proxy.test/v1/forms/a%20b");
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
}

#[test]
fn a_failed_send_is_an_error_of_the_call() {
    let mut transport = FakeTransport::new([Err(HttpError::Transport("reset".into()))]);
    let answer = call("getForm", &json!({ "formId": "f1" }), &mut transport);
    assert!(
        matches!(answer, Err(ConnectorError::Upstream(_))),
        "{answer:?}"
    );
}

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = GoogleForms::call_tool(request("getForm", &json!({ "formId": "f1" })));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!([DEFAULT_BASE_URL])
    );
    let scheme = &manifest["auth"]["schemes"][0];
    assert_eq!(scheme["type"], "oauth2");
    let scopes: Vec<&str> = scheme["scopes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|scope| scope["name"].as_str().unwrap())
        .collect();
    assert_eq!(scopes, SCOPES);
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://google-forms/forms/SKILL.md"));
    let skill = GoogleForms::skills()
        .read("skill://forms/SKILL.md")
        .expect("the skill");
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 8);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(
            skill.contains(&format!("### {name}")),
            "{name} in the skill"
        );
        assert!(tool["inputSchema"]["examples"].is_array(), "{name}");
        assert!(tool["outputSchema"]["examples"].is_array(), "{name}");
        for hint in [
            "readOnlyHint",
            "destructiveHint",
            "idempotentHint",
            "openWorldHint",
        ] {
            assert!(tool["annotations"][hint].is_boolean(), "{name} {hint}");
        }
    }
}
