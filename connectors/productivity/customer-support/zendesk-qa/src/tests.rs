// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use mesher_sdk::http::{HttpError, Method};
use serde_json::{Value, json};

use super::*;
use crate::qa::{Budget, Id, Listing, Window, limit_of, number, timestamp};

mod directory;
mod import;
mod insights;
mod reviews;

/// Where the API of the `acme` account is.
pub(crate) const API: &str = "https://acme.zendesk.com/qa/api";

/// Every tool, by name.
const TOOLS: [&str; 13] = [
    "listWorkspaces",
    "findUsers",
    "listReviews",
    "reviewStats",
    "listDisputes",
    "listCalibrationSessions",
    "listCsat",
    "listAutoqa",
    "searchConversations",
    "getQuizzes",
    "importTickets",
    "getImportedTicket",
    "deleteImportedTickets",
];

/// The account's workspaces, as the API lists them.
pub(crate) fn workspaces_body() -> String {
    json!({ "workspaces": [
        { "id": "12345", "name": "Support Team" },
        { "id": "12346", "name": "Sales Team" },
    ] })
    .to_string()
}

/// A transport answering 200 with each body in turn.
pub(crate) fn answering(bodies: &[String]) -> FakeTransport {
    FakeTransport::answering(bodies.iter().map(|body| (200, body.as_str())))
}

