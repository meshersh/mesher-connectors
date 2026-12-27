// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use mesher_sdk::http::HttpError;

use super::*;

mod inputs;
mod shapes;

/// Every tool, by name.
const TOOLS: [&str; 15] = [
    "findUsers",
    "getUser",
    "createUser",
    "updateUser",
    "changeUserStatus",
    "findGroups",
    "getGroup",
    "saveGroup",
    "changeGroupMembers",
    "findApps",
    "getApp",
    "changeAppAssignments",
    "searchSystemLog",
    "listPolicies",
    "getAccount",
];

/// The worked examples: each tool's inputs, the answers Okta gives, the
/// requests the tool sends and its output.
const EXAMPLES: &str = include_str!("tests/examples.json");

/// The org the examples use (request lines start after it).
const BASE: &str = "https://acme.okta.com";

/// The time the examples run at: 2026-12-26T09:00:00Z.
const NOW: i64 = 1_798_275_600;

/// The refusal the failing steps answer.
const REFUSAL: &str = r#"{"errorCode": "E0000006", "errorSummary": "You do not have permission to perform the requested action", "errorCauses": []}"#;

/// What a tool error says of [`REFUSAL`].
const REFUSED: &str = "Okta answered 403: You do not have permission to perform the requested \
                       action (E0000006). The token acts as the admin who made it: that admin's \
                       role may not allow this";

/// The inputs the examples use.
fn settings() -> FakeSettings {
    FakeSettings::new([("org", "acme")])
}

/// A transport answering each `(status, body)` in turn.
fn answering(answers: &[(u16, Value)]) -> FakeTransport {
    FakeTransport::new(
        answers
            .iter()
            .map(|(status, body)| Ok(response(*status, &body.to_string()))),
    )
}

fn request(tool: &str, body: &Value) -> ToolRequest {
    ToolRequest {
        tool: tool.into(),
        body: body.to_string(),
        ..ToolRequest::default()
    }
}

fn call(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
) -> Result<ToolResponse, ConnectorError> {
    call_with(tool, body, transport, &settings())
}

fn call_with(
    tool: &str,
    body: &Value,
    transport: &mut FakeTransport,
    settings: &FakeSettings,
) -> Result<ToolResponse, ConnectorError> {
    finish(run(&request(tool, body), transport, settings, NOW))
}

fn structured_of(answer: &ToolResponse) -> Value {
    serde_json::from_str(answer.structured.as_deref().expect("structured content")).unwrap()
}

/// The structured answer of a call that succeeds.
fn ok(tool: &str, body: &Value, transport: &mut FakeTransport) -> Value {
    let answer = call(tool, body, transport).expect("an answer");
    assert!(!answer.is_error, "{tool}: {}", text_of(&answer));
    structured_of(&answer)
}

/// The text of a tool answer.
fn text_of(answer: &ToolResponse) -> String {
    let blocks: Value = serde_json::from_str(&answer.content).unwrap();
    text(&blocks[0]["text"]).to_owned()
}

/// The text of a tool error.
fn error_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    let answer = answer.expect("a tool answer");
    assert!(answer.is_error, "{answer:?}");
    text_of(&answer)
}

/// The message of an `InvalidInput`.
fn invalid_of(answer: Result<ToolResponse, ConnectorError>) -> String {
    match answer {
        Err(ConnectorError::InvalidInput(message)) => message,
        other => panic!("not refused as invalid: {other:?}"),
    }
}

