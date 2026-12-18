// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::HttpError;
use serde_json::{Value, json};

use super::*;

mod forms;
mod leads;
mod pages;

pub(crate) const PAGE: &str = "104729381234567";
pub(crate) const FORM: &str = "987654321098765";
pub(crate) const PAGE_TOKEN: &str = r#"{"access_token":"EAAPage","id":"104729381234567"}"#;

pub(crate) fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

pub(crate) fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings))
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &FakeSettings::default())
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    assert!(!answer.is_error, "{answer:?}");
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The text of a tool error.
pub(crate) fn error_of(answer: &ToolResponse) -> String {
    assert!(answer.is_error, "{answer:?}");
    let content: Value = serde_json::from_str(&answer.content).unwrap();
    content[0]["text"].as_str().unwrap().to_owned()
}

/// Whether the call failed as invalid input saying `needle`.
pub(crate) fn refused(answer: &Result<ToolResponse, ConnectorError>, needle: &str) -> bool {
    matches!(answer, Err(ConnectorError::InvalidInput(message)) if message.contains(needle))
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap();
            (decode(key), decode(value))
        })
        .collect()
}

/// The path of the `n`th request's URL, without the query.
pub(crate) fn path(transport: &FakeTransport, n: usize) -> String {
    let url = &transport.sent[n].url;
    url.split_once('?')
        .map_or(url.as_str(), |(path, _)| path)
        .to_owned()
}

/// Query parameter `key` of the `n`th request, decoded.
pub(crate) fn param(transport: &FakeTransport, n: usize, key: &str) -> Option<String> {
    let url = &transport.sent[n].url;
    let query = url.split_once('?').map_or("", |(_, query)| query);
    pairs(query)
        .into_iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

/// Form field `key` of the `n`th request's body, decoded.
pub(crate) fn field(transport: &FakeTransport, n: usize, key: &str) -> Option<String> {
    let body = String::from_utf8(transport.sent[n].body.clone()).unwrap();
    pairs(&body)
        .into_iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

#[test]
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = FacebookLeadAds::call_tool(request("listPages", &json!({})));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(
        manifest["permissions"]["http"]["allow"][0],
        DEFAULT_BASE_URL
    );
    let schemes = &manifest["auth"]["schemes"];
    assert_eq!(schemes[0]["type"], "oauth2");
    assert!(
        schemes[0]["authorizationUrl"]
            .as_str()
            .unwrap()
            .contains(DEFAULT_API_VERSION)
    );
    assert_eq!(schemes[1], json!({ "type": "bearer" }));
    let inputs = manifest["inputs"].as_array().unwrap();
    assert!(
        inputs
            .iter()
            .any(|input| input["default"] == DEFAULT_API_VERSION)
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://facebook-lead-ads/lead-ads/SKILL.md"));
    let skill = FacebookLeadAds::skills()
        .read("skill://lead-ads/SKILL.md")
        .expect("the skill");
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(tool["inputSchema"]["examples"].is_array(), "{name}");
        assert!(tool["outputSchema"]["examples"].is_array(), "{name}");
        assert!(
            skill.contains(&format!("### {name}")),
            "the skill shows {name}"
        );
    }
}

#[test]
fn every_tool_refuses_unknown_input() {
    for tool in [
        "listPages",
        "listForms",
        "getLeads",
        "getLead",
        "createForm",
        "setFormStatus",
        "leadWebhook",
    ] {
        let answer = call(tool, &json!({ "nope": 1 }), &mut FakeTransport::default());
        assert!(refused(&answer, "nope"), "{tool}: {answer:?}");
    }
}

#[test]
fn the_api_version_base_url_and_app_id_come_from_the_inputs() {
    let settings = FakeSettings::new([
        ("api_version", "v26.0"),
        ("base_url", "https://graph.example.test/"),
        ("client_id", "42"),
    ]);
    let api = Api::new(&settings).unwrap();
    assert_eq!(api.base, "https://graph.example.test/v26.0");
    assert_eq!(api.app_id.as_deref(), Some("42"));

    let settings = FakeSettings::new([("app_id", "7"), ("client_id", "42")]);
    let api = Api::new(&settings).unwrap();
    assert_eq!(api.base, "https://graph.facebook.com/v27.0");
    assert_eq!(api.app_id.as_deref(), Some("7"));

    for bad in ["27.0", "v27", "v27.", "vx.0", "v.0"] {
        let settings = FakeSettings::new([("api_version", bad)]);
        let answer = call_with(
            "listPages",
            &json!({}),
            &mut FakeTransport::default(),
            &settings,
        );
        assert!(refused(&answer, "api_version"), "{bad}: {answer:?}");
    }
}

#[test]
fn ids_must_be_numeric() {
    for bad in ["", "abc", "12/34", "1234567890123456789012345678901234"] {
        let answer = call(
            "getLead",
            &json!({ "leadId": bad }),
            &mut FakeTransport::default(),
        );
        assert!(refused(&answer, "leadId"), "{bad:?}: {answer:?}");
    }
}

#[test]
fn refusals_say_what_graph_answered() {
    let cases = [
        (
            r#"{"error":{"message":"Invalid OAuth access token - Cannot parse access token","type":"OAuthException","code":190,"fbtrace_id":"A"}}"#,
            "Facebook answered 400: Invalid OAuth access token - Cannot parse access token (code 190)",
        ),
        (
            r#"{"error":{"message":"Invalid parameter","code":100,"error_subcode":1892040,"error_user_title":"Privacy policy missing","error_user_msg":"Add a link to your privacy policy."}}"#,
            "Facebook answered 400: Invalid parameter (code 100, subcode 1892040) — Privacy policy missing: Add a link to your privacy policy.",
        ),
        (
            r#"{"error":{"message":"Something broke","error_user_title":""}}"#,
            "Facebook answered 400: Something broke",
        ),
        (
            "upstream timeout",
            "Facebook answered 400: upstream timeout",
        ),
    ];
    for (body, said) in cases {
        let mut transport = FakeTransport::answering([(400, body)]);
        let answer = call(
            "getLead",
            &json!({ "leadId": "1", "labels": false }),
            &mut transport,
        )
        .unwrap();
        assert_eq!(error_of(&answer), said);
    }
}

#[test]
fn a_failed_request_or_an_unreadable_answer_is_an_error_of_the_call() {
    let mut transport = FakeTransport::new([Err(HttpError::Transport("offline".into()))]);
    let answer = call("listForms", &json!({ "pageId": PAGE }), &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("offline")),
        "{answer:?}"
    );

    let mut transport = FakeTransport::new([Ok(response(200, "<html>"))]);
    let answer = call("listForms", &json!({ "pageId": PAGE }), &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("could not be read")),
        "{answer:?}"
    );
}

