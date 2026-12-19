// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

#![expect(
    clippy::unreadable_literal,
    reason = "Instagram ids as Graph sends them"
)]

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::HttpError;
use serde_json::{Value, json};

use super::*;

mod accounts;
mod comments;
mod hashtags;
mod insights;
mod media;
mod publish;

pub(crate) const ACCOUNT: &str = "17841405822304914";
pub(crate) const MEDIA: &str = "17918920912340654";
pub(crate) const COMMENT: &str = "17870913679156914";

/// What `me/assigned_instagram_accounts` answers for a token with one account.
pub(crate) const ONE_ACCOUNT: &str =
    r#"{"data":[{"id":"17841405822304914","username":"examplebakery"}]}"#;

const TOOLS: [&str; 9] = [
    "listAccounts",
    "listMedia",
    "publishPost",
    "manageMedia",
    "listComments",
    "manageComment",
    "getInsights",
    "searchHashtag",
    "lookupAccount",
];

/// A pause that only records how long it was asked to wait.
#[derive(Debug, Default)]
pub(crate) struct Paused(pub Vec<u64>);

impl Pause for Paused {
    fn pause(&mut self, seconds: u64) {
        self.0.push(seconds);
    }
}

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
    pause: &mut Paused,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings, pause))
}

pub(crate) fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(
        tool,
        body,
        transport,
        &FakeSettings::default(),
        &mut Paused::default(),
    )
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

/// The text of the tool error `tool` answers `body` with, given `answers`.
pub(crate) fn tool_error_of(tool: &str, body: &Value, answers: &[(u16, &str)]) -> String {
    let mut transport = FakeTransport::answering(answers.iter().copied());
    error_of(&call(tool, body, &mut transport).expect("a tool error"))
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

fn decode_text(text: &str) -> String {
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
            (decode_text(key), decode_text(value))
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

/// Every form field of the `n`th request's body, decoded, in order.
pub(crate) fn form(transport: &FakeTransport, n: usize) -> Vec<(String, String)> {
    pairs(&String::from_utf8(transport.sent[n].body.clone()).unwrap())
}

/// Form field `key` of the `n`th request's body, decoded.
pub(crate) fn field(transport: &FakeTransport, n: usize, key: &str) -> Option<String> {
    form(transport, n)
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
    let sent = InstagramBusiness::call_tool(request("listAccounts", &json!({})));
    assert!(
        matches!(&sent, Err(ConnectorError::Upstream(m)) if m.contains("wasm32-wasip2")),
        "{sent:?}"
    );
}

#[test]
fn the_host_pause_sleeps() {
    HostPause.pause(0);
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
        schemes[0]["tokenUrl"]
            .as_str()
            .unwrap()
            .contains(DEFAULT_API_VERSION)
    );
    assert_eq!(schemes[1], json!({ "type": "bearer" }));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://instagram-business/instagram-manager/SKILL.md"));
    let skill = InstagramBusiness::skills()
        .read("skill://instagram-manager/SKILL.md")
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
            "listAccounts",
            &json!({}),
            &mut FakeTransport::default(),
            &settings,
            &mut Paused::default(),
        );
        assert!(refused(&answer, "api_version"), "{bad}: {answer:?}");
    }
}

#[test]
fn ids_usernames_and_cursors_are_checked() {
    for good in ["1", MEDIA, " 17841405822304914 "] {
        assert!(ig_id(good, "x").is_ok(), "{good}");
    }
    let long = "1".repeat(41);
    for bad in ["", "abc", "12/34", "1_2", long.as_str()] {
        refuses(
            "manageMedia",
            &json!({ "mediaId": bad, "action": "delete" }),
            "mediaId",
        );
    }
    assert_eq!(
        username(" @blue.bottle_1 ", "x"),
        Ok("blue.bottle_1".into())
    );
    let long = "a".repeat(31);
    for bad in ["", "@", "blue bottle", "bluebottle)", long.as_str()] {
        refuses("lookupAccount", &json!({ "username": bad }), "username");
    }
    assert_eq!(cursor(Some(" QVFI-R_x= ")), Ok(Some("QVFI-R_x=".into())));
    assert_eq!(cursor(Some("  ")), Ok(None));
    refuses(
        "lookupAccount",
        &json!({ "username": "bluebottle", "after": "a){id}" }),
        "after",
    );
}

