// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeTransport, response};
use serde_json::{Value, json};

use super::{UNAUTHORIZED, UNAUTHORIZED_TEXT, answering, call, error_of, ok, refuses, sent};
use crate::mail::variables;

const TEMPLATE: &str = "d-13b8f94fbcae4ec6b75270d6cb59f932";

/// Mail Send's 202, with the message id header it really sends.
fn accepted() -> FakeTransport {
    let mut answer = response(202, "");
    answer
        .headers
        .push(("x-message-id".into(), "QMvR3bxYQ8-n2V-6m1gQyQ".into()));
    FakeTransport::new([Ok(answer)])
}

#[test]
fn a_template_goes_to_every_recipient_with_its_data() {
    let mut transport = accepted();
    let body = json!({
        "from": { "email": " orders@example.com ", "name": "Example Store" },
        "to": ["ada@example.com", { "email": "alan@example.com", "name": " " }],
        "templateId": TEMPLATE,
        "dynamicData": { "first_name": "Ada", "order_id": "1042" },
    });
    let answer = ok("sendEmail", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "accepted": true, "messageId": "QMvR3bxYQ8-n2V-6m1gQyQ", "messages": 1, "recipients": 2, "sandbox": false, "sendAt": null })
    );
    assert_eq!(sent(&transport), ["POST /v3/mail/send"]);
    assert_eq!(
        transport.header(0, "content-type"),
        Some("application/json")
    );
    assert_eq!(
        transport.body(0),
        json!({
            "personalizations": [{
                "to": [{ "email": "ada@example.com" }, { "email": "alan@example.com" }],
                "dynamic_template_data": { "first_name": "Ada", "order_id": "1042" },
            }],
            "from": { "email": "orders@example.com", "name": "Example Store" },
            "template_id": TEMPLATE,
        })
    );
}

#[test]
fn separately_each_recipient_gets_a_message_with_their_own_data() {
    let mut transport = FakeTransport::answering([(202, "")]);
    let body = json!({
        "from": "news@example.com",
        "to": [
            { "email": "ada@example.com", "name": "Ada", "data": { "first_name": "Ada", "month": "Jan" } },
            { "email": "alan@example.com", "data": {} },
            "grace@example.com",
        ],
        "templateId": TEMPLATE,
        "dynamicData": { "month": "December" },
        "separately": true,
        "categories": ["newsletter"],
    });
    let answer = ok("sendEmail", &body, &mut transport);
    assert_eq!(answer["messages"], 3);
    assert_eq!(answer["messageId"], Value::Null);
    assert_eq!(
        transport.body(0)["personalizations"],
        json!([
            { "to": [{ "email": "ada@example.com", "name": "Ada" }], "dynamic_template_data": { "month": "Jan", "first_name": "Ada" } },
            { "to": [{ "email": "alan@example.com" }], "dynamic_template_data": { "month": "December" } },
            { "to": [{ "email": "grace@example.com" }], "dynamic_template_data": { "month": "December" } },
        ])
    );
    assert_eq!(transport.body(0)["categories"], json!(["newsletter"]));
    let mut transport = FakeTransport::answering([(202, "")]);
    let body = json!({
        "from": "news@example.com",
        "to": ["ada@example.com", { "email": "alan@example.com", "data": { "n": 1 } }],
        "templateId": TEMPLATE,
        "separately": true,
    });
    ok("sendEmail", &body, &mut transport);
    assert_eq!(
        transport.body(0)["personalizations"],
        json!([
            { "to": [{ "email": "ada@example.com" }] },
            { "to": [{ "email": "alan@example.com" }], "dynamic_template_data": { "n": 1 } },
        ])
    );
}

