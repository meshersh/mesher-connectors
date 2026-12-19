// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::HttpError;
use serde_json::{Value, json};

use super::*;

mod comments;
mod insights;
mod messenger;
mod pages;
mod posts;

pub(crate) const PAGE: &str = "104729381234567";
pub(crate) const POST: &str = "104729381234567_122101234567890123";
pub(crate) const COMMENT: &str = "122101234567890123_987654321098765";
pub(crate) const PAGE_TOKEN: &str = r#"{"access_token":"EAAPage","id":"104729381234567"}"#;

const TOOLS: [&str; 9] = [
    "listPages",
    "listPosts",
    "publishPost",
    "managePost",
    "listComments",
    "manageComment",
    "getInsights",
    "listConversations",
    "sendMessage",
];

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

/// The structured answer of a call that worked.
pub(crate) fn answer_of(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    let answer = call(tool, body, transport).expect("the call");
    structured_of(&answer)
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

/// Asserts that `tool` refuses `body` before sending anything, saying
/// `needle`.
pub(crate) fn refuses(tool: &str, body: &Value, needle: &str) {
    let mut transport = FakeTransport::default();
    let answer = call(tool, body, &mut transport);
    assert!(refused(&answer, needle), "{tool} {body}: {answer:?}");
    assert_eq!(transport.sent.len(), 0, "{tool} {body} sent nothing");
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

/// The method and path of the `n`th request, without the query.
pub(crate) fn sent(transport: &FakeTransport, n: usize) -> String {
    let request = &transport.sent[n];
    let path = request
        .url
        .split_once('?')
        .map_or(request.url.as_str(), |(path, _)| path);
    format!("{:?} {path}", request.method)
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
    let sent = FacebookPages::call_tool(request("listPages", &json!({})));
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
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://facebook-pages/page-manager/SKILL.md"));
    let skill = FacebookPages::skills()
        .read("skill://page-manager/SKILL.md")
        .expect("the skill");
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOLS.len());
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(TOOLS.contains(&name), "{name}");
        assert!(tool["inputSchema"]["examples"].is_array(), "{name}");
        assert!(tool["outputSchema"]["examples"].is_array(), "{name}");
        assert_eq!(tool["annotations"].as_object().unwrap().len(), 4, "{name}");
        assert!(
            skill.contains(&format!("### {name}")),
            "the skill shows {name}"
        );
    }
}

#[test]
fn every_tool_refuses_unknown_input() {
    for tool in TOOLS {
        refuses(tool, &json!({ "bogus": 1 }), "bogus");
    }
}

#[test]
fn the_api_version_and_base_url_come_from_the_inputs() {
    let settings = FakeSettings::new([
        ("api_version", "v26.0"),
        ("base_url", "https://graph.example.test/"),
    ]);
    let api = Api::new(&settings).unwrap();
    assert_eq!(api.base, "https://graph.example.test/v26.0");
    let api = Api::new(&FakeSettings::default()).unwrap();
    assert_eq!(api.base, "https://graph.facebook.com/v27.0");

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
fn ids_must_be_graph_ids() {
    for good in ["1", POST, " 104729381234567 "] {
        assert!(graph_id(good, "x").is_ok(), "{good}");
    }
    let long = "1".repeat(65);
    for bad in [
        "",
        "abc",
        "12/34",
        "_1",
        "1_",
        "1__2",
        "t_123",
        long.as_str(),
    ] {
        refuses("listPosts", &json!({ "pageId": bad }), "pageId");
    }
}

#[test]
fn times_take_unix_seconds_or_iso_8601() {
    let time = |value: Value| serde_json::from_value::<Time>(value).unwrap();
    assert_eq!(time(json!(1_798_092_000)).seconds("x"), Ok(1_798_092_000));
    assert_eq!(
        time(json!(" 2026-12-24T07:00:00+01:00 ")).seconds("x"),
        Ok(1_798_092_000)
    );
    for bad in [json!(-1), json!("tomorrow")] {
        let err = time(bad).seconds("scheduledTime").expect_err("refused");
        assert!(format!("{err:?}").contains("scheduledTime"), "{err:?}");
    }
}

#[test]
fn refusals_say_what_graph_answered() {
    let cases = [
        (
            r#"{"error":{"message":"Invalid OAuth access token - Cannot parse access token","type":"OAuthException","code":190,"fbtrace_id":"A"}}"#,
            "Facebook answered 401: Invalid OAuth access token - Cannot parse access token (code 190)",
        ),
        (
            r#"{"error":{"message":"Invalid parameter","code":100,"error_subcode":1363026,"error_user_title":"Scheduled time out of range","error_user_msg":"Pick a time 10 minutes to 30 days ahead."}}"#,
            "Facebook answered 401: Invalid parameter (code 100, subcode 1363026) — Scheduled time out of range: Pick a time 10 minutes to 30 days ahead.",
        ),
        (
            r#"{"error":{"message":"Something broke","error_user_title":""}}"#,
            "Facebook answered 401: Something broke",
        ),
        (
            "upstream timeout",
            "Facebook answered 401: upstream timeout",
        ),
    ];
    for (body, said) in cases {
        let mut transport = FakeTransport::answering([(401, body)]);
        let answer = call("listPages", &json!({}), &mut transport).unwrap();
        assert_eq!(error_of(&answer), said);
    }
}

#[test]
fn a_failed_request_or_an_unreadable_answer_is_an_error_of_the_call() {
    let body = json!({ "pageId": PAGE });
    let mut transport = FakeTransport::new([Err(HttpError::Transport("offline".into()))]);
    let answer = call("listPosts", &body, &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("offline")),
        "{answer:?}"
    );

    let mut transport = FakeTransport::new([Ok(response(200, "<html>"))]);
    let answer = call("listPosts", &body, &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("could not be read")),
        "{answer:?}"
    );
}

