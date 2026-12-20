// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What reads answer: refusal texts, calls and insights in every shape,
//! and the account with refused or cut parts.

use super::*;

/// The error `getCompany`... any first request answers with `answer`.
fn refusal_text(answer: Response) -> String {
    let mut transport = FakeTransport::new([Ok(answer)]);
    error_of(call("getAccount", &json!({}), &mut transport))
}

#[test]
fn refusals_quote_aircall_with_a_hint() {
    let cases = [
        (
            404,
            r#"{"error": "Not Found", "troubleshoot": "Call not found."}"#,
            "Aircall answered 404: Not Found: Call not found. Check the id",
        ),
        (
            400,
            r#"{"troubleshoot": "from must be a number"}"#,
            "Aircall answered 400: from must be a number",
        ),
        (
            400,
            r#"{"error": "Bad Request"}"#,
            "Aircall answered 400: Bad Request",
        ),
        (
            422,
            r#"{"errors": []}"#,
            r#"Aircall answered 422: {"errors": []}"#,
        ),
        (502, "Bad gateway", "Aircall answered 502: Bad gateway"),
        (500, "", "Aircall answered 500"),
        (
            403,
            r#"{"error": "Forbidden", "troubleshoot": "Forbidden access: company is not verified."}"#,
            "Aircall answered 403: Forbidden: Forbidden access: company is not verified",
        ),
        (
            429,
            r#"{"message": "Too Many Requests"}"#,
            "Aircall answered 429: Too Many Requests. Aircall takes 120 requests a minute per \
             company: wait a minute and retry",
        ),
    ];
    for (status, body, text) in cases {
        assert_eq!(refusal_text(response(status, body)), text);
    }
    let mut limited = response(429, r#"{"message": "Too Many Requests"}"#);
    limited
        .headers
        .push(("x-aircallapi-reset".into(), "1797681660".into()));
    assert!(
        refusal_text(limited.clone()).ends_with("wait until 2026-12-19T12:01:00Z and retry"),
        "{}",
        refusal_text(limited)
    );
    let mut odd = response(429, "");
    odd.headers
        .push(("x-aircallapi-reset".into(), "soon".into()));
    assert!(refusal_text(odd).ends_with("wait until soon and retry"));
}

/// A call as `/v1/calls/<id>` answers it, changed by `over`.
fn a_call(over: &Value) -> Value {
    let mut call = json!({
        "id": 900, "direction": "inbound", "status": "done", "missed_call_reason": null,
        "started_at": 1_797_585_242, "answered_at": 1_797_585_250, "ended_at": 1_797_585_640,
        "duration": 398, "raw_digits": "+1 900-111-2222", "user": null, "contact": null,
        "number": null, "comments": [], "tags": [], "teams": [], "archived": false,
        "recording": null, "voicemail": null, "asset": null,
    });
    for (key, value) in over.as_object().unwrap() {
        call[key] = value.clone();
    }
    json!({ "call": call })
}

#[test]
fn find_calls_takes_seconds_iso_times_and_every_filter() {
    let calls = json!({
        "meta": { "total": 2, "next_page_link": null },
        "calls": [
            a_call(&json!({ "answered_at": null, "contact": { "id": 9, "first_name": " ", "last_name": null } }))["call"],
            a_call(&json!({ "id": 901, "direction": "outbound", "answered_at": null }))["call"],
        ],
    })
    .to_string();
    let mut transport = FakeTransport::answering([(200, calls.as_str())]);
    let got = ok(
        "findCalls",
        &json!({
            "from": 1_797_552_000, "to": "2026-12-18T12:00:00+01:00", "direction": "outbound",
            "phoneNumber": "+1 (900) 111-2222", "user": "457", "tags": [679, "680"],
            "missed": false,
        }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /v1/calls/search?from=1797552000&to=1797591600&order=desc&direction=outbound\
         &phone_number=%2B19001112222&user_id=457&tags[]=679&tags[]=680&fetch_contact=true\
         &page=1&per_page=20"
    );
    assert_eq!(got["count"], 1, "{got}");
    assert_eq!(got["calls"][0]["id"], 901);
    assert_eq!(got["calls"][0]["missed"], false);
    let mut transport = FakeTransport::answering([(200, calls.as_str())]);
    let got = ok("findCalls", &json!({ "missed": true }), &mut transport);
    assert_eq!(got["calls"][0]["missed"], true, "unanswered inbound");
    assert_eq!(got["calls"][0]["contact"]["name"], Value::Null);
}

#[test]
fn a_user_email_or_tag_name_that_matches_nothing_is_a_tool_error() {
    let mut transport = FakeTransport::answering([(200, r#"{"user": {}}"#)]);
    let text = error_of(call(
        "findCalls",
        &json!({ "user": "nobody@northwind.io" }),
        &mut transport,
    ));
    assert_eq!(text, r#"Aircall found no user "nobody@northwind.io""#);
    let tags =
        json!({ "meta": {}, "tags": [{ "id": 1, "name": "Billing" }, { "id": 2, "name": "VIP" }] })
            .to_string();
    let mut transport = FakeTransport::answering([(200, tags.as_str())]);
    let text = error_of(call(
        "findCalls",
        &json!({ "tags": ["vip", "billing", "Refund"] }),
        &mut transport,
    ));
    assert_eq!(
        text,
        r#"no tag is named "Refund"; the tags are: Billing, VIP"#
    );
    assert_eq!(transport.sent.len(), 1, "the tags are read once");
    let mut transport = FakeTransport::answering([(200, r#"{"tags": []}"#)]);
    let text = error_of(call(
        "annotateCall",
        &json!({ "id": 1, "tags": ["VIP"] }),
        &mut transport,
    ));
    assert!(text.ends_with("the tags are: none"), "{text}");
}

#[test]
fn get_call_shows_every_insight_and_who_spoke() {
    let call = a_call(&json!({
        "user": { "id": 456, "name": "Maya Patel" },
        "recording_short_url": "https://short-urls.aircall.io/v1/abc",
        "conference_participants": [{ "id": 458, "name": "Vera Martin", "type": "user" }],
    }))
    .to_string();
    let topics = r#"{"topic": {"content": ["pricing", "renewal"]}}"#;
    let sentiments = r#"{"sentiment": {"participants": [
        {"phone_number": "+19001112222", "value": "POSITIVE", "type": "external"},
        {"user_id": 458, "value": "NEUTRAL", "type": "internal"}]}}"#;
    let transcription = r#"{"transcription": {"type": "voicemail", "content": {"language": "en",
        "utterances": [{"start_time": 1.5, "text": "Hi", "participant_type": "internal", "user_id": 999},
                       {"start_time": 2.0, "text": "Hello", "participant_type": "external"}]}}}"#;
    let mut transport = FakeTransport::answering([
        (200, call.as_str()),
        (200, topics),
        (200, sentiments),
        (
            404,
            r#"{"error": "Not Found", "troubleshoot": "Not found error: call_id not found."}"#,
        ),
        (
            500,
            r#"{"error": "Internal Server Error", "troubleshoot": "unknown error"}"#,
        ),
        (200, transcription),
    ]);
    let got = ok(
        "getCall",
        &json!({ "id": 900, "include": ["topics", "sentiments", "actionItems", "summary", "transcription"] }),
        &mut transport,
    );
    assert_eq!(
        got["call"]["recording"],
        "https://short-urls.aircall.io/v1/abc"
    );
    assert_eq!(got["topics"], json!(["pricing", "renewal"]));
    assert_eq!(
        got["sentiments"],
        json!([
            { "speaker": "+19001112222", "value": "POSITIVE" },
            { "speaker": "Vera Martin", "value": "NEUTRAL" },
        ])
    );
    assert_eq!(got["actionItems"], Value::Null);
    assert_eq!(
        got["errors"],
        json!({ "summary": "Aircall answered 500: Internal Server Error: unknown error" })
    );
    assert_eq!(
        got["transcription"]["utterances"],
        json!([
            { "start": 1.5, "speaker": "user 999", "text": "Hi" },
            { "start": 2.0, "speaker": "caller", "text": "Hello" },
        ])
    );
    let going = a_call(&json!({ "status": "answered" })).to_string();
    let mut transport = FakeTransport::answering([(200, going.as_str())]);
    let got = ok("getCall", &json!({ "id": 900 }), &mut transport);
    assert_eq!(
        got["insightsSkipped"],
        "the call has not ended: Aircall makes its insights after the call"
    );
    let mut transport = FakeTransport::answering([(200, going.as_str())]);
    let got = ok(
        "getCall",
        &json!({ "id": 900, "include": [] }),
        &mut transport,
    );
    assert_eq!(got.get("insightsSkipped"), None, "{got}");
}

/// A page of `key` holding `items`, linking a next page or not.
fn page(key: &str, items: &Value, next: bool) -> String {
    let link = if next {
        json!("https://api.aircall.io/v1/next")
    } else {
        Value::Null
    };
    json!({ "meta": { "next_page_link": link }, key: items }).to_string()
}

#[test]
fn get_account_names_refused_and_cut_parts() {
    let company =
        r#"{"company": {"name": "Northwind Supply", "users_count": 1000, "numbers_count": 1}}"#;
    let users = page("users", &json!([{ "id": 1, "name": "A" }]), true);
    let refused =
        r#"{"error": "Forbidden", "troubleshoot": "Forbidden access: insufficient scope."}"#;
    let mut answers = vec![(200, company)];
    answers.extend(std::iter::repeat_n((200, users.as_str()), 20));
    answers.push((403, refused));
    answers.push((403, refused));
    let mut transport = FakeTransport::answering(answers);
    let got = ok(
        "getAccount",
        &json!({ "include": ["users", "numbers"] }),
        &mut transport,
    );
    assert_eq!(got["users"].as_array().unwrap().len(), 20);
    assert_eq!(got["users"][0]["availability"], Value::Null);
    assert_eq!(got["truncated"], json!(["users"]));
    assert_eq!(
        got["errors"],
        json!({
            "availability": "Aircall answered 403: Forbidden: Forbidden access: insufficient scope",
            "numbers": "Aircall answered 403: Forbidden: Forbidden access: insufficient scope",
        })
    );
    assert_eq!(got.get("numbers"), None);
    assert_eq!(line_of(&transport, 20), "GET /v2/users?page=20&per_page=50");
}

#[test]
fn find_contacts_oldest_first() {
    let mut transport =
        FakeTransport::answering([(200, r#"{"meta": {"total": 0}, "contacts": []}"#)]);
    let got = ok(
        "findContacts",
        &json!({ "sort": "oldest", "page": 3, "limit": 50 }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET /v1/contacts?order_by=created_at&order=asc&page=3&per_page=50"
    );
    assert_eq!(got["nextPage"], Value::Null);
}
