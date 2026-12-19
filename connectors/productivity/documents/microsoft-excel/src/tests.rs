// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::{HttpError, Method, Response};
use serde_json::{Value, json};

use super::*;

mod inputs;
mod parts;
mod reads;
mod writes;

/// Every tool, by name.
const TOOLS: [&str; 7] = [
    "findWorkbooks",
    "getWorkbook",
    "readRange",
    "writeRange",
    "addTableRows",
    "createWorkbook",
    "manageWorksheet",
];

/// The worked examples: each tool's inputs, the answers Graph gives, the
/// requests the tool sends and its output.
const EXAMPLES: &str = include_str!("tests/examples.json");

/// Where Graph is in the examples.
const BASE: &str = "https://graph.microsoft.com/v1.0/";

/// The workbook most examples use.
pub(crate) const WB: &str = "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/\
                             01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K";

/// Its path.
pub(crate) const BOOK: &str = "drives/b%21pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/\
                               items/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K";

/// A refusal as Graph sends it.
pub(crate) const REFUSAL: &str = r#"{"error": {"code": "internalServerError", "message": "An internal server error occurred while processing the request.", "innerError": {"code": "internalServerErrorUncategorized", "date": "2026-12-19T12:00:00", "request-id": "a1984e8d"}}}"#;

/// What a tool error says for [`REFUSAL`].
pub(crate) const REFUSED: &str = "Microsoft Graph answered 500: internalServerError: An internal \
                                  server error occurred while processing the request \
                                  (internalServerErrorUncategorized)";

/// A transport answering 200 with each body in turn.
pub(crate) fn answering(bodies: &[Value]) -> FakeTransport {
    FakeTransport::new(
        bodies
            .iter()
            .map(|body| Ok(response(200, &body.to_string()))),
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
    let answer = call(tool, body, transport).expect("an answer");
    assert!(!answer.is_error, "{}", text_of(&answer));
    structured_of(&answer)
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

/// The `n`th request as `METHOD path?query` after Graph's address.
pub(crate) fn line_of(transport: &FakeTransport, n: usize) -> String {
    let sent = &transport.sent[n];
    let path = sent.url.strip_prefix(BASE).expect("Graph's address");
    let method = match sent.method {
        Method::Get => "GET",
        Method::Post => "POST",
        Method::Patch => "PATCH",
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

/// An answer in the examples: `null` is an empty body.
fn answer_of(answer: &Value) -> Response {
    let status = u16::try_from(answer["status"].as_u64().unwrap()).unwrap();
    match &answer["body"] {
        Value::Null => response(status, ""),
        body => response(status, &body.to_string()),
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

/// Whether the `step`th request of `example` closes its session, whose
/// answer does not matter.
fn closes(example: &Example, step: usize) -> bool {
    example.requests[step]["request"]
        .as_str()
        .unwrap()
        .ends_with("/workbook/closeSession")
}

/// Runs `tool` on `example`, failing its step `step` with a refusal and
/// with a lost connection: either stops the tool there (or, once a file or
/// sheet exists, shows as its `error`), except the closing of a session,
/// whose failure changes nothing.
fn fails_at_every_step(tool: &str, example: &Example) {
    for step in 0..example.answers.len() {
        let before = || -> Vec<Result<Response, HttpError>> {
            example.answers[..step].iter().cloned().map(Ok).collect()
        };
        let mut answers = before();
        answers.push(Ok(response(500, REFUSAL)));
        answers.extend(example.answers[step + 1..].iter().cloned().map(Ok));
        let mut transport = FakeTransport::new(answers);
        let answer = call(tool, &example.input, &mut transport).expect("a tool answer");
        if closes(example, step) {
            assert_eq!(structured_of(&answer), example.output, "{tool} {step}");
        } else {
            let shown = if answer.is_error {
                text_of(&answer)
            } else {
                structured_of(&answer)["error"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            };
            assert_eq!(shown, REFUSED, "{tool} failing at step {step}");
        }
        let mut answers = before();
        answers.push(Err(HttpError::Transport("connection reset".into())));
        answers.extend(example.answers[step + 1..].iter().cloned().map(Ok));
        let mut transport = FakeTransport::new(answers);
        let lost = call(tool, &example.input, &mut transport);
        assert_eq!(lost.is_ok(), closes(example, step), "{tool} lost at {step}");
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
                assert_eq!(
                    transport.header(n, "workbook-session-id"),
                    sent["session"].as_str(),
                    "{name} {at} {n}"
                );
                assert_eq!(transport.header(n, "user-agent"), Some(USER_AGENT));
                assert_eq!(transport.header(n, "authorization"), None);
                if sent["file"] == json!(true) {
                    assert!(transport.sent[n].body.starts_with(b"PK\x03\x04"));
                    assert_eq!(transport.header(n, "content-type"), Some(XLSX_TYPE));
                    continue;
                }
                match sent.get("body") {
                    Some(body) => assert_eq!(&transport.body(n), body, "{name} {at} {n}"),
                    None => assert_eq!(transport.sent[n].body.len(), 0, "{name} {at} {n}"),
                }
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
/// `EXCEL_OUTPUTS=<file> cargo test -p microsoft-excel -- --ignored`).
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
    let path = std::env::var("EXCEL_OUTPUTS").expect("EXCEL_OUTPUTS");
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
    let refusal = r#"{"error":{"code":"InvalidAuthenticationToken","message":"Access token is empty.","innerError":{"date":"2026-12-19T12:08:38","request-id":"b6f5ea3e"}}}"#;
    for tool in manifest["tools"].as_array().unwrap() {
        let name = tool["name"].as_str().unwrap();
        for example in tool["inputSchema"]["examples"].as_array().unwrap() {
            let mut transport = FakeTransport::answering([(401, refusal); 4]);
            let text = error_of(call(name, example, &mut transport));
            assert!(
                text.starts_with(
                    "Microsoft Graph answered 401: InvalidAuthenticationToken: Access token is \
                     empty. The sign-in was refused or has expired"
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
    assert_eq!(manifest["inputs"][0]["name"], "base_url");
    assert_eq!(manifest["inputs"][0]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!(["https://graph.microsoft.com"])
    );
    let oauth = &manifest["auth"]["schemes"][0];
    assert_eq!(
        oauth["authorizationUrl"],
        "https://login.microsoftonline.com/organizations/oauth2/v2.0/authorize"
    );
    assert_eq!(oauth["scopes"][0]["name"], "Files.ReadWrite.All");
    assert_eq!(oauth["scopes"][1]["name"], "offline_access");
    assert_eq!(manifest["auth"]["schemes"][1], json!({ "type": "bearer" }));
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://microsoft-excel/microsoft-excel/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &MicrosoftExcel::skills()
            .read("skill://microsoft-excel/SKILL.md")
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
    let sent = MicrosoftExcel::call_tool(request("findWorkbooks", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
}