/// The settings of the `acme` account.
pub(crate) fn acme() -> FakeSettings {
    FakeSettings::new([("subdomain", "acme")])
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
    finish(run(&request(tool, body), transport, &acme()))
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

/// The URLs of every request sent.
pub(crate) fn urls(transport: &FakeTransport) -> Vec<String> {
    transport.sent.iter().map(|sent| sent.url.clone()).collect()
}

/// Runs `tool` once for each answer in `bodies`, failing at that step: every
/// request's refusal stops the tool with Zendesk QA's answer.
pub(crate) fn fails_at_every_step(tool: &str, body: &Value, bodies: &[String]) {
    for step in 0..bodies.len() {
        let mut answers: Vec<(u16, &str)> = bodies[..step]
            .iter()
            .map(|body| (200, body.as_str()))
            .collect();
        answers.push((500, r#"{"code":13,"message":"internal","details":[]}"#));
        let mut transport = FakeTransport::answering(answers);
        assert_eq!(
            error_of(call(tool, body, &mut transport)),
            "Zendesk QA answered 500: internal",
            "{tool} failing at step {step}"
        );
        assert_eq!(
            transport.sent.len(),
            step + 1,
            "{tool} stops at step {step}"
        );
    }
}

#[test]
fn every_request_carries_the_user_agent_and_no_token() {
    let mut transport = answering(&[workspaces_body()]);
    call("listWorkspaces", &json!({}), &mut transport).unwrap();
    assert_eq!(transport.sent[0].url, format!("{API}/export/workspaces"));
    assert_eq!(transport.sent[0].method, Method::Get);
    assert_eq!(transport.header(0, "user-agent"), Some(USER_AGENT));
    assert!(USER_AGENT.starts_with("mesher-zendesk-qa/"));
    assert_eq!(transport.header(0, "accept"), Some("application/json"));
    assert!(
        transport.header(0, "authorization").is_none(),
        "the host adds the token"
    );
}

#[test]
fn the_subdomain_may_be_given_as_a_host_or_a_url() {
    for given in [
        "acme",
        " ACME ",
        "acme.zendesk.com",
        "https://acme.zendesk.com/qa/settings",
        "http://Acme.Zendesk.com",
    ] {
        let settings = FakeSettings::new([("subdomain", given)]);
        let mut transport = answering(&[workspaces_body()]);
        finish(run(
            &request("listWorkspaces", &json!({})),
            &mut transport,
            &settings,
        ))
        .unwrap();
        assert_eq!(
            transport.sent[0].url,
            format!("{API}/export/workspaces"),
            "{given}"
        );
    }
}

#[test]
fn a_missing_or_wrong_subdomain_is_refused_before_anything_is_sent() {
    let long = "a".repeat(64);
    for (given, wanted) in [
        (None, "the subdomain input is not set"),
        (Some("   "), "the subdomain input is not set"),
        (Some("my_team"), "is not a Zendesk subdomain"),
        (Some("-acme"), "is not a Zendesk subdomain"),
        (Some("acme-"), "is not a Zendesk subdomain"),
        (Some(".zendesk.com"), "is not a Zendesk subdomain"),
        (Some(long.as_str()), "is not a Zendesk subdomain"),
    ] {
        let settings = FakeSettings::new(given.map(|value| ("subdomain", value)));
        let mut transport = FakeTransport::default();
        let answer = finish(run(
            &request("listWorkspaces", &json!({})),
            &mut transport,
            &settings,
        ));
        let message = invalid_of(answer);
        assert!(message.contains(wanted), "{given:?}: {message}");
        assert_eq!(transport.sent.len(), 0);
    }
}

#[test]
fn the_base_url_input_moves_every_request() {
    let settings = FakeSettings::new([("base_url", "https://proxy.test/")]);
    let mut transport = answering(&[workspaces_body()]);
    finish(run(
        &request("listWorkspaces", &json!({})),
        &mut transport,
        &settings,
    ))
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://proxy.test/qa/api/export/workspaces"
    );
    let settings = FakeSettings::new([
        ("base_url", "https://{subdomain}.zendesk.eu"),
        ("subdomain", "acme"),
    ]);
    let mut transport = answering(&[workspaces_body()]);
    finish(run(
        &request("listWorkspaces", &json!({})),
        &mut transport,
        &settings,
    ))
    .unwrap();
    assert_eq!(
        transport.sent[0].url,
        "https://acme.zendesk.eu/qa/api/export/workspaces"
    );
}

#[test]
fn unknown_tools_and_bad_bodies_are_refused() {
    let mut transport = FakeTransport::default();
    assert_eq!(
        call("nope", &json!({}), &mut transport),
        Err(ConnectorError::NotFound("no tool nope".into()))
    );
    let message = invalid_of(call("listReviews", &json!({}), &mut transport));
    assert!(
        message.starts_with("body: missing field `fromDate`"),
        "{message}"
    );
    for id in [json!("ab"), json!(true)] {
        let body = json!({ "fromDate": "2026-11-01", "workspaceId": id });
        let message = invalid_of(call("listReviews", &body, &mut transport));
        assert!(message.contains("an id: digits"), "{message}");
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn every_tool_is_named_and_refuses_a_body_it_does_not_take() {
    for name in TOOLS {
        assert!(name.parse::<Tool>().is_ok(), "{name}");
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(name, &json!({ "bogus": 1 }), &mut transport));
        assert!(message.starts_with("body: "), "{name}: {message}");
    }
}

#[test]
fn refusals_quote_zendesk_qa_with_what_to_do() {
    for (status, body, text) in [
        (
            401,
            r#"{"code":16,"message":"doorman unauthorized","details":[]}"#,
            "Zendesk QA answered 401: doorman unauthorized (the API token or the subdomain is \
             wrong: in Zendesk QA open Settings > Connections, copy the API token of your custom \
             integration, and run mesher zendesk-qa auth login again with the subdomain of \
             acme.zendesk.com)",
        ),
        (
            429,
            r#"{"code":8,"message":"too many requests","details":[]}"#,
            "Zendesk QA answered 429: too many requests (rate limited: Zendesk QA allows 1,500 \
             requests a minute per IP)",
        ),
        (
            400,
            r#"{"code":3,"message":"maximum date range must not exceed a year","details":[]}"#,
            "Zendesk QA answered 400: maximum date range must not exceed a year",
        ),
        (
            400,
            "Please use Zendesk Ticket Import API\n",
            "Zendesk QA answered 400: Please use Zendesk Ticket Import API",
        ),
        (
            400,
            r#"{"error":"max 100 tickets allowed in single request"}"#,
            "Zendesk QA answered 400: max 100 tickets allowed in single request",
        ),
        (503, "", "Zendesk QA answered 503"),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        assert_eq!(
            error_of(call("listWorkspaces", &json!({}), &mut transport)),
            text
        );
    }
}

#[test]
fn unreadable_answers_and_failed_requests_are_errors_of_the_call() {
    for body in ["not json", r#"{"workspaces":{}}"#] {
        let mut transport = FakeTransport::answering([(200, body)]);
        let answer = call("listWorkspaces", &json!({}), &mut transport);
        let Err(ConnectorError::Upstream(message)) = answer else {
            panic!("{answer:?}");
        };
        assert!(
            message.starts_with("Zendesk QA sent an answer that could not be read"),
            "{message}"
        );
    }
    let mut transport = FakeTransport::new([Err(HttpError::Transport("down".into()))]);
    let answer = call("listWorkspaces", &json!({}), &mut transport);
    assert_eq!(
        answer,
        Err(ConnectorError::Upstream("request failed: down".into()))
    );
}

#[test]
fn an_empty_answer_or_a_missing_list_is_an_empty_list() {
    for body in ["", "  ", r#"{"workspaces":null}"#, "{}"] {
        let mut transport = FakeTransport::answering([(200, body)]);
        let answer = ok("listWorkspaces", &json!({}), &mut transport);
        assert_eq!(answer, json!({ "workspaces": [] }), "{body:?}");
    }
}

#[test]
fn dates_and_timestamps_are_checked_before_anything_is_sent() {
    for (text, wanted) in [
        ("2026-11-01", "2026-11-01T00:00:00Z"),
        (" 2024-02-29 ", "2024-02-29T00:00:00Z"),
        ("2000-02-29", "2000-02-29T00:00:00Z"),
        ("2026-11-01T09:30:00Z", "2026-11-01T09:30:00Z"),
        ("2026-11-01T09:30:00.123Z", "2026-11-01T09:30:00.123Z"),
        ("2026-11-01T23:59:60+05:30", "2026-11-01T23:59:60+05:30"),
        ("2026-12-31T00:00:00-08:00", "2026-12-31T00:00:00-08:00"),
    ] {
        assert_eq!(timestamp("fromDate", text, false).unwrap().0, wanted);
    }
    assert_eq!(
        timestamp("toDate", "2026-11-30", true).unwrap().0,
        "2026-11-30T23:59:59Z"
    );
    for text in [
        "",
        "yesterday",
        "2026-13-01",
        "2026-00-10",
        "2026-04-31",
        "2026-02-29",
        "2100-02-29",
        "2026-11-00",
        "2026/11/01",
        "2026-1-01",
        "2026-11-0x",
        "２０２６-11-01",
        "2026-11-01 09:00:00Z",
        "2026-11-01T9:00:00Z",
        "2026-11-01T24:00:00Z",
        "2026-11-01T09:60:00Z",
        "2026-11-01T09:00:61Z",
        "2026-11-01T09-00-00Z",
        "2026-11-01T09:00:00",
        "2026-11-01T09:00:00.Z",
        "2026-11-01T09:00:00+0530",
        "2026-11-01T09:00:00*05:30",
        "2026-11-01T09:00:00+24:00",
        "2026-11-01T09:00:00+05:60",
        "2026-11-01T09:00:00+05-30",
        "2026-11-01T09:00",
        "2026-11-01Té9:00:00Z",
        "2026-11-01T09:00:0é",
    ] {
        let message = match timestamp("fromDate", text, false) {
            Err(Failure::Connector(ConnectorError::InvalidInput(message))) => message,
            other => panic!("{text:?} was taken: {other:?}"),
        };
        assert!(message.starts_with("fromDate "), "{message}");
    }
    let window = Window::new(Some("2025-11-30"), Some("2026-11-30")).unwrap();
    assert_eq!(window.to.as_deref(), Some("2026-11-30T23:59:59Z"));
    assert_eq!(Window::new(None, None).unwrap(), Window::default());
    for (from, to, wanted) in [
        ("2026-11-02", "2026-11-01", "toDate is before fromDate"),
        ("2025-11-01", "2026-11-30", "longer than 366 days"),
    ] {
        match Window::new(Some(from), Some(to)) {
            Err(Failure::Connector(ConnectorError::InvalidInput(message))) => {
                assert!(message.contains(wanted), "{message}");
            }
            other => panic!("{from}..{to} was taken: {other:?}"),
        }
    }
}

#[test]
fn ids_are_digits_as_strings_or_numbers() {
    assert_eq!(
        serde_json::from_value::<Id>(json!(12345)).unwrap(),
        Id("12345".into())
    );
    assert_eq!(
        serde_json::from_value::<Id>(json!(" 7 ")).unwrap(),
        Id("7".into())
    );
    for bad in [json!(""), json!("12a"), json!(-1), json!(1.5), json!(null)] {
        assert!(serde_json::from_value::<Id>(bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn numbers_limits_and_budgets() {
    assert_eq!(number(&json!("85.5")), Some(85.5));
    assert_eq!(number(&json!(3)), Some(3.0));
    assert_eq!(number(&json!("n/a")), None);
    assert_eq!(number(&json!(true)), None);
    assert_eq!(limit_of(None, 5, 10).ok(), Some(5));
    assert_eq!(limit_of(Some(10), 5, 10).ok(), Some(10));
    for bad in [0, 11] {
        assert_eq!(
            limit_of(Some(bad), 5, 10),
            Err(Failure::Connector(ConnectorError::InvalidInput(
                "limit must be 1 to 10".into()
            )))
        );
    }
    let mut budget = Budget::default();
    for _ in 0..qa::MAX_REQUESTS {
        assert!(budget.take());
    }
    assert!(!budget.take());
}

#[test]
fn a_listing_follows_pagination_however_the_api_counts() {
    let page = |items: usize, pagination: Value| {
        json!({ "users": vec![json!({ "id": "1" }); items], "pagination": pagination }).to_string()
    };
    let api = Api::new(&acme()).unwrap();
    let listing = Listing {
        path: "/export/x".into(),
        query: vec![
            ("fromDate", Some("2026-11-01T00:00:00Z".into())),
            ("toDate", None),
        ],
        key: "users",
    };
    // Counts as strings, a page size of 0 read as the one asked for.
    let mut transport = answering(&[
        page(100, json!({ "page": "1", "pageSize": "0", "total": "150" })),
        page(50, json!({ "page": 2, "pageSize": 100, "total": 150 })),
    ]);
    let found = listing
        .collect(&api, &mut transport, usize::MAX, &mut Budget::default())
        .unwrap();
    assert_eq!((found.items.len(), found.more), (150, false));
    assert_eq!(
        urls(&transport),
        [
            format!("{API}/export/x?fromDate=2026-11-01T00%3A00%3A00Z&page=1&pageSize=100"),
            format!("{API}/export/x?fromDate=2026-11-01T00%3A00%3A00Z&page=2&pageSize=100"),
        ]
    );
    // No total: one page.
    let mut transport = answering(&[page(3, json!({ "page": 1 }))]);
    let found = listing
        .collect(&api, &mut transport, usize::MAX, &mut Budget::default())
        .unwrap();
    assert_eq!((found.items.len(), found.more), (3, false));
    // An empty page ends the list, whatever the total says.
    let mut transport = answering(&[page(0, json!({ "total": 10 }))]);
    let found = listing
        .collect(&api, &mut transport, 5, &mut Budget::default())
        .unwrap();
    assert_eq!((found.items.len(), found.more), (0, false));
    // A limit inside the first page.
    let mut transport = answering(&[page(4, json!({ "total": 4 }))]);
    let found = listing
        .collect(&api, &mut transport, 2, &mut Budget::default())
        .unwrap();
    assert_eq!((found.items.len(), found.more), (2, true));
    // A spent budget sends nothing.
    let mut budget = Budget::default();
    while budget.take() {}
    let mut transport = FakeTransport::default();
    let found = listing
        .collect(&api, &mut transport, 2, &mut budget)
        .unwrap();
    assert_eq!((found.items.len(), found.more), (0, true));
}

#[test]
fn off_wasm_nothing_is_sent() {
    let sent = ZendeskQa::call_tool(request("listWorkspaces", &json!({})));
    assert!(
        matches!(
            &sent,
            Err(ConnectorError::InvalidInput(_) | ConnectorError::Upstream(_))
        ),
        "{sent:?}"
    );
}

#[test]
fn ships_its_skill_and_a_complete_manifest() {
    let manifest: Value = serde_json::from_str(MANIFEST).unwrap();
    assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(
        manifest["permissions"]["http"]["allow"],
        json!(["https://*.zendesk.com"])
    );
    assert_eq!(manifest["inputs"][0]["name"], "subdomain");
    assert_eq!(manifest["inputs"][0]["required"], true);
    assert_eq!(manifest["inputs"][1]["name"], "base_url");
    assert_eq!(manifest["inputs"][1]["default"], json!(DEFAULT_BASE_URL));
    assert_eq!(
        manifest["auth"],
        json!({ "required": true, "schemes": [{ "type": "bearer" }] })
    );
    let instructions = manifest["instructions"].as_str().unwrap();
    assert!(instructions.contains("skill://zendesk-qa/quality-reviews/SKILL.md"));
    let skill = ZendeskQa::skills()
        .read("skill://quality-reviews/SKILL.md")
        .expect("the skill");
    let tools = manifest["tools"].as_array().unwrap();
    assert_eq!(tools.len(), TOOLS.len());
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(TOOLS.contains(&name), "{name}");
        assert!(
            skill.contains(&format!("### {name}")),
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
fn a_list_that_is_not_a_list_or_a_refused_request_stops_every_tool() {
    let not_a_list = |key: &str| json!({ key: {} }).to_string();
    let workspace = json!({ "workspaceId": "12345" });
    let window = json!({ "fromDate": "2026-11-01" });
    let one_quiz = json!({ "quizId": "1" });
    let cases: Vec<(&str, Value, Vec<String>)> = vec![
        (
            "listWorkspaces",
            json!({ "workspaceId": "12345", "include": ["scorecards"] }),
            vec![workspaces_body(), not_a_list("data")],
        ),
        (
            "listWorkspaces",
            json!({ "workspaceId": "12345", "include": ["users"] }),
            vec![workspaces_body(), not_a_list("users")],
        ),
        ("listCsat", window.clone(), vec![not_a_list("tickets")]),
        ("listAutoqa", window.clone(), vec![not_a_list("rows")]),
        (
            "listReviews",
            json!({ "fromDate": "2026-11-01", "workspaceId": "12345" }),
            vec![not_a_list("conversations")],
        ),
        ("getQuizzes", json!({}), vec![not_a_list("quizzes")]),
        (
            "getQuizzes",
            json!({}),
            vec!["{}".to_owned(), not_a_list("leaderboardUsers")],
        ),
        (
            "getQuizzes",
            one_quiz,
            vec!["{}".to_owned(), not_a_list("responses")],
        ),
    ];
    for (tool, body, bodies) in cases {
        let mut transport = answering(&bodies);
        let answer = call(tool, &body, &mut transport);
        assert!(
            matches!(&answer, Err(ConnectorError::Upstream(m)) if m.contains("is not a list")),
            "{tool}: {answer:?}"
        );
    }
    let mut stats = window.clone();
    stats["workspaceId"] = workspace["workspaceId"].clone();
    for (tool, body) in [
        ("findUsers", json!({})),
        ("listCsat", window.clone()),
        ("reviewStats", stats),
        (
            "searchConversations",
            json!({ "customerEmail": "alice@example.com" }),
        ),
        ("getQuizzes", json!({ "quizId": "1", "responseId": "2" })),
    ] {
        fails_at_every_step(tool, &body, &["{}".to_owned()]);
    }
}

#[test]
fn every_window_is_checked() {
    let mut transport = FakeTransport::default();
    for (tool, body) in [
        (
            "reviewStats",
            json!({ "fromDate": "2026-11-01", "toDate": "late" }),
        ),
        ("listReviews", json!({ "fromDate": "20x6-11-01" })),
        ("listReviews", json!({ "fromDate": "2026-1x-01" })),
    ] {
        let message = invalid_of(call(tool, &body, &mut transport));
        assert!(message.contains("is not a date"), "{message}");
    }
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn a_listing_stops_at_the_limit_even_when_pages_follow() {
    let api = Api::new(&acme()).unwrap();
    let listing = Listing {
        path: "/export/x".into(),
        query: Vec::new(),
        key: "users",
    };
    let page = json!({ "users": vec![json!({ "id": "1" }); 4], "pagination": { "total": 400 } });
    let mut transport = answering(&[page.to_string()]);
    let found = listing
        .collect(&api, &mut transport, 2, &mut Budget::default())
        .unwrap();
    assert_eq!((found.items.len(), found.more), (2, true));
    assert_eq!(transport.sent.len(), 1);
}
