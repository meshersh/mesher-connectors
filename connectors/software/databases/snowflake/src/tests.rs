// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use std::io::Write as _;

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod catalog;
mod inputs;
mod runs;
mod values;

/// Every tool, by name.
const TOOLS: [&str; 4] = ["runQuery", "cancelQuery", "listObjects", "describeTable"];

/// The worked examples: each tool's inputs, the answers Snowflake gives,
/// the requests the tool sends and its output.
const EXAMPLES: &str = include_str!("tests/examples.json");

/// The account the examples use.
const BASE: &str = "https://myorg-analytics.snowflakecomputing.com/";

/// The inputs the examples use.
pub(crate) fn settings() -> FakeSettings {
    FakeSettings::new([("account", "myorg-analytics")])
}

/// A pause that only records how long it was asked to wait.
#[derive(Debug, Default)]
pub(crate) struct Paused(pub Vec<u64>);

impl Pause for Paused {
    fn pause(&mut self, seconds: u64) {
        self.0.push(seconds);
    }
}

/// A transport answering each `(status, body)` in turn.
pub(crate) fn answering(answers: &[(u16, Value)]) -> FakeTransport {
    FakeTransport::new(
        answers
            .iter()
            .map(|(status, body)| Ok(response(*status, &body.to_string()))),
    )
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
    call_with(tool, body, transport, &settings(), &mut Paused::default())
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

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The structured answer of a call that succeeds.
pub(crate) fn ok(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    structured_of(&call(tool, body, transport).expect("an answer"))
}

/// The text of a tool answer.
pub(crate) fn text_of(answer: &ToolResponse) -> String {
    let blocks: Value = serde_json::from_str(&answer.content).unwrap();
    blocks[0]["text"].as_str().unwrap_or_default().to_owned()
}

/// The text of a tool error.
pub(crate) fn error_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    let answer = answer.expect("a tool answer");
    assert!(answer.is_error, "{answer:?}");
    text_of(&answer)
}

/// The message of an `InvalidInput`.
pub(crate) fn invalid_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

/// The message of an `Upstream` error.
pub(crate) fn upstream_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::Upstream(message)) => message,
        other => panic!("not an upstream error: {other:?}"),
    }
}

/// `tool` refuses `body` before anything is sent, saying `part`.
pub(crate) fn refused(tool: &str, body: &Value, part: &str) {
    let mut transport = FakeTransport::default();
    let message = invalid_of(call(tool, body, &mut transport));
    assert!(message.contains(part), "{tool} {body}: {message}");
    assert_eq!(transport.sent.len(), 0, "{tool} sent nothing");
}

/// The `n`th request as `METHOD path?query` after the account's address.
pub(crate) fn line_of(transport: &FakeTransport, n: usize) -> String {
    let sent = &transport.sent[n];
    let path = sent.url.strip_prefix(BASE).expect("the account's address");
    let method = match sent.method {
        Method::Get => "GET",
        Method::Post => "POST",
        _ => "OTHER",
    };
    format!("{method} {path}")
}

/// `body` gzipped, as Snowflake sends result partitions after the first.
pub(crate) fn gzipped(body: &str) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(body.as_bytes()).unwrap();
    encoder.finish().unwrap()
}

/// One worked example.
pub(crate) struct Example {
    pub(crate) input: Value,
    pub(crate) answers: Vec<Response>,
    pub(crate) requests: Vec<Value>,
    pub(crate) output: Value,
}

/// An answer in the examples, gzipped when it says so.
fn answer_of(answer: &Value) -> Response {
    let status = u16::try_from(answer["status"].as_u64().unwrap()).unwrap();
    let body = answer["body"].to_string();
    if answer["gzip"] == true {
        Response {
            status,
            headers: vec![("content-encoding".into(), "gzip".into())],
            body: gzipped(&body),
        }
    } else {
        response(status, &body)
    }
}

/// The worked examples of `tool`.
pub(crate) fn examples(tool: &str) -> Vec<Example> {
    let all: Value = serde_json::from_str(EXAMPLES).unwrap();
    all[tool]
        .as_array()
        .unwrap()
        .iter()
        .map(|example| Example {
            input: example["input"].clone(),
            answers: example["answers"]
                .as_array()
                .unwrap()
                .iter()
                .map(answer_of)
                .collect(),
            requests: example["requests"].as_array().unwrap().clone(),
            output: example["output"].clone(),
        })
        .collect()
}

/// The refusal the failing steps answer.
const REFUSAL: &str =
    r#"{"code": "000603", "message": "SQL execution internal error", "sqlState": "XX000"}"#;

/// Runs `tool` on `example`, failing its step `step` with a refusal and
/// with a lost connection: either stops the tool there.
fn fails_at_every_step(tool: &str, example: &Example) {
    for step in 0..example.answers.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            example.answers[..step].iter().cloned().map(Ok).collect()
        };
        let mut answers = before();
        answers.push(Ok(response(500, REFUSAL)));
        let mut transport = FakeTransport::new(answers);
        let text = error_of(call(tool, &example.input, &mut transport));
        assert_eq!(
            text, "Snowflake answered 500: SQL execution internal error (code 000603)",
            "{tool} failing at step {step}"
        );
        let mut answers = before();
        answers.push(Err(HttpError::Transport("connection reset".into())));
        let mut transport = FakeTransport::new(answers);
        assert!(
            call(tool, &example.input, &mut transport).is_err(),
            "{tool} lost at {step}"
        );
    }
}

