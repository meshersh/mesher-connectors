// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::ConnectorError;
use mesher_sdk::http::HttpError;
use serde_json::{Value, json};

use super::contacts::{groups, lists, segments, senders};
use super::{
    LIST, SEGMENT, SINGLE_SEND, answering, call, error_of, fails_at_every_step, ok, refuses, sent,
};

fn created() -> String {
    json!({
        "id": SINGLE_SEND, "name": "December newsletter", "status": "draft",
        "send_to": { "list_ids": [LIST], "segment_ids": [], "all": false },
        "email_config": { "subject": "What's new", "sender_id": 1234, "suppression_group_id": 4521 },
        "_metadata": { "self": "x" },
    })
    .to_string()
}

fn scheduled() -> String {
    json!({ "send_at": "2025-12-22T17:00:00Z", "status": "scheduled" }).to_string()
}

fn newsletter() -> Value {
    json!({
        "name": " December newsletter ",
        "subject": "What's new",
        "html": "<p>Hi</p>",
        "sender": "news@example.com",
        "lists": ["Newsletter"],
        "unsubscribeGroup": "newsletter",
        "categories": ["newsletter"],
        "sendAt": "2025-12-22T09:00:00-08:00",
    })
}

#[test]
fn a_single_send_is_created_by_names_and_scheduled() {
    let mut transport = answering(&[senders(), lists(), groups(), created(), scheduled()]);
    let answer = ok("createSingleSend", &newsletter(), &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/verified_senders".to_owned(),
            "GET /v3/marketing/lists?page_size=1000".to_owned(),
            "GET /v3/asm/groups".to_owned(),
            "POST /v3/marketing/singlesends".to_owned(),
            format!("PUT /v3/marketing/singlesends/{SINGLE_SEND}/schedule"),
        ]
    );
    assert_eq!(
        transport.body(3),
        json!({
            "name": "December newsletter",
            "send_to": { "list_ids": [LIST], "segment_ids": [], "all": false },
            "email_config": {
                "subject": "What's new",
                "html_content": "<p>Hi</p>",
                "editor": "code",
                "sender_id": 1234,
                "suppression_group_id": 4521,
            },
            "categories": ["newsletter"],
        })
    );
    assert_eq!(
        transport.body(4),
        json!({ "send_at": "2025-12-22T17:00:00Z" })
    );
    assert_eq!(answer["scheduled"], true);
    assert_eq!(answer["singleSend"]["status"], "scheduled");
    assert_eq!(answer["singleSend"]["send_at"], "2025-12-22T17:00:00Z");
    assert!(answer["singleSend"].get("_metadata").is_none());
}

#[test]
fn ids_need_no_lookup_and_a_design_makes_a_draft() {
    let mut transport = answering(&[segments(), created()]);
    let body = json!({
        "name": "Webinar invite",
        "designId": "e8a5b2c1",
        "segments": ["opened last 30 days"],
        "sender": 1234,
        "unsubscribeGroup": "4521",
    });
    let answer = ok("createSingleSend", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/marketing/segments/2.0",
            "POST /v3/marketing/singlesends"
        ]
    );
    assert_eq!(
        transport.body(1),
        json!({
            "name": "Webinar invite",
            "send_to": { "list_ids": [], "segment_ids": [SEGMENT], "all": false },
            "email_config": { "design_id": "e8a5b2c1", "sender_id": 1234, "suppression_group_id": 4521 },
        })
    );
    assert_eq!(answer["scheduled"], false);
    assert_eq!(answer["singleSend"]["status"], "draft");
    let mut transport = answering(&[created(), scheduled()]);
    let body = json!({
        "name": "Everyone",
        "subject": "Hi",
        "text": "Plain hi",
        "sender": "1234",
        "lists": [],
        "allContacts": true,
        "customUnsubscribeUrl": "https://example.com/unsubscribe",
        "sendAt": " NOW ",
    });
    ok("createSingleSend", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "POST /v3/marketing/singlesends".to_owned(),
            format!("PUT /v3/marketing/singlesends/{SINGLE_SEND}/schedule"),
        ]
    );
    assert_eq!(
        transport.body(0)["email_config"],
        json!({
            "subject": "Hi",
            "plain_content": "Plain hi",
            "generate_plain_content": false,
            "editor": "code",
            "sender_id": 1234,
            "custom_unsubscribe_url": "https://example.com/unsubscribe",
        })
    );
    assert_eq!(transport.body(0)["send_to"]["all"], true);
    assert_eq!(transport.body(1), json!({ "send_at": "now" }));
    let mut transport = answering(&[created()]);
    ok(
        "createSingleSend",
        &json!({ "name": "Bare draft" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0)["email_config"],
        json!({ "editor": "code" })
    );
}

