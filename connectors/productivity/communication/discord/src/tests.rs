// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::*;

mod lookup;
mod members;
mod messages;
mod servers;
mod threads;

pub(crate) const API: &str = "https://discord.com/api/v10";

/// Two servers: Acme and Beta.
pub(crate) const GUILDS: &str = r#"[
    {"id":"1000000000000000001","name":"Acme","approximate_member_count":42},
    {"id":"1000000000000000002","name":"Beta"}]"#;

/// Acme's channels, out of order as the API may give them.
pub(crate) const CHANNELS: &str = r#"[
    {"id":"1100000000000000003","type":15,"name":"ideas","parent_id":"1150000000000000001","position":1,
     "available_tags":[{"id":"1800000000000000001","name":"feature"},{"id":"1800000000000000002","name":"bug"}]},
    {"id":"1150000000000000001","type":4,"name":"Engineering","position":1},
    {"id":"1100000000000000002","type":0,"name":"deploys","parent_id":"1150000000000000001","position":0,"topic":""},
    {"id":"1100000000000000001","type":0,"name":"general","position":0,"topic":"Anything goes","guild_id":"1000000000000000001"},
    {"id":"1100000000000000004","type":2,"name":"Voice","position":2},
    {"id":"1100000000000000005","type":5,"name":"news","position":1},
    {"id":"1100000000000000006","type":0,"position":3}]"#;

/// Beta's channels.
pub(crate) const BETA_CHANNELS: &str = r#"[
    {"id":"2100000000000000001","type":0,"name":"General","position":0},
    {"id":"2100000000000000002","type":0,"name":"random","position":1}]"#;

/// Acme's roles, lowest first as the API may give them.
pub(crate) const ROLES: &str = r#"[
    {"id":"1000000000000000001","name":"@everyone","position":0,"mentionable":false,"managed":false},
    {"id":"1200000000000000002","name":"Engineering","position":1,"mentionable":true,"managed":false},
    {"id":"1200000000000000001","name":"Admin","position":2}]"#;

pub(crate) const REFUSED: &str = r#"{"message":"Missing Permissions","code":50013}"#;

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

#[test]
fn every_request_carries_the_user_agent_discord_requires() {
    let mut transport = FakeTransport::answering([(200, "[]")]);
    call("listServers", &json!({}), &mut transport).unwrap();
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/users/@me/guilds?limit=200&with_counts=true")
    );
    assert_eq!(
        transport.header(0, "user-agent"),
        Some(concat!(
            "DiscordBot (https://github.com/meshersh/mesher-connectors, ",
            env!("CARGO_PKG_VERSION"),
            ")"
        ))
    );
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(
        transport.header(0, "authorization").is_none(),
        "the host adds the token"
    );
}

#[test]
fn the_base_url_input_moves_every_request() {
    let settings = FakeSettings::new([("base_url", "https://proxy.test/")]);
    let mut transport = FakeTransport::answering([(200, "[]")]);
    finish(run(
        &request("listServers", &json!({})),
        &mut transport,
        &settings,
    ))
    .unwrap();
    assert!(
        transport.sent[0]
            .url
            .starts_with("https://proxy.test/api/v10/users/@me/guilds"),
        "{}",
        transport.sent[0].url
    );
}

#[test]
fn refusals_name_the_fields_discord_names() {
    let body = r#"{"code":50035,"message":"Invalid Form Body","errors":{
        "content":{"_errors":[{"code":"BASE_TYPE_MAX_LENGTH","message":"Must be 2000 or fewer in length."}]},
        "embeds":{"0":{"title":{"_errors":[{"code":"X","message":"Too long."}]}}},
        "_errors":[{"code":"Y","message":"Whole body."},{"code":"Z"}],
        "odd":{"_errors":"not a list"}, "flat":3}}"#;
    let mut transport = FakeTransport::answering([(400, body)]);
    let text = error_of(call("listServers", &json!({}), &mut transport));
    assert_eq!(
        text,
        "Discord answered 400: Invalid Form Body (code 50035): content: Must be 2000 or fewer in \
         length.; embeds.0.title: Too long.; Whole body."
    );
}

#[test]
fn a_rate_limit_says_when_to_retry() {
    let mut transport = FakeTransport::answering([
        (
            429,
            r#"{"message":"You are being rate limited.","retry_after":64.57,"global":false}"#,
        ),
        (
            429,
            r#"{"message":"You are being rate limited.","retry_after":1.5,"global":true,"code":0}"#,
        ),
    ]);
    assert_eq!(
        error_of(call("listServers", &json!({}), &mut transport)),
        "Discord answered 429: You are being rate limited.; retry after 64.57 s"
    );
    assert_eq!(
        error_of(call("listServers", &json!({}), &mut transport)),
        "Discord answered 429: You are being rate limited.; retry after 1.5 s (global rate limit)"
    );
}