#[test]
fn a_plain_email_carries_everything_it_was_given() {
    let mut transport = accepted();
    let body = json!({
        "from": "support@example.com",
        "to": ["ada@example.com"],
        "cc": ["team@example.com"],
        "bcc": [{ "email": "audit@example.com", "name": "Audit" }],
        "replyTo": "help@example.com",
        "subject": "Your ticket #311",
        "html": "<p>Hi Ada</p>",
        "text": "Hi Ada",
        "sendAt": "2025-12-22T17:00:00Z",
        "attachments": [
            { "filename": "invoice.pdf", "content": "JVBERi0=", "type": "application/pdf", "disposition": "attachment" },
            { "filename": "logo.png", "content": "iVBORw0=", "disposition": "inline", "contentId": "logo" },
            { "filename": "notes.txt", "content": "aGk=", "type": " " },
        ],
        "unsubscribeGroupId": 4521,
        "sandbox": true,
    });
    let answer = ok("sendEmail", &body, &mut transport);
    assert_eq!(answer["recipients"], 3);
    assert_eq!(answer["sandbox"], true);
    assert_eq!(answer["sendAt"], "2025-12-22T17:00:00Z");
    assert_eq!(
        transport.body(0),
        json!({
            "personalizations": [{
                "to": [{ "email": "ada@example.com" }],
                "cc": [{ "email": "team@example.com" }],
                "bcc": [{ "email": "audit@example.com", "name": "Audit" }],
            }],
            "from": { "email": "support@example.com" },
            "reply_to": { "email": "help@example.com" },
            "subject": "Your ticket #311",
            "content": [
                { "type": "text/plain", "value": "Hi Ada" },
                { "type": "text/html", "value": "<p>Hi Ada</p>" },
            ],
            "attachments": [
                { "content": "JVBERi0=", "filename": "invoice.pdf", "type": "application/pdf", "disposition": "attachment" },
                { "content": "iVBORw0=", "filename": "logo.png", "disposition": "inline", "content_id": "logo" },
                { "content": "aGk=", "filename": "notes.txt" },
            ],
            "send_at": 1766422800,
            "asm": { "group_id": 4521 },
            "mail_settings": { "sandbox_mode": { "enable": true } },
        })
    );
}

/// A plain send with `extra` set over it.
fn plain_send(extra: &Value) -> Value {
    let mut body = json!({ "from": "me@example.com", "to": ["ada@example.com"], "subject": "Hi", "text": "Hi" });
    for (key, value) in extra.as_object().unwrap() {
        body[key] = value.clone();
    }
    body
}

#[test]
fn a_send_sendgrid_would_refuse_is_refused_first() {
    let base = |extra: Value| plain_send(&extra);
    let many: Vec<String> = (0..1001).map(|n| format!("r{n}@example.com")).collect();
    for (body, message) in [
        (
            base(json!({ "from": "me" })),
            "from: \"me\" is not an email address",
        ),
        (
            base(json!({ "from": "a@b@c.com" })),
            "is not an email address",
        ),
        (
            base(json!({ "from": "@example.com" })),
            "is not an email address",
        ),
        (
            base(json!({ "from": "me@localhost" })),
            "is not an email address",
        ),
        (
            base(json!({ "from": "me @example.com" })),
            "is not an email address",
        ),
        (
            base(json!({ "to": ["nope"] })),
            "to: \"nope\" is not an email address",
        ),
        (base(json!({ "to": [] })), "to needs at least one recipient"),
        (base(json!({ "to": many })), "at most 1000 recipients"),
        (
            base(json!({ "text": "", "html": null })),
            "give text, html or a templateId",
        ),
        (base(json!({ "subject": " " })), "give a subject"),
        (base(json!({ "subject": null })), "give a subject"),
        (base(json!({ "dynamicData": {} })), "give its templateId"),
        (
            base(json!({ "to": [{ "email": "a@example.com", "data": {} }] })),
            "give its templateId",
        ),
        (
            base(json!({ "separately": true, "cc": ["c@example.com"] })),
            "send them on their own",
        ),
        (
            base(json!({ "separately": true, "bcc": ["c@example.com"] })),
            "send them on their own",
        ),
        (
            json!({ "from": "me@example.com", "to": [{ "email": "a@example.com", "data": {} }], "templateId": TEMPLATE }),
            "needs separately: true",
        ),
        (
            base(json!({ "categories": ["a","b","c","d","e","f","g","h","i","j","k"] })),
            "at most 10 categories, not 11",
        ),
        (
            base(json!({ "categories": ["x".repeat(256)] })),
            "a category is at most 255 characters",
        ),
        (
            base(json!({ "cc": ["ADA@example.com"] })),
            "ADA@example.com is given twice",
        ),
        (
            base(json!({ "to": ["ada@example.com", "ada@example.com"], "separately": true })),
            "is given twice",
        ),
        (
            base(json!({ "cc": ["nope"] })),
            "cc: \"nope\" is not an email address",
        ),
        (
            base(json!({ "bcc": ["nope"] })),
            "bcc: \"nope\" is not an email address",
        ),
        (
            base(json!({ "replyTo": "nope" })),
            "replyTo: \"nope\" is not an email address",
        ),
    ] {
        refuses("sendEmail", &body, message);
    }
}