#[test]
fn a_refused_page_token_stops_the_call() {
    let mut transport = FakeTransport::answering([(
        403,
        r#"{"error":{"message":"(#200) Requires pages_read_engagement","code":200}}"#,
    )]);
    let answer = call("listForms", &json!({ "pageId": PAGE }), &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "Facebook answered 403: (#200) Requires pages_read_engagement (code 200)"
    );
    assert_eq!(transport.sent.len(), 1);
}

/// Every request each tool makes, failing in turn: each failure stops the
/// tool with what went wrong.
#[test]
fn every_request_can_fail() {
    let ok = r#"{"success":true}"#;
    let lead = r#"{"id":"11","form_id":"987654321098765"}"#;
    let leads = r#"{"data":[{"id":"11","form_id":"987654321098765"}]}"#;
    let apps = r#"{"data":[{"id":"1","subscribed_fields":["leadgen"]}]}"#;
    let page = r#"{"data":[{"id":"104729381234567","access_token":"EAAOne"}]}"#;
    let scenarios: Vec<(&str, Value, Vec<&str>)> = vec![
        ("listPages", json!({}), vec![page, r#"{"data":[]}"#]),
        (
            "listForms",
            json!({ "pageId": PAGE }),
            vec![PAGE_TOKEN, r#"{"data":[]}"#],
        ),
        (
            "listForms",
            json!({ "pageId": PAGE, "formId": FORM }),
            vec![PAGE_TOKEN, r#"{"id":"1"}"#],
        ),
        (
            "getLeads",
            json!({ "formId": FORM, "pageId": PAGE }),
            vec![PAGE_TOKEN, leads, "{}"],
        ),
        (
            "getLead",
            json!({ "leadId": "11", "pageId": PAGE }),
            vec![PAGE_TOKEN, lead, "{}"],
        ),
        (
            "createForm",
            json!({ "pageId": PAGE, "name": "X", "questions": [{ "type": "EMAIL" }] }),
            vec![PAGE_TOKEN, r#"{"id":"1"}"#],
        ),
        (
            "setFormStatus",
            json!({ "formId": FORM, "pageId": PAGE, "status": "ACTIVE" }),
            vec![PAGE_TOKEN, ok],
        ),
        (
            "leadWebhook",
            json!({ "pageId": PAGE, "subscribe": true, "appId": "2" }),
            vec![PAGE_TOKEN, apps, ok],
        ),
        (
            "leadWebhook",
            json!({ "pageId": PAGE, "subscribe": false, "appId": "1" }),
            vec![PAGE_TOKEN, apps, ok],
        ),
    ];
    let good = |bodies: &[&str]| -> Vec<Result<Response, HttpError>> {
        bodies.iter().map(|body| Ok(response(200, body))).collect()
    };
    for (tool, input, answers) in scenarios {
        let answer = call(tool, &input, &mut FakeTransport::new(good(&answers)));
        assert!(
            answer.as_ref().is_ok_and(|answer| !answer.is_error),
            "{tool}: {answer:?}"
        );
        for at in 0..answers.len() {
            let mut refused = good(&answers[..at]);
            refused.push(Ok(response(500, "down")));
            refused.extend(good(&answers[at + 1..]));
            let answer = call(tool, &input, &mut FakeTransport::new(refused)).unwrap();
            // A refused label lookup is skipped; a Page whose forms are
            // refused says so in formsError.
            let kept =
                (tool.starts_with("getLead") || tool == "listPages") && at == answers.len() - 1;
            assert_eq!(answer.is_error, !kept, "{tool} with request {at} refused");

            let mut failed = good(&answers[..at]);
            failed.push(Err(HttpError::Transport("offline".into())));
            let answer = call(tool, &input, &mut FakeTransport::new(failed));
            assert!(
                matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("offline")),
                "{tool} with request {at} failed: {answer:?}"
            );
        }
    }
}