#[test]
fn a_single_send_sendgrid_would_refuse_is_refused_first() {
    let many: Vec<String> = (0..51).map(|n| format!("List {n}")).collect();
    let segs: Vec<String> = (0..11).map(|n| format!("Segment {n}")).collect();
    let cats: Vec<String> = (0..11).map(|n| format!("c{n}")).collect();
    for (body, message) in [
        (json!({ "name": " " }), "name is 1 to 100 characters"),
        (
            json!({ "name": "x".repeat(101) }),
            "name is 1 to 100 characters",
        ),
        (
            json!({ "name": "n", "designId": "d", "html": "<p>" }),
            "a designId brings its own subject and content",
        ),
        (
            json!({ "name": "n", "designId": "d", "subject": "s" }),
            "a designId brings its own subject and content",
        ),
        (
            json!({ "name": "n", "lists": many }),
            "at most 50 lists and 10 segments",
        ),
        (
            json!({ "name": "n", "segments": segs }),
            "at most 50 lists and 10 segments",
        ),
        (
            json!({ "name": "n", "allContacts": true, "segments": [SEGMENT] }),
            "allContacts sends to everyone",
        ),
        (
            json!({ "name": "n", "unsubscribeGroup": 1, "customUnsubscribeUrl": "https://x" }),
            "not both",
        ),
        (
            json!({ "name": "n", "categories": cats }),
            "at most 10 categories",
        ),
        (
            json!({ "name": "n", "sendAt": "now" }),
            "to send it, also give: subject with html or text (or a designId); lists, segments or allContacts; sender; unsubscribeGroup or customUnsubscribeUrl (or leave out sendAt to save a draft)",
        ),
        (
            json!({ "name": "n", "subject": "s", "sendAt": "now", "lists": [LIST], "sender": 1, "unsubscribeGroup": 1 }),
            "to send it, also give: subject with html or text (or a designId) (or",
        ),
        (
            json!({ "name": "n", "html": "<p>", "sendAt": "now", "allContacts": true, "sender": 1, "customUnsubscribeUrl": "https://x" }),
            "also give: subject with html",
        ),
        (
            json!({ "name": "n", "sendAt": "next week" }),
            "sendAt must be Unix seconds",
        ),
    ] {
        refuses("createSingleSend", &body, message);
    }
}

#[test]
fn names_that_match_nothing_list_what_there_is() {
    let mut transport = answering(&[senders()]);
    let body = json!({ "name": "n", "sender": "nobody@example.com" });
    assert_eq!(
        error_of(call("createSingleSend", &body, &mut transport)),
        "no sender \"nobody@example.com\"; there is: news@example.com (1234)"
    );
    let mut transport = answering(&[json!([]).to_string()]);
    let body = json!({ "name": "n", "unsubscribeGroup": "Weekly" });
    assert_eq!(
        error_of(call("createSingleSend", &body, &mut transport)),
        "no unsubscribe group \"Weekly\"; there is: none"
    );
}

