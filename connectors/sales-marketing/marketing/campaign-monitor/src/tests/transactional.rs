// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::{Value, json};

use crate::tests::{
    API, CLIENT, SMART, answering, call, error_of, fails_at_every_step, ok, refuses, sent,
};

const MESSAGE: &str = "0cfe150d-d507-11e4-84a7-c31e5b59881d";

fn accepted(recipient: &str) -> String {
    json!([{ "Status": "Received", "MessageID": MESSAGE, "Recipient": recipient }]).to_string()
}

#[test]
fn send_transactional_email_sends_a_smart_email_with_its_data() {
    let body = json!({
        "smartEmailId": SMART,
        "to": ["Ada Lovelace <ada@example.com>"],
        "cc": ["ops@acme.example"],
        "bcc": ["audit@acme.example"],
        "data": { "firstName": "Ada", "items": [{ "name": "Beans" }] },
        "addRecipientsToList": true,
        "consentToTrack": "Yes",
        "attachments": [{ "name": "receipt.pdf", "type": "application/pdf", "content": "JVBERi0=" }],
    });
    let mut transport =
        FakeTransport::answering([(202, accepted("Ada Lovelace <ada@example.com>").as_str())]);
    let out = ok("sendTransactionalEmail", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [format!("POST /transactional/smartEmail/{SMART}/send")]
    );
    assert_eq!(
        transport.body(0),
        json!({
            "To": ["Ada Lovelace <ada@example.com>"],
            "CC": ["ops@acme.example"],
            "BCC": ["audit@acme.example"],
            "Attachments": [{ "Name": "receipt.pdf", "Type": "application/pdf", "Content": "JVBERi0=" }],
            "Data": { "firstName": "Ada", "items": [{ "name": "Beans" }] },
            "AddRecipientsToList": true,
            "ConsentToTrack": "Yes",
        })
    );
    assert_eq!(out["kind"], "smart");
    assert_eq!(out["messages"][0]["MessageID"], MESSAGE);
    let mut transport = answering(&[accepted("ada@example.com")]);
    ok(
        "sendTransactionalEmail",
        &json!({ "smartEmailId": SMART, "to": ["ada@example.com"], "consentToTrack": "No" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0),
        json!({ "To": ["ada@example.com"], "AddRecipientsToList": false, "ConsentToTrack": "No" })
    );
}

#[test]
fn send_transactional_email_sends_a_classic_email() {
    let body = json!({
        "clientId": CLIENT,
        "to": ["ada@example.com"],
        "subject": " Your password was reset ",
        "from": "Acme Coffee <no-reply@acme.example>",
        "replyTo": "help@acme.example",
        "html": "<p>Changed.</p>",
        "text": "Changed.",
        "group": "Password reset",
        "trackOpens": false,
        "trackClicks": false,
        "inlineCss": true,
        "consentToTrack": "No",
    });
    let mut transport = answering(&[accepted("ada@example.com")]);
    let out = ok("sendTransactionalEmail", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [format!(
            "POST /transactional/classicEmail/send?clientID={CLIENT}"
        )]
    );
    assert_eq!(
        transport.body(0),
        json!({
            "To": ["ada@example.com"],
            "Subject": "Your password was reset",
            "From": "Acme Coffee <no-reply@acme.example>",
            "ReplyTo": "help@acme.example",
            "Html": "<p>Changed.</p>",
            "Text": "Changed.",
            "Group": "Password reset",
            "TrackOpens": false,
            "TrackClicks": false,
            "InlineCSS": true,
            "ConsentToTrack": "No",
        })
    );
    assert_eq!(out["kind"], "classic");
    let mut transport = answering(&[accepted("ada@example.com")]);
    ok(
        "sendTransactionalEmail",
        &json!({ "to": ["ada@example.com"], "subject": "Hi", "from": "a@acme.example", "text": "Hi", "consentToTrack": "Unchanged" }),
        &mut transport,
    );
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/transactional/classicEmail/send")
    );
    assert_eq!(
        transport.body(0),
        json!({ "To": ["ada@example.com"], "Subject": "Hi", "From": "a@acme.example", "Text": "Hi", "ConsentToTrack": "Unchanged" })
    );
    let mut transport = FakeTransport::answering([(
        400,
        r#"{"Code":994,"Message":"The sending domain must match an authenticated domain"}"#,
    )]);
    let text = error_of(call(
        "sendTransactionalEmail",
        &json!({ "to": ["ada@example.com"], "subject": "Hi", "from": "a@acme.example", "html": "<p>Hi</p>", "consentToTrack": "No" }),
        &mut transport,
    ));
    assert!(text.ends_with("(code 994)"), "{text}");
}