#[test]
fn a_wrong_token_says_how_to_fix_it() {
    let mut transport = FakeTransport::answering([
        (401, r#"{"message": "401: Unauthorized", "code": 0}"#),
        (502, "  <html>bad gateway</html> "),
        (503, ""),
        (500, "[1]"),
    ]);
    assert_eq!(
        error_of(call("listServers", &json!({}), &mut transport)),
        "Discord answered 401: 401: Unauthorized (the bot token is missing or wrong: copy it again \
         from the Bot page of the application and log in again)"
    );
    assert_eq!(
        error_of(call("listServers", &json!({}), &mut transport)),
        "Discord answered 502: <html>bad gateway</html>"
    );
    assert_eq!(
        error_of(call("listServers", &json!({}), &mut transport)),
        "Discord answered 503"
    );
    assert_eq!(
        error_of(call("listServers", &json!({}), &mut transport)),
        "Discord answered 500: [1]"
    );
}

#[test]
fn an_unreadable_answer_or_a_failed_request_is_an_error_of_the_call() {
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let answer = call("listServers", &json!({}), &mut transport);
    assert!(
        matches!(&answer, Err(ConnectorError::Upstream(m)) if m.starts_with("Discord sent an answer that could not be read")),
        "{answer:?}"
    );
    let mut transport = FakeTransport::new([Err(HttpError::Transport("down".into()))]);
    let answer = call("listServers", &json!({}), &mut transport);
    assert!(
        matches!(answer, Err(ConnectorError::Upstream(_))),
        "{answer:?}"
    );
}

#[test]
fn bad_input_is_refused_before_anything_is_sent() {
    let mut transport = FakeTransport::default();
    for tool in [
        "listServers",
        "readMessages",
        "sendMessage",
        "editMessage",
        "deleteMessage",
        "react",
        "createThread",
        "editChannel",
        "findMembers",
        "manageRoles",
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
fn unknown_tools_are_not_found() {
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert_eq!(answer, Err(ConnectorError::NotFound("no tool nope".into())));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Discord::call_tool(request("listServers", &json!({})));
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
    assert_eq!(
        manifest["auth"],
        json!({ "required": true, "schemes": [{ "type": "header", "name": "Authorization", "prefix": "Bot " }] })
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://discord/discord-bot/SKILL.md"));
    assert!(instructions.contains("Message Content Intent"));
    let skill = Discord::skills()
        .read("skill://discord-bot/SKILL.md")
        .expect("the skill");
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        assert!(tool["title"].is_string(), "{name} has a title");
        assert!(
            tool["inputSchema"]["examples"].is_array(),
            "{name} has examples"
        );
        assert!(
            tool["outputSchema"]["examples"].is_array(),
            "{name} has an output example"
        );
        for hint in [
            "readOnlyHint",
            "destructiveHint",
            "idempotentHint",
            "openWorldHint",
        ] {
            assert!(tool["annotations"][hint].is_boolean(), "{name} {hint}");
        }
        assert!(
            skill.contains(&format!("### {name}")),
            "the skill shows {name}"
        );
    }
}

#[test]
fn files_name_their_media_type_by_extension() {
    for (name, mime) in [
        ("a.PNG", "image/png"),
        ("a.jpg", "image/jpeg"),
        ("a.jpeg", "image/jpeg"),
        ("a.gif", "image/gif"),
        ("a.webp", "image/webp"),
        ("a.txt", "text/plain"),
        ("a.log", "text/plain"),
        ("a.md", "text/markdown"),
        ("a.csv", "text/csv"),
        ("a.json", "application/json"),
        ("a.pdf", "application/pdf"),
        ("a.zip", "application/zip"),
        ("a.mp4", "video/mp4"),
        ("a.mp3", "audio/mpeg"),
        ("a.bin", "application/octet-stream"),
        ("README", "application/octet-stream"),
    ] {
        assert_eq!(tools::mime_of(name), mime, "{name}");
    }
}

#[test]
fn methods_are_the_ones_discord_documents() {
    // A spot check that the helpers keep the method they are given.
    let api = Api::new(&FakeSettings::default());
    assert_eq!(api.get("/x").method, Method::Get);
    assert_eq!(api.request(Method::Delete, "/x").url, format!("{API}/x"));
}
