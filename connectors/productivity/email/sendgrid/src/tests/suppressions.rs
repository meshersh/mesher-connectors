// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::contacts::groups;
use super::{answering, call, error_of, fails_at_every_step, ok, refuses, sent};

fn bounce() -> String {
    json!([{ "created": 1766130000, "email": "ada@example.com", "reason": "550 5.1.1 no such user", "status": "5.1.1" }])
        .to_string()
}

fn group_suppressions() -> String {
    json!({ "suppressions": [
        { "id": 4521, "name": "Newsletter", "description": "Monthly", "is_default": true, "suppressed": true },
        { "id": 4522, "name": "Offers", "description": "Deals", "is_default": false, "suppressed": false },
    ] })
    .to_string()
}

#[test]
fn an_address_is_checked_on_every_list() {
    let mut transport = FakeTransport::answering([
        (200, bounce().as_str()),
        (200, "[]"),
        (404, r#"{"errors":[{"message":"not found"}]}"#),
        (200, ""),
        (200, "{}"),
        (200, group_suppressions().as_str()),
    ]);
    let answer = ok(
        "findSuppressions",
        &json!({ "email": " ada+news@example.com " }),
        &mut transport,
    );
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/suppression/bounces/ada%2Bnews%40example.com",
            "GET /v3/suppression/blocks/ada%2Bnews%40example.com",
            "GET /v3/suppression/invalid_emails/ada%2Bnews%40example.com",
            "GET /v3/suppression/spam_reports/ada%2Bnews%40example.com",
            "GET /v3/asm/suppressions/global/ada%2Bnews%40example.com",
            "GET /v3/asm/suppressions/ada%2Bnews%40example.com",
        ]
    );
    assert_eq!(
        answer,
        json!({
            "email": "ada+news@example.com",
            "suppressed": true,
            "bounces": serde_json::from_str::<serde_json::Value>(&bounce()).unwrap(),
            "blocks": [],
            "invalidEmails": [],
            "spamReports": [],
            "globalUnsubscribe": false,
            "groupUnsubscribes": [{ "id": 4521, "name": "Newsletter" }],
        })
    );
}

#[test]
fn a_global_unsubscribe_alone_suppresses() {
    let mut transport = answering(&[
        "[]".into(),
        "[]".into(),
        "[]".into(),
        "[]".into(),
        json!({ "recipient_email": "ada@example.com" }).to_string(),
        json!({ "suppressions": [] }).to_string(),
    ]);
    let answer = ok(
        "findSuppressions",
        &json!({ "email": "ada@example.com" }),
        &mut transport,
    );
    assert_eq!(answer["suppressed"], true);
    assert_eq!(answer["globalUnsubscribe"], true);
    let mut transport = answering(&[
        "[]".into(),
        "[]".into(),
        "[]".into(),
        "[]".into(),
        "{}".into(),
        "{}".into(),
    ]);
    let answer = ok(
        "findSuppressions",
        &json!({ "email": "ada@example.com" }),
        &mut transport,
    );
    assert_eq!(answer["suppressed"], false);
    assert_eq!(answer["groupUnsubscribes"], json!([]));
}

#[test]
fn a_suppression_list_is_paged() {
    let mut transport = answering(&[bounce()]);
    let body = json!({ "kind": "bounces", "since": "2025-12-01", "until": 1766422800, "limit": 1, "offset": 10, "search": " ada " });
    let answer = ok("findSuppressions", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /v3/suppression/bounces?start_time=1764547200&end_time=1766422800&limit=1&offset=10&email=ada"
        ]
    );
    assert_eq!(answer["kind"], "bounces");
    assert_eq!(answer["more"], true);
    for (kind, path) in [
        ("blocks", "/v3/suppression/blocks"),
        ("invalidEmails", "/v3/suppression/invalid_emails"),
        ("spamReports", "/v3/suppression/spam_reports"),
        ("unsubscribes", "/v3/suppression/unsubscribes"),
    ] {
        let mut transport = answering(&["[]".into()]);
        let answer = ok(
            "findSuppressions",
            &json!({ "kind": kind, "search": " " }),
            &mut transport,
        );
        assert_eq!(sent(&transport), [format!("GET {path}?limit=50")]);
        assert_eq!(
            answer,
            json!({ "kind": kind, "entries": [], "more": false })
        );
    }
}

