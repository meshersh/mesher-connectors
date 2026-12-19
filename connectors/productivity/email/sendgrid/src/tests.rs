// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

#![expect(
    clippy::unreadable_literal,
    reason = "ids and timestamps written as SendGrid writes them"
)]

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::*;
use crate::sendgrid::{NameOrId, next_token};

mod campaigns;
mod contacts;
mod mail;
mod stats;
mod suppressions;

pub(crate) const API: &str = "https://api.sendgrid.com";

/// The tools, by name, in the manifest's order.
const TOOLS: [&str; 13] = [
    "sendEmail",
    "findTemplates",
    "getMarketingSetup",
    "saveContacts",
    "findContacts",
    "removeContacts",
    "getContactJob",
    "createSingleSend",
    "scheduleSingleSend",
    "listSingleSends",
    "getEmailStats",
    "findSuppressions",
    "removeSuppression",
];

pub(crate) const LIST: &str = "ca7a3796-e8a8-4029-9ccb-df8937940562";
pub(crate) const LIST2: &str = "f2fe66a1-43f3-4e3a-87b1-c6a600d805f0";
pub(crate) const SEGMENT: &str = "c8c2b9b2-8f4c-4c3a-9e1a-2b6c7c4d5e6f";
pub(crate) const SINGLE_SEND: &str = "27c21bbf-a12c-440b-b8bf-c526975328ca";

/// A transport answering 200 with each body in turn.
pub(crate) fn answering(bodies: &[String]) -> FakeTransport {
    FakeTransport::answering(bodies.iter().map(|body| (200, body.as_str())))
}

/// `SendGrid`'s refusal of a wrong key, as the API really sends it.
pub(crate) const UNAUTHORIZED: &str = r#"{"errors":[{"field":null,"message":"unauthorized"}]}"#;

/// What the tools say about [`UNAUTHORIZED`].
pub(crate) const UNAUTHORIZED_TEXT: &str = "SendGrid answered 401: unauthorized (the API key is wrong or revoked: create one in SendGrid under Settings > API Keys and log in again)";

/// `SendGrid`'s refusal of a key without the scope, as the API sends it.
pub(crate) const FORBIDDEN: &str = r#"{"errors":[{"field":null,"message":"access forbidden"}]}"#;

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

/// The structured answer of a call that succeeds.
pub(crate) fn ok(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    structured_of(&call(tool, body, transport).expect("an answer"))
}

/// The text of a tool error.
pub(crate) fn error_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    let answer = answer.expect("a tool answer");
    assert!(answer.is_error, "{answer:?}");
    let blocks: Value = serde_json::from_str(&answer.content).unwrap();
    blocks[0]["text"].as_str().unwrap().to_owned()
}

/// The message of an `InvalidInput`.
pub(crate) fn invalid_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

/// Asserts `tool` refuses `body` before sending, saying `expected`.
pub(crate) fn refuses(tool: &str, body: &Value, expected: &str) {
    let mut transport = FakeTransport::default();
    let message = invalid_of(call(tool, body, &mut transport));
    assert!(message.contains(expected), "{tool} {body}: {message}");
    assert_eq!(transport.sent.len(), 0, "{tool} {body} sent nothing");
}

/// The method and path of every request sent.
pub(crate) fn sent(transport: &FakeTransport) -> Vec<String> {
    transport
        .sent
        .iter()
        .map(|sent| {
            let method = format!("{:?}", sent.method).to_uppercase();
            format!("{method} {}", sent.url.trim_start_matches(API))
        })
        .collect()
}

/// Runs `tool` once for each answer in `bodies`, failing at that step: every
/// request's refusal stops the tool with `SendGrid`'s answer.
pub(crate) fn fails_at_every_step(tool: &str, body: &Value, bodies: &[String]) {
    for step in 0..bodies.len() {
        let mut answers: Vec<(u16, &str)> = bodies[..step]
            .iter()
            .map(|body| (200, body.as_str()))
            .collect();
        answers.push((500, ""));
        let mut transport = FakeTransport::answering(answers);
        let text = error_of(call(tool, body, &mut transport));
        assert!(
            text.contains("SendGrid answered 500"),
            "{tool} failing at step {step}: {text}"
        );
        assert_eq!(
            transport.sent.len(),
            step + 1,
            "{tool} stops at step {step}"
        );
    }
}