#[test]
fn times_take_unix_seconds_or_iso_8601_in_order() {
    let time = |value: Value| serde_json::from_value::<Time>(value).unwrap();
    assert_eq!(time(json!(1_798_092_000)).seconds("x"), Ok(1_798_092_000));
    assert_eq!(
        time(json!(" 2026-12-24T07:00:00+01:00 ")).seconds("x"),
        Ok(1_798_092_000)
    );
    for bad in [json!(-1), json!("tomorrow")] {
        let err = time(bad).seconds("since").expect_err("refused");
        assert!(format!("{err:?}").contains("since"), "{err:?}");
    }
    refuses(
        "listMedia",
        &json!({ "since": "2026-12-18", "until": "2026-12-01" }),
        "since must be before until",
    );
    refuses("listMedia", &json!({ "since": "soon" }), "since");
    refuses("listMedia", &json!({ "until": "soon" }), "until");
}

#[test]
fn limits_are_checked() {
    for bad in [0, 501] {
        refuses(
            "listMedia",
            &json!({ "limit": bad }),
            "limit must be 1 to 500",
        );
    }
}

#[test]
fn refusals_say_what_graph_answered() {
    let cases = [
        (
            r#"{"error":{"message":"Invalid OAuth access token - Cannot parse access token","type":"OAuthException","code":190,"fbtrace_id":"A"}}"#,
            "Instagram answered 401: Invalid OAuth access token - Cannot parse access token (code 190)",
        ),
        (
            r#"{"error":{"message":"Fatal","code":-1,"error_subcode":2207073,"error_user_title":"Media Type Not Supported","error_user_msg":"The media type is not supported for this endpoint"}}"#,
            "Instagram answered 401: Fatal (code -1, subcode 2207073) — Media Type Not Supported: The media type is not supported for this endpoint",
        ),
        (
            r#"{"error":{"message":"Something broke","error_user_title":""}}"#,
            "Instagram answered 401: Something broke",
        ),
        (
            "upstream timeout",
            "Instagram answered 401: upstream timeout",
        ),
    ];
    for (body, said) in cases {
        let answer = tool_error_of(
            "manageMedia",
            &json!({ "mediaId": MEDIA, "action": "delete" }),
            &[(401, body)],
        );
        assert_eq!(answer, said);
    }
}

#[test]
fn a_failed_request_or_an_unreadable_answer_is_an_error_of_the_call() {
    let body = json!({ "mediaId": MEDIA, "action": "delete" });
    let mut transport = FakeTransport::new([Err(HttpError::Transport("offline".into()))]);
    let answer = call("manageMedia", &body, &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("offline")),
        "{answer:?}"
    );

    for unreadable in ["<html>", r#"{"data":[{"id":7}]}"#] {
        let mut transport = FakeTransport::answering([(200, ONE_ACCOUNT), (200, unreadable)]);
        let answer = call("listMedia", &json!({}), &mut transport);
        assert!(
            matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("could not be read")),
            "{unreadable}: {answer:?}"
        );
    }
}