#[test]
fn every_page_tool_acts_with_the_page_token() {
    let mut transport = FakeTransport::answering([(
        403,
        r#"{"error":{"message":"(#200) Requires pages_read_engagement","code":200}}"#,
    )]);
    let answer = call("listPosts", &json!({ "pageId": PAGE }), &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "Facebook answered 403: (#200) Requires pages_read_engagement (code 200)"
    );
    assert_eq!(
        sent(&transport, 0),
        "Get https://graph.facebook.com/v27.0/104729381234567"
    );
    assert_eq!(
        param(&transport, 0, "fields").as_deref(),
        Some("access_token")
    );
    assert_eq!(param(&transport, 0, "access_token"), None);
    assert_eq!(transport.sent.len(), 1);

    // A pasted Page token gets no token back and is used as it is.
    let mut transport = FakeTransport::answering([
        (200, r#"{"id":"104729381234567","access_token":""}"#),
        (200, r#"{"data":[]}"#),
    ]);
    answer_of("listPosts", &json!({ "pageId": PAGE }), &mut transport);
    assert_eq!(param(&transport, 1, "access_token"), None);
}

#[test]
fn a_change_graph_does_not_confirm_is_a_tool_error() {
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"success":false}"#)]);
    let body = json!({ "pageId": PAGE, "postId": POST, "action": "delete" });
    let answer = call("managePost", &body, &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "Facebook answered without success: nothing changed"
    );
}

/// A working call of each tool, with the answers of its requests in order.
fn scenarios() -> Vec<(&'static str, Value, Vec<&'static str>)> {
    let ok = r#"{"success":true}"#;
    let empty = r#"{"data":[]}"#;
    let posts = r#"{"data":[{"id":"104729381234567_1"}]}"#;
    vec![
        ("listPages", json!({}), vec![empty]),
        (
            "listPosts",
            json!({ "pageId": PAGE }),
            vec![PAGE_TOKEN, empty],
        ),
        (
            "publishPost",
            json!({ "pageId": PAGE, "message": "Hi" }),
            vec![PAGE_TOKEN, r#"{"id":"1_2"}"#],
        ),
        (
            "publishPost",
            json!({ "pageId": PAGE, "photoUrls": ["https://a.test/1.jpg"] }),
            vec![PAGE_TOKEN, r#"{"id":"3","post_id":"1_3"}"#],
        ),
        (
            "publishPost",
            json!({ "pageId": PAGE, "photoUrls": ["https://a.test/1.jpg", "https://a.test/2.jpg"] }),
            vec![
                PAGE_TOKEN,
                r#"{"id":"3"}"#,
                r#"{"id":"4"}"#,
                r#"{"id":"1_5"}"#,
            ],
        ),
        (
            "managePost",
            json!({ "pageId": PAGE, "postId": POST, "action": "edit", "message": "x" }),
            vec![PAGE_TOKEN, ok],
        ),
        (
            "listComments",
            json!({ "pageId": PAGE, "objectId": POST }),
            vec![PAGE_TOKEN, empty],
        ),
        (
            "listComments",
            json!({ "pageId": PAGE }),
            vec![PAGE_TOKEN, posts, empty],
        ),
        (
            "manageComment",
            json!({ "pageId": PAGE, "commentId": COMMENT, "action": "reply", "message": "x" }),
            vec![PAGE_TOKEN, r#"{"id":"9_9"}"#],
        ),
        (
            "manageComment",
            json!({ "pageId": PAGE, "commentId": COMMENT, "action": "hide" }),
            vec![PAGE_TOKEN, ok],
        ),
        (
            "manageComment",
            json!({ "pageId": PAGE, "commentId": COMMENT, "action": "delete" }),
            vec![PAGE_TOKEN, ok],
        ),
        (
            "getInsights",
            json!({ "pageId": PAGE }),
            vec![PAGE_TOKEN, empty],
        ),
        (
            "listConversations",
            json!({ "pageId": PAGE }),
            vec![PAGE_TOKEN, empty],
        ),
        (
            "sendMessage",
            json!({ "pageId": PAGE, "recipientId": "7", "text": "x" }),
            vec![PAGE_TOKEN, r#"{"message_id":"m_1"}"#],
        ),
    ]
}

/// Every request each tool makes, failing in turn: each failure stops the
/// tool with what went wrong.
#[test]
fn every_request_can_fail() {
    let scenarios = scenarios();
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
            let answer = call(tool, &input, &mut FakeTransport::new(refused)).unwrap();
            assert_eq!(
                error_of(&answer),
                "Facebook answered 500: down",
                "{tool} with request {at} refused"
            );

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