/// The `n`th request as `METHOD path?query` after the org's address.
fn line_of(transport: &FakeTransport, n: usize) -> String {
    let sent = &transport.sent[n];
    let path = sent.url.strip_prefix(BASE).expect("the org's address");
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
struct Example {
    input: Value,
    answers: Vec<Response>,
    requests: Vec<Value>,
    output: Value,
}

/// An answer of the examples: status, headers and body, a null body being
/// none at all.
fn answer_of(answer: &Value) -> Response {
    let status = u16::try_from(answer["status"].as_u64().unwrap()).unwrap();
    let body = match &answer["body"] {
        Value::Null => String::new(),
        body => body.to_string(),
    };
    let mut out = response(status, &body);
    if let Some(link) = answer["headers"]["link"].as_str() {
        let own = format!("<{BASE}/api/v1/x?limit=2>; rel=\"self\"");
        out.headers.push(("link".into(), own));
        out.headers.push(("link".into(), link.into()));
    }
    out
}

/// The worked examples of `tool`.
fn examples(tool: &str) -> Vec<Example> {
    let all: Value = serde_json::from_str(EXAMPLES).unwrap();
    list(&all[tool])
        .iter()
        .map(|example| Example {
            input: example["input"].clone(),
            answers: list(&example["answers"]).iter().map(answer_of).collect(),
            requests: list(&example["requests"]).to_vec(),
            output: example["output"].clone(),
        })
        .collect()
}

/// Whether a refusal at `step` of `tool`'s example is part of the answer
/// instead of its end: a section, a batch's change, or the read-back after
/// a status change. `sent` is the request of that step.
fn soft(tool: &str, step: usize, sent: &str) -> bool {
    match tool {
        "getUser" | "getAccount" => step > 0,
        "getGroup" => step > 1,
        "changeGroupMembers" => true,
        "changeAppAssignments" => sent.contains("/users") || sent.contains("/groups"),
        "changeUserStatus" => step > 1 && sent.starts_with("GET"),
        _ => false,
    }
}

/// Runs `tool` on `example`, failing its step `step` with a refusal, a
/// lost connection and an unreadable answer.
fn fails_at_every_step(tool: &str, example: &Example) {
    for (step, asked) in example.requests.iter().enumerate() {
        let before = || -> Vec<Result<Response, HttpError>> {
            example.answers[..step].iter().cloned().map(Ok).collect()
        };
        let asked = text(&asked["request"]);
        let mut answers = before();
        answers.push(Ok(response(403, REFUSAL)));
        if soft(tool, step, asked) {
            // A user who could not be looked up is not changed either.
            let skipped = usize::from(
                asked.starts_with("GET")
                    && ["changeGroupMembers", "changeAppAssignments"].contains(&tool)
                    && example.answers[step].status == 200,
            );
            let rest = &example.answers[step + 1 + skipped..];
            answers.extend(rest.iter().cloned().map(Ok));
            let got = ok(tool, &example.input, &mut FakeTransport::new(answers));
            assert!(
                got.to_string().contains(REFUSED),
                "{tool} refused at {step}: {got}"
            );
        } else {
            let got = error_of(call(tool, &example.input, &mut FakeTransport::new(answers)));
            assert!(got.starts_with(REFUSED), "{tool} refused at {step}: {got}");
        }
        let mut answers = before();
        answers.push(Err(HttpError::Transport("connection reset".into())));
        let got = call(tool, &example.input, &mut FakeTransport::new(answers));
        assert!(got.is_err(), "{tool} lost at {step}");
        let mut answers = before();
        answers.push(Ok(response(200, "<html>")));
        let got = call(tool, &example.input, &mut FakeTransport::new(answers));
        assert!(
            matches!(&got, Err(ConnectorError::Upstream(message)) if message.contains("could not be read")),
            "{tool} unreadable at {step}: {got:?}"
        );
    }
}

#[test]
fn every_example_sends_what_it_says_and_answers_as_documented() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    for name in TOOLS {
        let tool = list(&manifest["tools"])
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap();
        for (at, example) in examples(name).iter().enumerate() {
            assert_eq!(tool["inputSchema"]["examples"][at], example.input, "{name}");
            let mut transport = FakeTransport::new(example.answers.iter().cloned().map(Ok));
            let answer = ok(name, &example.input, &mut transport);
            for (n, sent) in example.requests.iter().enumerate() {
                assert_eq!(line_of(&transport, n), sent["request"], "{name} {at}");
                match sent.get("body") {
                    Some(body) => {
                        assert_eq!(&transport.body(n), body, "{name} {at} {n}");
                        let kind = transport.header(n, "content-type");
                        assert_eq!(kind, Some("application/json"));
                    }
                    None => assert_eq!(transport.sent[n].body.len(), 0, "{name} {at} {n}"),
                }
                assert_eq!(transport.header(n, "accept"), Some("application/json"));
                assert_eq!(transport.header(n, "user-agent"), Some(USER_AGENT));
                let key = transport.header(n, "authorization");
                assert_eq!(key, None, "the host adds it");
            }
            assert_eq!(transport.sent.len(), example.requests.len(), "{name} {at}");
            assert_eq!(answer, example.output, "{name} {at}");
            let documented = &tool["outputSchema"]["examples"][at];
            assert_eq!(documented, &example.output, "{name} {at} in the manifest");
            let fields = tool["outputSchema"]["properties"].as_object().unwrap();
            for key in answer.as_object().unwrap().keys() {
                assert!(fields.contains_key(key), "{name}'s outputSchema has {key}");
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
/// `OKTA_OUTPUTS=<file> cargo test -p okta -- --ignored`).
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
    let path = std::env::var("OKTA_OUTPUTS").expect("OKTA_OUTPUTS");
    std::fs::write(path, serde_json::to_string_pretty(&all).unwrap()).unwrap();
}

#[test]
fn every_tool_is_named_and_refuses_a_body_it_does_not_take() {
    for name in TOOLS {
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(name, &json!({ "bogus": 1 }), &mut transport));
        assert!(message.contains("bogus"), "{name}: {message}");
    }
    let answer = call("nope", &json!({}), &mut FakeTransport::default());
    assert!(
        matches!(answer, Err(ConnectorError::NotFound(_))),
        "{answer:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    let allowed: Vec<String> = DOMAINS.iter().map(|it| format!("https://*.{it}")).collect();
    assert_eq!(manifest["permissions"]["http"]["allow"], json!(allowed));
    assert_eq!(
        manifest["auth"]["schemes"],
        json!([{ "type": "header", "name": "Authorization", "prefix": "SSWS " }])
    );
    assert_eq!(manifest["auth"]["keyUrl"], json!(KEY_PAGE));
    assert_eq!(manifest["inputs"][1]["name"], "org");
    assert_eq!(manifest["inputs"][1]["required"], true);
    assert_eq!(manifest["inputs"][2]["default"], json!(DEFAULT_BASE_URL));
    let instructions = text(&manifest["instructions"]);
    assert!(instructions.contains("skill://okta/okta-admin/SKILL.md"));
    let skill: Value = serde_json::from_str(
        &Okta::skills()
            .read("skill://okta-admin/SKILL.md")
            .expect("the skill"),
    )
    .unwrap();
    let skill = text(&skill[0]["text"]);
    assert_eq!(list(&manifest["tools"]).len(), TOOLS.len());
    for name in TOOLS {
        assert!(skill.contains(&format!("## {name}\n")), "it shows {name}");
    }
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = Okta::call_tool(request("getAccount", &json!({})));
    assert!(sent.is_err(), "{sent:?}");
}