#[test]
fn requests_ask_for_json_and_leave_the_key_to_the_host() {
    let mut transport = answering(&[json!({ "id": "job", "status": "pending" }).to_string()]);
    call("getContactJob", &json!({ "jobId": "job" }), &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/v3/marketing/contacts/imports/job")
    );
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(transport.header(0, "authorization").is_none());
}

#[test]
fn the_region_and_base_url_inputs_move_every_request() {
    let job = json!({ "id": "job" }).to_string();
    for (pairs, base) in [
        (vec![("region", "eu")], EU_BASE_URL),
        (vec![("region", " EU ")], EU_BASE_URL),
        (vec![("region", "global")], DEFAULT_BASE_URL),
        (vec![("region", "")], DEFAULT_BASE_URL),
        (
            vec![("region", "eu"), ("base_url", "https://api.sendgrid.com/")],
            EU_BASE_URL,
        ),
        (
            vec![("region", "eu"), ("base_url", "https://proxy.test/")],
            "https://proxy.test",
        ),
        (
            vec![("base_url", "https://proxy.test")],
            "https://proxy.test",
        ),
    ] {
        let settings = FakeSettings::new(pairs.clone());
        let mut transport = FakeTransport::answering([(200, job.as_str())]);
        let body = json!({ "jobId": "job" });
        finish(run(
            &request("getContactJob", &body),
            &mut transport,
            &settings,
        ))
        .unwrap();
        assert_eq!(
            transport.sent[0].url,
            format!("{base}/v3/marketing/contacts/imports/job"),
            "{pairs:?}"
        );
    }
    let settings = FakeSettings::new([("region", "us")]);
    let mut transport = FakeTransport::default();
    let answer = finish(run(
        &request("getContactJob", &json!({ "jobId": "job" })),
        &mut transport,
        &settings,
    ));
    assert!(invalid_of(answer).contains("region input must be global or eu"));
}