#[test]
fn send_transactional_email_refuses_what_campaign_monitor_would() {
    let classic = |extra: Value| {
        let mut body = json!({ "to": ["ada@example.com"], "subject": "Hi", "from": "a@acme.example", "html": "<p>Hi</p>", "consentToTrack": "No" });
        for (key, value) in extra.as_object().unwrap() {
            if value.is_null() {
                body.as_object_mut().unwrap().remove(key);
            } else {
                body[key] = value.clone();
            }
        }
        body
    };
    let many: Vec<String> = (0..26).map(|n| format!("a{n}@example.com")).collect();
    let big = "x".repeat(100 * 1024);
    for (body, expected) in [
        (
            classic(json!({ "to": [] })),
            "to needs at least one recipient",
        ),
        (
            classic(json!({ "to": many })),
            "at most 25 recipients (to, cc and bcc), not 26",
        ),
        (
            classic(json!({ "to": ["ada"] })),
            "to: \"ada\" is not an email address",
        ),
        (
            classic(json!({ "cc": ["x"] })),
            "cc: \"x\" is not an email address",
        ),
        (
            classic(json!({ "bcc": ["y"] })),
            "bcc: \"y\" is not an email address",
        ),
        (
            classic(json!({ "attachments": [{ "name": "", "type": "a/b", "content": "x" }] })),
            "attachments[].name must not be empty",
        ),
        (
            classic(json!({ "attachments": [{ "name": "a", "type": " ", "content": "x" }] })),
            "attachments[].type must not be empty",
        ),
        (
            classic(json!({ "attachments": [{ "name": "a", "type": "a/b", "content": "" }] })),
            "attachments[].content must not be empty",
        ),
        (
            classic(json!({ "smartEmailId": SMART })),
            "a smart email takes its subject, sender and content from its design",
        ),
        (
            json!({ "smartEmailId": SMART, "to": ["ada@example.com"], "clientId": CLIENT, "consentToTrack": "No" }),
            "a smart email takes its subject",
        ),
        (
            json!({ "smartEmailId": SMART, "to": ["ada@example.com"], "data": { "big": big }, "consentToTrack": "No" }),
            "a smart email takes at most 100 KB",
        ),
        (
            classic(json!({ "data": {} })),
            "data and addRecipientsToList go with a smartEmailId",
        ),
        (
            classic(json!({ "addRecipientsToList": true })),
            "data and addRecipientsToList go with a smartEmailId",
        ),
        (
            classic(json!({ "subject": null })),
            "subject must not be empty",
        ),
        (
            classic(json!({ "from": null })),
            "from: \"\" is not an email address",
        ),
        (
            classic(json!({ "html": " ", "text": null })),
            "a classic email needs html or text",
        ),
        (
            classic(json!({ "replyTo": "z" })),
            "replyTo: \"z\" is not an email address",
        ),
    ] {
        refuses("sendTransactionalEmail", &body, expected);
    }
}

#[test]
fn a_smart_email_refuses_a_classic_emails_fields() {
    for field in [
        json!({ "from": "a@acme.example" }),
        json!({ "replyTo": "a@acme.example" }),
        json!({ "html": "x" }),
        json!({ "text": "x" }),
        json!({ "group": "x" }),
        json!({ "trackOpens": true }),
        json!({ "trackClicks": true }),
        json!({ "inlineCss": true }),
    ] {
        let mut body =
            json!({ "smartEmailId": SMART, "to": ["ada@example.com"], "consentToTrack": "No" });
        for (key, value) in field.as_object().unwrap() {
            body[key] = value.clone();
        }
        refuses(
            "sendTransactionalEmail",
            &body,
            "a smart email takes its subject",
        );
    }
}