#[test]
fn segments_and_senders_are_looked_up() {
    let mut transport = answering(&[segments()]);
    let body = json!({ "name": "n", "segments": ["Nope"] });
    assert_eq!(
        error_of(call("createSingleSend", &body, &mut transport)),
        format!("no segment \"Nope\"; there is: Opened last 30 days ({SEGMENT})")
    );
    fails_at_every_step(
        "getMarketingSetup",
        &json!({ "include": ["senders"] }),
        &[senders()],
    );
}

#[test]
fn a_draft_that_cannot_be_scheduled_is_named() {
    let mut answers: Vec<(u16, String)> = [senders(), lists(), groups(), created()]
        .into_iter()
        .map(|body| (200, body))
        .collect();
    answers.push((
        400,
        r#"{"errors":[{"field":"send_at","message":"must be in the future"}]}"#.into(),
    ));
    let mut transport = FakeTransport::answering(
        answers
            .iter()
            .map(|(status, body)| (*status, body.as_str())),
    );
    assert_eq!(
        error_of(call("createSingleSend", &newsletter(), &mut transport)),
        format!(
            "created the draft Single Send {SINGLE_SEND}, but scheduling it failed: SendGrid answered 400: send_at: must be in the future; fix that and call scheduleSingleSend with this id"
        )
    );
    let mut transport = FakeTransport::new(
        [senders(), lists(), groups(), created()]
            .iter()
            .map(|body| Ok(mesher_connectors_kit::fake::response(200, body)))
            .chain([Err(HttpError::Transport("down".into()))]),
    );
    assert_eq!(
        call("createSingleSend", &newsletter(), &mut transport),
        Err(ConnectorError::Upstream("request failed: down".into()))
    );
    let mut transport = answering(&[senders(), lists(), groups(), created(), "{}".into()]);
    let answer = ok("createSingleSend", &newsletter(), &mut transport);
    assert_eq!(answer["singleSend"]["status"], Value::Null);
    fails_at_every_step(
        "createSingleSend",
        &json!({ "name": "n", "segments": ["Opened last 30 days"] }),
        &[segments(), created()],
    );
    let body = newsletter();
    let mut transport = answering(&[senders(), "{}".into()]);
    assert!(call("createSingleSend", &body, &mut transport).is_err());
    let mut transport = answering(&[senders(), lists(), "{}".into()]);
    assert!(call("createSingleSend", &body, &mut transport).is_err());
    let mut transport = answering(&[senders(), lists(), groups(), "not json".into()]);
    assert!(call("createSingleSend", &body, &mut transport).is_err());
}

#[test]
fn a_single_send_is_sent_scheduled_or_unscheduled() {
    let path = format!("/v3/marketing/singlesends/{SINGLE_SEND}/schedule");
    for (body, method, sent_body, answer_body) in [
        (
            json!({ "id": SINGLE_SEND, "sendAt": "now" }),
            "PUT",
            Some(json!({ "send_at": "now" })),
            json!({ "send_at": "2025-12-19T03:40:00Z", "status": "scheduled" }),
        ),
        (
            json!({ "id": format!(" {SINGLE_SEND} "), "sendAt": 1766422800 }),
            "PUT",
            Some(json!({ "send_at": "2025-12-22T17:00:00Z" })),
            json!({ "send_at": "2025-12-22T17:00:00Z", "status": "scheduled" }),
        ),
        (
            json!({ "id": SINGLE_SEND, "cancel": true }),
            "DELETE",
            None,
            json!({ "send_at": "2025-12-22T17:00:00Z", "status": "draft" }),
        ),
    ] {
        let mut transport = answering(&[answer_body.to_string()]);
        let answer = ok("scheduleSingleSend", &body, &mut transport);
        assert_eq!(sent(&transport), [format!("{method} {path}")]);
        if let Some(sent_body) = sent_body {
            assert_eq!(transport.body(0), sent_body);
        }
        assert_eq!(
            answer,
            json!({ "id": SINGLE_SEND, "status": answer_body["status"], "sendAt": answer_body["send_at"] })
        );
    }
    for (body, message) in [
        (
            json!({ "id": " ", "sendAt": "now" }),
            "id is the Single Send's id",
        ),
        (json!({ "id": SINGLE_SEND }), "give sendAt"),
        (
            json!({ "id": SINGLE_SEND, "sendAt": "now", "cancel": true }),
            "give sendAt",
        ),
        (
            json!({ "id": SINGLE_SEND, "sendAt": "later" }),
            "sendAt must be Unix seconds",
        ),
    ] {
        refuses("scheduleSingleSend", &body, message);
    }
    fails_at_every_step(
        "scheduleSingleSend",
        &json!({ "id": SINGLE_SEND, "cancel": true }),
        &["{}".into()],
    );
    fails_at_every_step(
        "scheduleSingleSend",
        &json!({ "id": SINGLE_SEND, "sendAt": "now" }),
        &["{}".into()],
    );
}

