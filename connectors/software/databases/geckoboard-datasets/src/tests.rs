// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Map, Value, json};

use super::*;

mod inputs;

/// Every tool, by name.
const TOOLS: [&str; 4] = ["pushRows", "defineDataset", "deleteDataset", "checkKey"];

/// The worked examples: each tool's inputs, the answers Geckoboard gives,
/// the requests the tool sends and its output.
const EXAMPLES: &str = include_str!("tests/examples.json");

/// What Geckoboard answers a refused key.
pub(crate) const INVALID_KEY: &str = r#"{"errors": [{"message": "The API key you provided is invalid. You need to provide your API key as the username in a Basic Auth request. You do not need to specify a password. Visit https://developer.geckoboard.com/api-reference/curl/#authentication for more details."}]}"#;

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
    call_with(tool, body, transport, &FakeSettings::default())
}

pub(crate) fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings))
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

/// The `n`th request as `METHOD path` after the API's address.
pub(crate) fn line_of(transport: &FakeTransport, n: usize) -> String {
    let sent = &transport.sent[n];
    let path = sent
        .url
        .strip_prefix(DEFAULT_BASE_URL)
        .expect("the API's address");
    let method = match sent.method {
        Method::Get => "GET",
        Method::Post => "POST",
        Method::Put => "PUT",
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

/// An answer of the examples: status and body.
fn answer_of(answer: &Value) -> Response {
    let status = u16::try_from(answer["status"].as_u64().unwrap()).unwrap();
    response(status, &answer["body"].to_string())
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
const REFUSAL: &str = r#"{"error": {"message": "Field orders must be a number"}}"#;

/// Runs `tool` on `example`, failing its step `step` with a refusal, a
/// lost connection and an unreadable answer: each stops the tool there.
fn fails_at_every_step(tool: &str, example: &Example) {
    for step in 0..example.answers.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            example.answers[..step].iter().cloned().map(Ok).collect()
        };
        let mut answers = before();
        answers.push(Ok(response(400, REFUSAL)));
        let mut transport = FakeTransport::new(answers);
        let text = error_of(call(tool, &example.input, &mut transport));
        assert!(
            text.starts_with("Geckoboard answered 400: Field orders must be a number"),
            "{tool} failing at step {step}: {text}"
        );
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
            let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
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
        for example in examples(name) {
            fails_at_every_step(name, &example);
        }
    }
}

/// Writes the examples' outputs for the generator (run on purpose:
/// `GECKOBOARD_OUTPUTS=<file> cargo test -p geckoboard-datasets -- --ignored`).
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
    let path = std::env::var("GECKOBOARD_OUTPUTS").expect("GECKOBOARD_OUTPUTS");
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
    let hint = "Geckoboard answered 401: The API key you provided is invalid. You need to provide \
                your API key as the username in a Basic Auth request. You do not need to specify \
                a password. Visit https://developer.geckoboard.com/api-reference/curl/\
                #authentication for more details. The API key was refused";
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut transport = FakeTransport::answering([(401, INVALID_KEY)]);
            let answer = call(name, example, &mut transport).expect("an answer");
            let text = if name == "checkKey" {
                let got = structured_of(&answer);
                assert_eq!(got["valid"], false);
                got["reason"].as_str().unwrap().to_owned()
            } else {
                assert!(answer.is_error, "{name}");
                text_of(&answer)
            };
            assert!(text.starts_with(hint), "{name} {example}: {text}");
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
    assert_eq!(
        manifest["auth"]["schemes"],
        json!([{ "type": "basic", "password": "" }])
    );
    assert_eq!(manifest["auth"]["keyUrl"], json!(KEY_PAGE));
    let inputs = manifest["inputs"].as_array().unwrap();
    assert_eq!(inputs[0]["name"], "token");
    assert_eq!(inputs[0]["title"], "Geckoboard API key");
    assert_eq!(inputs[1]["name"], "base_url");
    assert_eq!(inputs[1]["default"], json!(DEFAULT_BASE_URL));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://geckoboard-datasets/geckoboard-datasets/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &GeckoboardDatasets::skills()
            .read("skill://geckoboard-datasets/SKILL.md")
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
    let sent = GeckoboardDatasets::call_tool(request("checkKey", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
}