#[test]
fn every_example_sends_what_it_says_and_answers_as_documented() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    for name in TOOLS {
        let tool = manifest["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap();
        let documented = tool["outputSchema"]["examples"].as_array().unwrap();
        for (at, example) in examples(name).iter().enumerate() {
            assert_eq!(tool["inputSchema"]["examples"][at], example.input, "{name}");
            let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
            let answer = structured_of(&call(name, &example.input, &mut transport).unwrap());
            assert_eq!(answer, example.output, "{name} {at}");
            assert_eq!(
                documented[at], example.output,
                "{name} {at} in the manifest"
            );
            assert_eq!(transport.sent.len(), example.requests.len(), "{name} {at}");
            for (n, sent) in example.requests.iter().enumerate() {
                assert_eq!(line_of(&transport, n), sent["request"], "{name} {at}");
                match sent.get("body") {
                    Some(body) => assert_eq!(&transport.body(n), body, "{name} {at} {n}"),
                    None => assert_eq!(transport.sent[n].body.len(), 0, "{name} {at} {n}"),
                }
                assert_eq!(transport.header(n, "accept"), Some("application/json"));
                assert_eq!(
                    transport.header(n, "content-type"),
                    Some("application/json")
                );
                assert_eq!(transport.header(n, "user-agent"), Some(USER_AGENT));
                assert_eq!(
                    transport.header(n, "authorization"),
                    None,
                    "the host adds it"
                );
            }
        }
    }
}

#[test]
fn every_example_stops_at_a_failing_step() {
    for name in TOOLS {
        for example in examples(name) {
            fails_at_every_step(name, &example);
        }
    }
}

/// Writes the examples' outputs for the generator (run on purpose:
/// `SNOWFLAKE_OUTPUTS=<file> cargo test -p snowflake -- --ignored`).
#[test]
#[ignore = "writes the example outputs the manifest and skill show"]
fn write_example_outputs() {
    let mut all = Map::new();
    for name in TOOLS {
        let outputs: Vec<Value> = examples(name)
            .iter()
            .map(|example| {
                let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
                match call(name, &example.input, &mut transport) {
                    Ok(answer) if !answer.is_error => structured_of(&answer),
                    other => json!({ "ERROR": format!("{other:?}") }),
                }
            })
            .collect();
        all.insert(name.into(), Value::Array(outputs));
    }
    let path = std::env::var("SNOWFLAKE_OUTPUTS").expect("SNOWFLAKE_OUTPUTS");
    std::fs::write(path, serde_json::to_string_pretty(&all).unwrap()).unwrap();
}

#[test]
fn every_tool_is_named_and_refuses_a_body_it_does_not_take() {
    for name in TOOLS {
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(name, &json!({ "bogus": 1 }), &mut transport));
        assert!(message.contains("bogus"), "{name}: {message}");
    }
    let mut transport = FakeTransport::default();
    let answer = call("nope", &json!({}), &mut transport);
    assert!(
        matches!(answer, Err(ConnectorError::NotFound(_))),
        "{answer:?}"
    );
}

#[test]
fn every_input_example_is_accepted_and_reaches_the_api() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    let refusal = r#"{"code": "390303", "message": "Invalid OAuth access token. [7f3a9c1e]"}"#;
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut transport = FakeTransport::answering([(401, refusal); 2]);
            let text = error_of(call(name, example, &mut transport));
            assert!(
                text.starts_with(
                    "Snowflake answered 401: Invalid OAuth access token. [7f3a9c1e] (code \
                     390303). The token was refused"
                ),
                "{name} {example}: {text}"
            );
        }
    }
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let allow = manifest["permissions"]["http"]["allow"].as_array().unwrap();
    assert_eq!(
        allow,
        &[
            json!("https://*.snowflakecomputing.com"),
            json!("https://*.snowflakecomputing.cn")
        ]
    );
    assert_eq!(manifest["inputs"][0]["name"], "account");
    assert_eq!(manifest["inputs"][0]["required"], true);
    assert_eq!(manifest["inputs"][3]["name"], "base_url");
    assert_eq!(manifest["inputs"][3]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(manifest["auth"]["schemes"], json!([{ "type": "bearer" }]));
    assert_eq!(manifest["auth"]["keyUrl"], json!(KEY_PAGE));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://snowflake/snowflake/SKILL.md"));
    assert!(instructions.contains("NETWORK_POLICY_EVALUATION = ENFORCED_NOT_REQUIRED"));
    assert!(instructions.contains("15 days"));
    let skill: Value = serde_json::from_str(
        &Snowflake::skills()
            .read("skill://snowflake/SKILL.md")
            .expect("the skill"),
    )
    .unwrap();
    let skill = skill[0]["text"].as_str().unwrap();
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOLS.len());
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(TOOLS.contains(&name), "{name}");
        assert!(
            skill.contains(&format!("## {name}\n")),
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
fn off_wasm_nothing_is_sent() {
    let sent = Snowflake::call_tool(request("listObjects", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
    Sleep.pause(0);
}