fn page() -> String {
    json!({
        "result": [
            { "id": SINGLE_SEND, "name": "December newsletter", "status": "triggered", "_metadata": { "self": "x" } },
            { "id": "ab", "name": "A/B test", "status": "triggered" },
            { "id": "draft", "name": "Draft", "status": "draft" },
        ],
        "_metadata": { "next": "https://api.sendgrid.com/v3/marketing/singlesends?page_size=3&page_token=next1" },
    })
    .to_string()
}

#[test]
fn single_sends_are_listed_with_their_stats() {
    let stats = json!({
        "results": [
            { "id": "ab", "ab_phase": "send", "ab_variation": "v1", "stats": { "delivered": 5 } },
            { "id": SINGLE_SEND, "ab_phase": "test", "stats": { "delivered": 1 } },
            { "id": SINGLE_SEND, "ab_phase": "all", "stats": { "delivered": 9810 } },
        ],
        "_metadata": {},
    });
    let mut transport = answering(&[page(), stats.to_string()]);
    let body = json!({ "pageSize": 3, "pageToken": "first" });
    let answer = ok("listSingleSends", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/marketing/singlesends?page_size=3&page_token=first".to_owned(),
            format!(
                "GET /v3/marketing/stats/singlesends?singlesend_ids={SINGLE_SEND},ab,draft&page_size=50"
            ),
        ]
    );
    assert_eq!(answer["nextPageToken"], "next1");
    assert_eq!(
        answer["singleSends"][0],
        json!({ "id": SINGLE_SEND, "name": "December newsletter", "status": "triggered", "stats": { "delivered": 9810 } })
    );
    assert_eq!(answer["singleSends"][1]["stats"], json!({ "delivered": 5 }));
    assert_eq!(answer["singleSends"][2]["stats"], Value::Null);
}

#[test]
fn single_sends_list_without_stats_when_asked_or_empty() {
    let mut transport = answering(&[page()]);
    let answer = ok(
        "listSingleSends",
        &json!({ "stats": false }),
        &mut transport,
    );
    assert_eq!(
        sent(&transport),
        ["GET /v3/marketing/singlesends?page_size=25"]
    );
    assert!(answer["singleSends"][0].get("stats").is_none());
    let mut transport = answering(&[json!({ "result": [] }).to_string()]);
    let answer = ok("listSingleSends", &json!({}), &mut transport);
    assert_eq!(answer, json!({ "singleSends": [], "nextPageToken": null }));
    for size in [0, 26] {
        refuses(
            "listSingleSends",
            &json!({ "pageSize": size }),
            "pageSize must be 1 to 25",
        );
    }
    fails_at_every_step(
        "listSingleSends",
        &json!({}),
        &[page(), json!({ "results": [] }).to_string()],
    );
    for answers in [vec![page(), "{}".into()], vec!["{}".into()]] {
        let mut transport = answering(&answers);
        assert!(call("listSingleSends", &json!({}), &mut transport).is_err());
    }
}