#[test]
fn a_change_graph_does_not_confirm_is_a_tool_error() {
    let answer = tool_error_of(
        "manageMedia",
        &json!({ "mediaId": MEDIA, "action": "delete" }),
        &[(200, r#"{"success":false}"#)],
    );
    assert_eq!(
        answer,
        "Instagram answered without success: nothing changed"
    );
}

/// A working call of each tool, with the answers of its requests in order.
fn scenarios() -> Vec<(&'static str, Value, Vec<&'static str>)> {
    let ok = r#"{"success":true}"#;
    let empty = r#"{"data":[]}"#;
    let created = r#"{"id":"17889455560051444"}"#;
    let finished = r#"{"status_code":"FINISHED"}"#;
    let link = r#"{"permalink":"https://www.instagram.com/p/x/"}"#;
    vec![
        ("listAccounts", json!({}), vec![ONE_ACCOUNT]),
        ("listMedia", json!({}), vec![ONE_ACCOUNT, empty]),
        (
            "publishPost",
            json!({ "media": [{ "imageUrl": "https://a.test/1.jpg" }] }),
            vec![ONE_ACCOUNT, created, finished, r#"{"id":"1"}"#, link],
        ),
        (
            "publishPost",
            json!({ "accountId": ACCOUNT, "media": [{ "imageUrl": "https://a.test/1.jpg" }, { "videoUrl": "https://a.test/2.mp4" }] }),
            vec![
                r#"{"id":"11"}"#,
                r#"{"id":"12"}"#,
                finished,
                finished,
                created,
                finished,
                r#"{"id":"1"}"#,
                link,
            ],
        ),
        (
            "manageMedia",
            json!({ "mediaId": MEDIA, "action": "enableComments" }),
            vec![ok],
        ),
        ("listComments", json!({ "mediaId": MEDIA }), vec![empty]),
        ("listComments", json!({}), vec![ONE_ACCOUNT, empty]),
        (
            "manageComment",
            json!({ "action": "reply", "commentId": COMMENT, "message": "Thanks" }),
            vec![r#"{"id":"2"}"#],
        ),
        (
            "manageComment",
            json!({ "action": "unhide", "commentId": COMMENT }),
            vec![ok],
        ),
        ("getInsights", json!({}), vec![ONE_ACCOUNT, empty]),
        ("getInsights", json!({ "mediaId": MEDIA }), vec![empty]),
        (
            "searchHashtag",
            json!({ "hashtag": "stollen" }),
            vec![
                ONE_ACCOUNT,
                r#"{"data":[{"id":"17843857450040591"}]}"#,
                empty,
            ],
        ),
        (
            "lookupAccount",
            json!({ "username": "bluebottle" }),
            vec![
                ONE_ACCOUNT,
                r#"{"business_discovery":{"id":"17841401441775531"},"id":"17841405822304914"}"#,
            ],
        ),
    ]
}

/// Every request each tool makes, failing in turn: each failure stops the
/// tool with what went wrong. (The permalink read after publishing is left
/// out instead: `publish` tests it.)
#[test]
fn every_request_can_fail() {
    let good = |bodies: &[&str]| -> Vec<Result<Response, HttpError>> {
        bodies.iter().map(|body| Ok(response(200, body))).collect()
    };
    for (tool, input, answers) in scenarios() {
        let answer = call(tool, &input, &mut FakeTransport::new(good(&answers)));
        assert!(
            answer.as_ref().is_ok_and(|answer| !answer.is_error),
            "{tool}: {answer:?}"
        );
        let checked = answers.len() - usize::from(tool == "publishPost");
        for at in 0..checked {
            // Finding the account tries three ways before it gives up.
            let tries = if answers[at] == ONE_ACCOUNT { 3 } else { 1 };
            let mut refused = good(&answers[..at]);
            refused.extend((0..tries).map(|_| Ok(response(500, "down"))));
            let answer = call(tool, &input, &mut FakeTransport::new(refused)).unwrap();
            assert_eq!(
                error_of(&answer),
                "Instagram answered 500: down",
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

#[test]
fn an_unreadable_answer_at_any_step_is_an_error_of_the_call() {
    let refused = r#"{"error":{"message":"no","code":100}}"#;
    let bad_media = r#"{"data":[{"id":7}]}"#;
    let cases = [
        ("listAccounts", json!({}), vec![(200, "<html>")]),
        (
            "listAccounts",
            json!({}),
            vec![(400, refused), (200, "<html>")],
        ),
        (
            "listAccounts",
            json!({}),
            vec![(400, refused), (400, refused), (200, "<html>")],
        ),
        (
            "lookupAccount",
            json!({ "accountId": ACCOUNT, "username": "bluebottle" }),
            vec![(
                200,
                r#"{"business_discovery":{"id":"1","media":{"data":[{"id":7}]}}}"#,
            )],
        ),
        (
            "listComments",
            json!({ "mediaId": MEDIA }),
            vec![(200, bad_media)],
        ),
        (
            "searchHashtag",
            json!({ "accountId": ACCOUNT, "hashtag": "stollen" }),
            vec![(200, r#"{"data":[{"id":"1"}]}"#), (200, bad_media)],
        ),
        (
            "listMedia",
            json!({ "accountId": ACCOUNT }),
            vec![(200, bad_media)],
        ),
    ];
    for (tool, body, answers) in cases {
        let mut transport = FakeTransport::answering(answers);
        let answer = call(tool, &body, &mut transport);
        assert!(
            matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("could not be read")),
            "{tool} {body}: {answer:?}"
        );
    }
}

#[test]
fn a_page_without_an_after_cursor_is_the_last() {
    for paging in ["{}", r#"{"cursors":{"before":"B"},"next":"n"}"#] {
        let body = format!(r#"{{"data":[{{"id":"1"}}],"paging":{paging}}}"#);
        let mut transport = FakeTransport::answering([(200, body.as_str())]);
        let answer = answer_of(
            "listMedia",
            &json!({ "accountId": ACCOUNT, "limit": 1 }),
            &mut transport,
        );
        assert_eq!(answer.get("next"), None, "{paging}");
    }
    refuses(
        "listMedia",
        &json!({ "accountId": ACCOUNT, "after": "a){" }),
        "after",
    );
    refuses("listComments", &json!({ "mediaId": "x" }), "mediaId");
}