#[test]
fn attachments_and_times_are_checked_before_sending() {
    let base = |extra: Value| plain_send(&extra);
    for (body, message) in [
        (
            base(json!({ "attachments": [{ "filename": " ", "content": "aGk=" }] })),
            "an attachment needs a filename",
        ),
        (
            base(json!({ "attachments": [{ "filename": "a.txt", "content": "" }] })),
            "an attachment needs a filename",
        ),
        (
            base(
                json!({ "attachments": [{ "filename": "logo.png", "content": "aGk=", "disposition": "inline" }] }),
            ),
            "the inline attachment logo.png needs a contentId",
        ),
        (
            base(json!({ "sendAt": "soon" })),
            "sendAt must be Unix seconds",
        ),
    ] {
        refuses("sendEmail", &body, message);
    }
}

#[test]
fn sendgrids_refusal_of_a_send_is_quoted() {
    let mut transport = FakeTransport::answering([(
        403,
        r#"{"errors":[{"message":"The from address does not match a verified Sender Identity. Mail cannot be sent until this error is resolved.","field":"from","help":"http://sendgrid.com/docs/for-developers/sending-email/sender-identity/"}]}"#,
    )]);
    let body =
        json!({ "from": "me@example.com", "to": ["ada@example.com"], "templateId": TEMPLATE });
    let text = error_of(call("sendEmail", &body, &mut transport));
    assert!(
        text.starts_with("SendGrid answered 403: from: The from address does not match a verified Sender Identity."),
        "{text}"
    );
    let mut transport = FakeTransport::answering([(401, UNAUTHORIZED)]);
    assert_eq!(
        error_of(call("sendEmail", &body, &mut transport)),
        UNAUTHORIZED_TEXT
    );
}

fn template() -> Value {
    json!({
        "id": TEMPLATE,
        "name": "Order confirmation",
        "generation": "dynamic",
        "updated_at": "2026-11-30 10:12:44",
        "versions": [
            {
                "id": "v2", "template_id": TEMPLATE, "active": 1, "name": "v2",
                "subject": "Order {{order_id}} confirmed", "updated_at": "2026-11-30 10:12:44",
                "editor": "code",
                "html_content": "<p>Hi {{first_name}}, your total is {{total}}.</p>{{#each items}}<p>{{this.name}}</p>{{/each}}",
                "plain_content": "Hi {{ first_name }}",
                "_metadata": { "self": "x" },
            },
            { "id": "v1", "active": 0, "name": "v1", "subject": "Thanks", "updated_at": "2026-10-02 08:00:00" },
        ],
    })
}