#[test]
fn unknown_tools_and_bad_bodies_are_refused() {
    let mut transport = FakeTransport::default();
    assert_eq!(
        call("nope", &json!({}), &mut transport),
        Err(ConnectorError::NotFound("no tool nope".into()))
    );
    let message = invalid_of(call("getContactJob", &json!({}), &mut transport));
    assert!(
        message.starts_with("body: missing field `jobId`"),
        "{message}"
    );
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn every_tool_is_named() {
    for name in TOOLS {
        assert!(name.parse::<Tool>().is_ok(), "{name}");
    }
}

#[test]
fn refusals_quote_sendgrid() {
    for (status, body, text) in [
        (401, UNAUTHORIZED, UNAUTHORIZED_TEXT),
        (
            403,
            FORBIDDEN,
            "SendGrid answered 403: access forbidden (the API key lacks the permission this needs, or is not a valid key: give it access under Settings > API Keys; an EU regional subuser sets the region input to eu)",
        ),
        (
            400,
            r#"{"errors":[{"field":"from.email","message":"The from address does not match a verified Sender Identity.","help":null},{"field":"null","message":"invalid request"},{"message":"no field"}]}"#,
            "SendGrid answered 400: from.email: The from address does not match a verified Sender Identity.; invalid request; no field",
        ),
        (
            429,
            r#"{"errors":[{"field":null,"message":"too many requests"}]}"#,
            "SendGrid answered 429: too many requests (rate limited: SendGrid limits each endpoint; try again shortly)",
        ),
        (
            404,
            r#"{"message":"resource not found"}"#,
            "SendGrid answered 404: resource not found",
        ),
        (
            500,
            r#"{"status":500}"#,
            r#"SendGrid answered 500: {"status":500}"#,
        ),
        (
            502,
            "<html><body>502 Bad Gateway</body></html>",
            "SendGrid answered 502",
        ),
        (503, " Unavailable \n", "SendGrid answered 503: Unavailable"),
        (504, "", "SendGrid answered 504"),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        let answer = call("getContactJob", &json!({ "jobId": "job" }), &mut transport);
        assert_eq!(error_of(answer), text);
    }
}

#[test]
fn unreadable_answers_and_failed_requests_are_errors_of_the_call() {
    let mut transport = FakeTransport::answering([(200, "not json")]);
    let answer = call("getContactJob", &json!({ "jobId": "job" }), &mut transport);
    let Err(ConnectorError::Upstream(message)) = answer else {
        panic!("{answer:?}");
    };
    assert!(
        message.starts_with("SendGrid sent an answer that could not be read"),
        "{message}"
    );
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let answer = call("findTemplates", &json!({}), &mut transport);
    assert_eq!(
        answer,
        Err(ConnectorError::Upstream(
            "SendGrid sent a page without result".into()
        ))
    );
    let mut transport = FakeTransport::new([Err(HttpError::Transport("down".into()))]);
    let answer = call("getContactJob", &json!({ "jobId": "job" }), &mut transport);
    assert_eq!(
        answer,
        Err(ConnectorError::Upstream("request failed: down".into()))
    );
    let mut transport = FakeTransport::new([Err(HttpError::Transport("down".into()))]);
    let body = json!({ "emails": ["ada@example.com"] });
    let answer = call("findContacts", &body, &mut transport);
    assert!(
        matches!(answer, Err(ConnectorError::Upstream(_))),
        "{answer:?}"
    );
}

#[test]
fn next_page_tokens_come_from_the_next_link() {
    for (page, token) in [
        (
            json!({ "_metadata": { "next": "https://api.sendgrid.com/v3/templates?page_size=50&page_token=ab%2Fc+d%zz%4" } }),
            Some("ab/c d%zz%4"),
        ),
        (
            json!({ "_metadata": { "next": "https://api.sendgrid.com/v3/x?page_token=" } }),
            None,
        ),
        (
            json!({ "_metadata": { "next": "https://api.sendgrid.com/v3/x?page_size=5" } }),
            None,
        ),
        (
            json!({ "_metadata": { "next": "https://api.sendgrid.com/v3/x" } }),
            None,
        ),
        (json!({ "_metadata": { "self": "x" } }), None),
        (json!({ "_metadata": { "next": null } }), None),
        (json!({}), None),
    ] {
        assert_eq!(next_token(&page).as_deref(), token, "{page}");
    }
}

#[test]
fn names_and_ids_match_items() {
    let list = json!({ "id": LIST, "name": "Newsletter" });
    assert!(NameOrId::Name(" newsletter ".into()).matches(&list, &["name"]));
    assert!(NameOrId::Name(LIST.to_uppercase()).matches(&list, &["name"]));
    assert!(!NameOrId::Name("Other".into()).matches(&list, &["name"]));
    let sender = json!({ "id": 1234, "from_email": "news@example.com", "nickname": "News" });
    assert!(NameOrId::Id(1234).matches(&sender, &["from_email"]));
    assert!(NameOrId::Name("News".into()).matches(&sender, &["from_email", "nickname"]));
    assert!(!NameOrId::Name("x".into()).matches(&json!({ "id": null }), &["name"]));
    assert!(NameOrId::Name(LIST.into()).is_uuid());
    assert!(!NameOrId::Name("ca7a3796-e8a8-4029-9ccb-df893794056z".into()).is_uuid());
    assert!(!NameOrId::Name("ca7a3796xe8a8-4029-9ccb-df8937940562".into()).is_uuid());
    assert!(!NameOrId::Id(1).is_uuid());
}

#[test]
fn every_tool_refuses_a_body_it_does_not_take() {
    for name in TOOLS {
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(name, &json!({ "bogus": 1 }), &mut transport));
        assert!(message.starts_with("body: "), "{name}: {message}");
    }
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = SendGrid::call_tool(request("getMarketingSetup", &json!({})));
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
        json!([DEFAULT_BASE_URL, EU_BASE_URL])
    );
    assert_eq!(manifest["auth"]["schemes"], json!([{ "type": "bearer" }]));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://sendgrid/sendgrid-email/SKILL.md"));
    let skill = SendGrid::skills()
        .read("skill://sendgrid-email/SKILL.md")
        .expect("the skill");
    let tools = manifest["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, TOOLS);
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(
            skill.contains(&format!("### {name}")),
            "the skill shows {name}"
        );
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

#[test]
fn a_404_is_an_answer_only_where_absence_is_one() {
    let mut transport =
        FakeTransport::answering([(404, r#"{"errors":[{"message":"not found"}]}"#)]);
    let answer = call("getContactJob", &json!({ "jobId": "x" }), &mut transport);
    assert_eq!(error_of(answer), "SendGrid answered 404: not found");
}
