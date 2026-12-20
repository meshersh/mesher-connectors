// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod inputs;
mod shapes;
mod writes;

/// Every tool, by name.
const TOOLS: [&str; 7] = [
    "findCalls",
    "getCall",
    "annotateCall",
    "startCall",
    "findContacts",
    "saveContact",
    "getAccount",
];

/// The worked examples: each tool's inputs, the answers Aircall gives,
/// the requests the tool sends and its output.
const EXAMPLES: &str = include_str!("tests/examples.json");

/// Where the examples' requests go (request lines start after it).
const BASE: &str = "https://api.aircall.io";

/// The time the examples run at: 2026-12-19T12:00:00Z.
pub(crate) const NOW: i64 = 1_797_681_600;

/// The gateway's refusal of a wrong API ID or token.
pub(crate) const FORBIDDEN: &str = r#"{"message": "Forbidden"}"#;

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
        NOW,
    ))
}

pub(crate) fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The structured answer of a call that succeeds.
pub(crate) fn ok(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    let answer = call(tool, body, transport).expect("an answer");
    assert!(!answer.is_error, "{tool}: {}", text_of(&answer));
    structured_of(&answer)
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

/// `tool` refuses `body` before anything is sent, saying `part`.
pub(crate) fn refused(tool: &str, body: &Value, part: &str) {
    let mut transport = FakeTransport::default();
    let message = invalid_of(call(tool, body, &mut transport));
    assert!(message.contains(part), "{tool} {body}: {message}");
    assert_eq!(transport.sent.len(), 0, "{tool} sent nothing");
}

/// The `n`th request as `METHOD path?query` after the API's address.
pub(crate) fn line_of(transport: &FakeTransport, n: usize) -> String {
    let sent = &transport.sent[n];
    let path = sent.url.strip_prefix(BASE).expect("the API's address");
    let method = match sent.method {
        Method::Get => "GET",
        Method::Post => "POST",
        Method::Delete => "DELETE",
        _ => "OTHER",
    };
    format!("{method} {path}")
}

/// One worked example.
pub(crate) struct Example {
    pub(crate) input: Value,
    pub(crate) answers: Vec<Response>,
    pub(crate) requests: Vec<Value>,
    pub(crate) output: Value,
}

/// An answer of the examples: its status and body (none when null).
pub(crate) fn answer_of(answer: &Value) -> Response {
    let status = u16::try_from(answer["status"].as_u64().unwrap()).unwrap();
    let body = &answer["body"];
    let text = if body.is_null() {
        String::new()
    } else {
        body.to_string()
    };
    response(status, &text)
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

/// A transport answering with `answers`, in order.
pub(crate) fn replaying(answers: &[Response]) -> FakeTransport {
    FakeTransport::new(answers.iter().cloned().map(Ok))
}

/// Whether a refusal at `step` of `tool`'s example `at` still answers:
/// `getCall` puts refused insights under `errors`, `getAccount` refused
/// parts.
fn soft(tool: &str, at: usize, step: usize) -> bool {
    step > 0 && (tool == "getAccount" || (tool == "getCall" && at != 1))
}

/// Runs `tool` on its example `at`, failing step `step` with a refusal, a
/// lost connection and an unreadable answer: each stops the tool there.
fn fails_at_every_step(tool: &str, at: usize, example: &Example) {
    for step in 0..example.answers.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            example.answers[..step].iter().cloned().map(Ok).collect()
        };
        if !soft(tool, at, step) {
            let mut answers = before();
            answers.push(Ok(response(403, FORBIDDEN)));
            let mut transport = FakeTransport::new(answers);
            let text = error_of(call(tool, &example.input, &mut transport));
            assert!(
                text.contains(
                    "Aircall answered 403: Forbidden. The API ID or API token was refused"
                ),
                "{tool} failing at step {step}: {text}"
            );
        }
        let mut answers = before();
        answers.push(Err(HttpError::Transport("connection reset".into())));
        let mut transport = FakeTransport::new(answers);
        assert!(
            call(tool, &example.input, &mut transport).is_err(),
            "{tool} lost at {step}"
        );
        let mut answers = before();
        answers.push(Ok(response(200, "<html>")));
        let mut transport = FakeTransport::new(answers);
        let answer = call(tool, &example.input, &mut transport);
        assert!(
            matches!(&answer, Err(ConnectorError::Upstream(message)) if message.contains("could not be read")),
            "{tool} unreadable at {step}: {answer:?}"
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
            let mut transport = replaying(&example.answers);
            let answer = ok(name, &example.input, &mut transport);
            assert_eq!(answer, example.output, "{name} {at}");
            assert_eq!(
                documented[at], example.output,
                "{name} {at} in the manifest"
            );
            assert_eq!(transport.sent.len(), example.requests.len(), "{name} {at}");
            for (n, sent) in example.requests.iter().enumerate() {
                assert_eq!(line_of(&transport, n), sent["request"], "{name} {at}");
                match sent.get("body") {
                    Some(body) => {
                        assert_eq!(&transport.body(n), body, "{name} {at} {n}");
                        assert_eq!(
                            transport.header(n, "content-type"),
                            Some("application/json")
                        );
                    }
                    None => assert_eq!(transport.sent[n].body.len(), 0, "{name} {at} {n}"),
                }
                assert_eq!(transport.header(n, "accept"), Some("application/json"));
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
        for (at, example) in examples(name).iter().enumerate() {
            fails_at_every_step(name, at, example);
        }
    }
}

/// Writes the examples' outputs for the generator (run on purpose:
/// `AIRCALL_OUTPUTS=<file> cargo test -p aircall -- --ignored`).
#[test]
#[ignore = "writes the example outputs the manifest and skill show"]
fn write_example_outputs() {
    let mut all = Map::new();
    for name in TOOLS {
        let outputs: Vec<Value> = examples(name)
            .iter()
            .map(|example| {
                let mut transport = replaying(&example.answers);
                match call(name, &example.input, &mut transport) {
                    Ok(answer) if !answer.is_error => structured_of(&answer),
                    other => json!({ "ERROR": format!("{other:?}") }),
                }
            })
            .collect();
        all.insert(name.into(), Value::Array(outputs));
    }
    let path = std::env::var("AIRCALL_OUTPUTS").expect("AIRCALL_OUTPUTS");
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
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut transport = FakeTransport::answering([(401, r#"{"message":"Unauthorized"}"#)]);
            let text = error_of(call(name, example, &mut transport));
            assert!(
                text.starts_with(
                    "Aircall answered 401: Unauthorized. No API key reached Aircall: run mesher \
                     aircall tools auth login"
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
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!([DEFAULT_BASE_URL])
    );
    assert_eq!(manifest["auth"]["schemes"], json!([{ "type": "basic" }]));
    assert_eq!(manifest["auth"]["keyUrl"], json!(KEY_PAGE));
    let inputs = manifest["inputs"].as_array().unwrap();
    assert_eq!(inputs[0]["name"], "token");
    assert_eq!(inputs[0]["title"], "Aircall API ID");
    assert_eq!(inputs[1]["name"], "second_token");
    assert_eq!(inputs[1]["title"], "API token");
    assert_eq!(inputs[2]["name"], "base_url");
    assert_eq!(inputs[2]["default"], json!(DEFAULT_BASE_URL));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://aircall/aircall-phone/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &Aircall::skills()
            .read("skill://aircall-phone/SKILL.md")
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
    let sent = Aircall::call_tool(request("getAccount", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
}