#[test]
fn templates_are_listed_with_their_active_version() {
    let page = json!({
        "result": [template(), { "id": "d-2", "name": "Empty", "generation": "dynamic", "updated_at": "x" }],
        "_metadata": { "self": "x", "next": "https://api.sendgrid.com/v3/templates?page_size=50&page_token=abc" },
    });
    let mut transport = answering(&[page.to_string()]);
    let answer = ok("findTemplates", &json!({}), &mut transport);
    assert_eq!(
        sent(&transport),
        ["GET /v3/templates?generations=dynamic&page_size=50"]
    );
    assert_eq!(answer["nextPageToken"], "abc");
    assert_eq!(
        answer["templates"][0],
        json!({
            "id": TEMPLATE, "name": "Order confirmation", "generation": "dynamic", "updatedAt": "2026-11-30 10:12:44",
            "activeVersion": { "id": "v2", "name": "v2", "subject": "Order {{order_id}} confirmed", "editor": "code", "updatedAt": "2026-11-30 10:12:44" },
            "versions": [
                { "id": "v2", "name": "v2", "active": true, "subject": "Order {{order_id}} confirmed", "updatedAt": "2026-11-30 10:12:44" },
                { "id": "v1", "name": "v1", "active": false, "subject": "Thanks", "updatedAt": "2026-10-02 08:00:00" },
            ],
        })
    );
    assert_eq!(answer["templates"][1]["activeVersion"], Value::Null);
    assert_eq!(answer["templates"][1]["versions"], json!([]));
    for (body, url) in [
        (
            json!({ "generation": "all", "pageSize": 200, "pageToken": "a b" }),
            "GET /v3/templates?generations=legacy%2Cdynamic&page_size=200&page_token=a%20b",
        ),
        (
            json!({ "generation": "legacy", "pageSize": 1 }),
            "GET /v3/templates?generations=legacy&page_size=1",
        ),
    ] {
        let mut transport = answering(&[json!({ "result": [] }).to_string()]);
        let answer = ok("findTemplates", &body, &mut transport);
        assert_eq!(sent(&transport), [url]);
        assert_eq!(answer, json!({ "templates": [], "nextPageToken": null }));
    }
}

#[test]
fn one_template_comes_with_its_content_and_variables() {
    let mut transport = answering(&[template().to_string()]);
    let answer = ok(
        "findTemplates",
        &json!({ "templateId": TEMPLATE }),
        &mut transport,
    );
    assert_eq!(sent(&transport), [format!("GET /v3/templates/{TEMPLATE}")]);
    let active = &answer["templates"][0]["activeVersion"];
    assert_eq!(
        active["variables"],
        json!(["order_id", "first_name", "total", "items"])
    );
    assert_eq!(active["text"], "Hi {{ first_name }}");
    assert!(active["html"].as_str().unwrap().starts_with("<p>Hi"));
    assert_eq!(answer["nextPageToken"], Value::Null);
}

#[test]
fn template_paging_is_checked() {
    refuses(
        "findTemplates",
        &json!({ "templateId": TEMPLATE, "pageSize": 5 }),
        "templateId reads one template",
    );
    refuses(
        "findTemplates",
        &json!({ "templateId": TEMPLATE, "pageToken": "x" }),
        "templateId reads one template",
    );
    refuses(
        "findTemplates",
        &json!({ "pageSize": 0 }),
        "pageSize must be 1 to 200",
    );
    refuses(
        "findTemplates",
        &json!({ "pageSize": 201 }),
        "pageSize must be 1 to 200",
    );
}

#[test]
fn variables_are_the_data_names_handlebars_use() {
    let found = variables(&[
        "{{{ html_body }}} {{~trimmed~}} {{&raw}}",
        "{{#if user.vip}}VIP{{else}}{{/if}} {{! a comment }} {{> partial}}",
        "{{#each items}}{{this.name}} {{@index}} {{name}}{{/each}} {{#}}",
        "{{formatDate due_at \"MM/DD\"}} {{insert city \"default=London\"}} {{equals 1 2}}",
        "{{#if (eq a b)}}{{/if}} {{'lit'}} {{.}} {{ }} {{user.vip}} {{unclosed",
    ]);
    assert_eq!(
        found,
        [
            "html_body",
            "trimmed",
            "raw",
            "user.vip",
            "items",
            "name",
            "due_at",
            "city"
        ]
    );
}

#[test]
fn every_template_request_can_fail() {
    super::fails_at_every_step(
        "findTemplates",
        &json!({}),
        &[json!({ "result": [] }).to_string()],
    );
    let mut transport = FakeTransport::answering([(500, "")]);
    let body = json!({ "templateId": TEMPLATE });
    assert_eq!(
        error_of(call("findTemplates", &body, &mut transport)),
        "SendGrid answered 500"
    );
}