#[test]
fn get_transactional_emails_lists_what_can_be_sent_with_stats() {
    let answers = [
        json!([{ "ID": SMART, "Name": "Order confirmation", "Status": "Active" }]).to_string(),
        json!([{ "Group": "Password reset" }]).to_string(),
        json!({ "Sent": 1830, "Delivered": 1818 }).to_string(),
    ];
    let mut transport = answering(&answers);
    let out = ok("getTransactionalEmails", &json!({}), &mut transport);
    assert_eq!(
        sent(&transport),
        [
            "GET /transactional/smartEmail?status=all".to_owned(),
            "GET /transactional/classicEmail/groups".to_owned(),
            "GET /transactional/statistics".to_owned(),
        ]
    );
    assert_eq!(out["smartEmails"][0]["ID"], SMART);
    assert_eq!(out["classicGroups"][0]["Group"], "Password reset");
    assert_eq!(out["statistics"]["Sent"], 1830);
    assert!(out.get("messages").is_none());
    fails_at_every_step("getTransactionalEmails", &json!({}), &answers);
    let mut transport = answering(&answers);
    let body = json!({ "clientId": CLIENT, "group": "Password reset", "from": "2026-12-01", "to": "2026-12-19", "timezone": "UTC" });
    ok("getTransactionalEmails", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            format!("GET /transactional/smartEmail?status=all&clientID={CLIENT}"),
            format!("GET /transactional/classicEmail/groups?clientID={CLIENT}"),
            format!(
                "GET /transactional/statistics?group=Password%20reset&from=2026-12-01&to=2026-12-19&timezone=utc&clientID={CLIENT}"
            ),
        ]
    );
}

#[test]
fn get_transactional_emails_gives_one_smart_email_with_messages() {
    let answers = [
        json!({ "SmartEmailID": SMART, "Properties": { "Content": { "EmailVariables": ["firstName"] } } }).to_string(),
        json!({ "Sent": 640 }).to_string(),
        json!([{ "MessageID": MESSAGE, "Status": "Bounced" }]).to_string(),
    ];
    let body = json!({ "smartEmailId": SMART, "messages": 20, "status": "Bounced" });
    let mut transport = answering(&answers);
    let out = ok("getTransactionalEmails", &body, &mut transport);
    assert_eq!(
        sent(&transport),
        [
            format!("GET /transactional/smartEmail/{SMART}"),
            format!("GET /transactional/statistics?smartEmailID={SMART}"),
            format!("GET /transactional/messages?smartEmailID={SMART}&count=20&status=bounced"),
        ]
    );
    assert_eq!(
        out["smartEmail"]["Properties"]["Content"]["EmailVariables"],
        json!(["firstName"])
    );
    assert_eq!(out["messages"][0]["Status"], "Bounced");
    assert!(out.get("smartEmails").is_none());
    fails_at_every_step("getTransactionalEmails", &body, &answers);
}

#[test]
fn get_transactional_emails_refuses_mixed_up_options() {
    for (body, expected) in [
        (
            json!({ "smartEmailId": SMART, "group": "x" }),
            "give smartEmailId or group, not both",
        ),
        (json!({ "from": "2026-12" }), "from must be a date"),
        (json!({ "to": "today" }), "to must be a date"),
        (
            json!({ "timezone": "PST" }),
            "timezone must be client or utc",
        ),
        (
            json!({ "messages": 201 }),
            "messages takes at most 200, not 201",
        ),
        (
            json!({ "status": "all" }),
            "status filters messages: give messages too",
        ),
        (
            json!({ "messages": 5, "status": "opened" }),
            "status must be all, delivered, bounced or spam",
        ),
    ] {
        refuses("getTransactionalEmails", &body, expected);
    }
}