#[test]
fn a_check_needs_an_email_or_a_kind() {
    for (body, message) in [
        (json!({}), "give email (to check one address) or kind"),
        (json!({ "email": " " }), "give email"),
        (
            json!({ "email": "a@b.co", "kind": "bounces" }),
            "give email",
        ),
        (
            json!({ "email": "a@b.co", "limit": 5 }),
            "email checks one address",
        ),
        (
            json!({ "email": "a@b.co", "since": 1 }),
            "email checks one address",
        ),
        (
            json!({ "email": "a@b.co", "until": 1 }),
            "email checks one address",
        ),
        (
            json!({ "email": "a@b.co", "offset": 1 }),
            "email checks one address",
        ),
        (
            json!({ "email": "a@b.co", "search": "a" }),
            "email checks one address",
        ),
        (
            json!({ "kind": "blocks", "limit": 0 }),
            "limit must be 1 to 500",
        ),
        (
            json!({ "kind": "blocks", "limit": 501 }),
            "limit must be 1 to 500",
        ),
        (
            json!({ "kind": "blocks", "since": "x" }),
            "since must be Unix seconds",
        ),
        (
            json!({ "kind": "blocks", "until": "x" }),
            "until must be Unix seconds",
        ),
    ] {
        refuses("findSuppressions", &body, message);
    }
    let empty = || "[]".to_owned();
    fails_at_every_step(
        "findSuppressions",
        &json!({ "email": "a@b.co" }),
        &[empty(), empty(), empty(), empty(), "{}".into(), "{}".into()],
    );
    fails_at_every_step("findSuppressions", &json!({ "kind": "blocks" }), &[empty()]);
    let mut transport = answering(&["{".into()]);
    assert!(
        call(
            "findSuppressions",
            &json!({ "email": "a@b.co" }),
            &mut transport
        )
        .is_err()
    );
}

#[test]
fn an_address_is_taken_off_lists_and_groups() {
    let mut transport = FakeTransport::answering([
        (204, ""),
        (404, ""),
        (204, ""),
        (200, groups().as_str()),
        (204, ""),
        (404, ""),
    ]);
    let body = json!({
        "email": " ada@example.com ",
        "from": ["bounces", "blocks", "unsubscribes"],
        "groups": ["newsletter", 4522],
    });
    let answer = ok("removeSuppression", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "DELETE /v3/suppression/bounces/ada%40example.com",
            "DELETE /v3/suppression/blocks/ada%40example.com",
            "DELETE /v3/asm/suppressions/global/ada%40example.com",
            "GET /v3/asm/groups",
            "DELETE /v3/asm/groups/4521/suppressions/ada%40example.com",
            "DELETE /v3/asm/groups/4522/suppressions/ada%40example.com",
        ]
    );
    assert_eq!(
        answer,
        json!({
            "email": "ada@example.com",
            "removed": ["bounces", "unsubscribes", { "group": 4521, "name": "Newsletter" }],
            "notListed": ["blocks", { "group": 4522, "name": null }],
        })
    );
    let mut transport = FakeTransport::answering([(204, ""), (204, "")]);
    let body = json!({ "email": "a@b.co", "from": ["invalidEmails", "spamReports"] });
    let answer = ok("removeSuppression", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "DELETE /v3/suppression/invalid_emails/a%40b.co",
            "DELETE /v3/suppression/spam_reports/a%40b.co",
        ]
    );
    assert_eq!(answer["removed"], json!(["invalidEmails", "spamReports"]));
}

#[test]
fn removing_needs_an_email_and_somewhere_to_remove_it_from() {
    for body in [
        json!({ "email": "a@b.co" }),
        json!({ "email": " ", "from": ["bounces"] }),
    ] {
        refuses("removeSuppression", &body, "give the email and the lists");
    }
    let mut transport = FakeTransport::answering([(401, super::UNAUTHORIZED)]);
    let body = json!({ "email": "a@b.co", "from": ["bounces"] });
    assert_eq!(
        error_of(call("removeSuppression", &body, &mut transport)),
        super::UNAUTHORIZED_TEXT
    );
    let mut transport = FakeTransport::answering([(200, groups().as_str()), (500, "")]);
    let body = json!({ "email": "a@b.co", "groups": ["Newsletter"] });
    assert_eq!(
        error_of(call("removeSuppression", &body, &mut transport)),
        "SendGrid answered 500"
    );
    let mut transport = FakeTransport::answering([(500, "")]);
    assert_eq!(
        error_of(call("removeSuppression", &body, &mut transport)),
        "SendGrid answered 500"
    );
}
