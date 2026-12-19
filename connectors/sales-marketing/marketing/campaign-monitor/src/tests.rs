// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::*;

mod campaigns;
mod clients;
mod subscribers;
mod transactional;

pub(crate) const API: &str = "https://api.createsend.com/api/v3.3";

/// The tools, by name, in the manifest's order.
const TOOLS: [&str; 13] = [
    "getClient",
    "getList",
    "createList",
    "createSegment",
    "findSubscribers",
    "saveSubscriber",
    "removeSubscriber",
    "listCampaigns",
    "createCampaign",
    "sendCampaign",
    "getCampaignReport",
    "sendTransactionalEmail",
    "getTransactionalEmails",
];

pub(crate) const CLIENT: &str = "4a397ccaaa55eb4e6aa1221e1e2d7122";
pub(crate) const CLIENT2: &str = "a206def0582eec7dae47d937a4109cb2";
pub(crate) const LIST: &str = "a58ee1d3039b8bec838e6d1482a8a965";
pub(crate) const SEGMENT: &str = "46aa5e01fd43381863d4e42cf277d3a9";
pub(crate) const CAMPAIGN: &str = "fc0ce7105baeaf97f47c99be31d02a91";
pub(crate) const SMART: &str = "1e654df2-f484-11e4-970c-6c4008bc7468";

/// `GET /clients.json` of an account with one client.
pub(crate) fn one_client() -> String {
    json!([{ "ClientID": CLIENT, "Name": "Acme Coffee" }]).to_string()
}

/// `GET /clients.json` of an agency account.
pub(crate) fn two_clients() -> String {
    json!([
        { "ClientID": CLIENT, "Name": "Acme Coffee" },
        { "ClientID": CLIENT2, "Name": "Bolt Bikes" },
    ])
    .to_string()
}

/// A transport answering 200 with each body in turn.
pub(crate) fn answering(bodies: &[String]) -> FakeTransport {
    FakeTransport::answering(bodies.iter().map(|body| (200, body.as_str())))
}

/// Campaign Monitor's refusal of a dummy OAuth token, as the API really
/// sends it.
pub(crate) const INVALID_TOKEN: &str = r#"{"Code":120,"Message":"Invalid OAuth Token"}"#;

/// What the tools say about [`INVALID_TOKEN`].
pub(crate) const INVALID_TOKEN_TEXT: &str = "Campaign Monitor answered 401: Invalid OAuth Token (code 120) (the sign-in expired or was revoked, or the API key is wrong: run mesher campaign-monitor tools auth login)";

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
/// request's refusal stops the tool with Campaign Monitor's answer.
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
            text.contains("Campaign Monitor answered 500"),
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
fn requests_ask_for_json_and_leave_the_credential_to_the_host() {
    let mut transport = answering(&["{}".to_owned(), "{}".into(), "[]".into(), "[]".into()]);
    ok("getList", &json!({ "listId": LIST }), &mut transport);
    assert_eq!(transport.sent[0].url, format!("{API}/lists/{LIST}.json"));
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(transport.header(0, "authorization").is_none());
}

#[test]
fn the_base_url_input_moves_every_request() {
    let settings = FakeSettings::new([("base_url", "https://proxy.test/")]);
    let mut transport = answering(&[
        json!({ "Name": "x", "Recipients": 0 }).to_string(),
        "{}".into(),
    ]);
    let body = json!({ "campaignId": "c1" });
    finish(run(
        &request("getCampaignReport", &body),
        &mut transport,
        &settings,
    ))
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://proxy.test/api/v3.3/campaigns/c1/summary.json"
    );
}

#[test]
fn unknown_tools_and_bad_bodies_are_refused() {
    let mut transport = FakeTransport::default();
    assert_eq!(
        call("nope", &json!({}), &mut transport),
        Err(ConnectorError::NotFound("no tool nope".into()))
    );
    let message = invalid_of(call("getList", &json!({}), &mut transport));
    assert!(
        message.starts_with("body: missing field `listId`"),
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
fn every_tool_refuses_a_body_it_does_not_take() {
    for name in TOOLS {
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(name, &json!({ "bogus": 1 }), &mut transport));
        assert!(message.starts_with("body: "), "{name}: {message}");
    }
}

#[test]
fn refusals_quote_campaign_monitor() {
    for (status, body, text) in [
        (401, INVALID_TOKEN, INVALID_TOKEN_TEXT),
        (
            401,
            r#"{"Code":100,"Message":"Invalid API Key"}"#,
            "Campaign Monitor answered 401: Invalid API Key (code 100) (the sign-in expired or was revoked, or the API key is wrong: run mesher campaign-monitor tools auth login)",
        ),
        (
            403,
            r#"{"Code":403,"Message":"Not allowed for a Non-agency Customer."}"#,
            "Campaign Monitor answered 403: Not allowed for a Non-agency Customer. (code 403) (the sign-in lacks the permission this needs, or the account is not an agency account: sign in again granting it)",
        ),
        (
            400,
            r#"{"Code":277,"Message":"Invalid Segment Rules","ResultData":{"Rules":[{"Code":2705}]}}"#,
            r#"Campaign Monitor answered 400: Invalid Segment Rules (code 277): {"Rules":[{"Code":2705}]}"#,
        ),
        (
            400,
            r#"{"Code":250,"Message":" List title must be unique within a client ","ResultData":null}"#,
            "Campaign Monitor answered 400: List title must be unique within a client (code 250)",
        ),
        (
            404,
            r#"{"Message":"Not found"}"#,
            "Campaign Monitor answered 404: Not found",
        ),
        (
            429,
            r#"{"Code":429,"Message":"Rate limit exceeded"}"#,
            "Campaign Monitor answered 429: Rate limit exceeded (code 429) (rate limited: try again in a few seconds)",
        ),
        (
            500,
            r#"{"status":500}"#,
            r#"Campaign Monitor answered 500: {"status":500}"#,
        ),
        (
            502,
            "<html><body>502 Bad Gateway</body></html>",
            "Campaign Monitor answered 502",
        ),
        (
            503,
            " Unavailable \n",
            "Campaign Monitor answered 503: Unavailable",
        ),
        (504, "", "Campaign Monitor answered 504"),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        let answer = call("getList", &json!({ "listId": LIST }), &mut transport);
        assert_eq!(error_of(answer), text);
    }
}

#[test]
fn unreadable_answers_and_failed_requests_are_errors_of_the_call() {
    let mut transport = FakeTransport::answering([(200, "not json")]);
    let answer = call("getList", &json!({ "listId": LIST }), &mut transport);
    let Err(ConnectorError::Upstream(message)) = answer else {
        panic!("{answer:?}");
    };
    assert!(
        message.starts_with("Campaign Monitor sent an answer that could not be read"),
        "{message}"
    );
    let mut transport = FakeTransport::new([Err(HttpError::Transport("down".into()))]);
    let answer = call("getList", &json!({ "listId": LIST }), &mut transport);
    assert_eq!(
        answer,
        Err(ConnectorError::Upstream("request failed: down".into()))
    );
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = CampaignMonitor::call_tool(request("getClient", &json!({})));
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
    let schemes = &manifest["auth"]["schemes"];
    assert_eq!(schemes[0]["type"], "oauth2");
    assert_eq!(
        schemes[0]["extraAuthParams"],
        json!({ "type": "web_server" })
    );
    assert_eq!(
        schemes[1],
        json!({ "type": "header", "name": "Authorization", "prefix": "Basic " })
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://campaign-monitor/email-campaigns/SKILL.md"));
    let skill = CampaignMonitor::skills()
        .read("skill://email-campaigns/SKILL.md")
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
