// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::{Value, json};

use super::{FORM, PAGE, PAGE_TOKEN, call, error_of, field, param, path, refused, structured_of};

const FORM_JSON: &str = r#"{"id":"987654321098765","name":"Test drive","status":"ACTIVE","locale":"en_US",
  "created_time":"2026-11-20T10:15:00+0000","leads_count":214,"privacy_policy_url":"https://example.com/privacy",
  "follow_up_action_url":"https://example.com/cars","questions":[
    {"key":"email","label":"Email","type":"EMAIL","id":"1"},
    {"key":"car","label":"Which car?","type":"CUSTOM","inline_context":"Pick one","options":[{"key":"car_1","value":"Model 3"},{"value":"Model Y"}],"id":"2"}]}"#;

fn form_out() -> Value {
    json!({
        "id": FORM, "name": "Test drive", "status": "ACTIVE", "locale": "en_US",
        "createdTime": "2026-11-20T10:15:00+0000", "leadsCount": 214,
        "privacyPolicyUrl": "https://example.com/privacy", "followUpActionUrl": "https://example.com/cars",
        "questions": [
            { "key": "email", "label": "Email", "type": "EMAIL" },
            { "key": "car", "label": "Which car?", "type": "CUSTOM", "inlineContext": "Pick one",
              "options": [ { "key": "car_1", "value": "Model 3" }, { "value": "Model Y" } ] }
        ]
    })
}

#[test]
fn list_forms_reads_every_page_of_forms_with_the_page_token() {
    let first =
        format!(r#"{{"data":[{FORM_JSON}],"paging":{{"cursors":{{"after":"A"}},"next":"x"}}}}"#);
    let second = r#"{"data":[{"id":"2","name":"Old","status":"ARCHIVED"}],"paging":{"cursors":{"after":"B"}}}"#;
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, first.as_str()), (200, second)]);
    let answer = call(
        "listForms",
        &json!({ "pageId": PAGE, "after": "S" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        path(&transport, 1),
        format!("https://graph.facebook.com/v27.0/{PAGE}/leadgen_forms")
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(param(&transport, 1, "limit").as_deref(), Some("100"));
    assert_eq!(param(&transport, 1, "after").as_deref(), Some("S"));
    assert_eq!(
        param(&transport, 1, "fields").as_deref(),
        Some(
            "id,name,status,locale,created_time,leads_count,privacy_policy_url,follow_up_action_url,questions"
        )
    );
    assert_eq!(param(&transport, 2, "after").as_deref(), Some("A"));
    assert_eq!(param(&transport, 2, "limit").as_deref(), Some("99"));
    assert_eq!(
        structured_of(&answer),
        json!({
            "pageId": PAGE, "count": 2,
            "forms": [ form_out(), { "id": "2", "name": "Old", "status": "ARCHIVED" } ]
        })
    );
}

#[test]
fn list_forms_stops_at_the_limit_and_hands_back_the_cursor() {
    let first = r#"{"data":[{"id":"1"},{"id":"2"}],"paging":{"cursors":{"after":"A"},"next":"x"}}"#;
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, first)]);
    let answer = call(
        "listForms",
        &json!({ "pageId": PAGE, "limit": 2 }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        structured_of(&answer),
        json!({ "pageId": PAGE, "count": 2, "forms": [ { "id": "1", "name": "" }, { "id": "2", "name": "" } ], "next": "A" })
    );

    let empty = r#"{"data":[],"paging":{"cursors":{"after":"A"},"next":"x"}}"#;
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, empty)]);
    let answer = call(
        "listForms",
        &json!({ "pageId": PAGE, "after": "" }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(param(&transport, 1, "after"), None);
    assert_eq!(structured_of(&answer)["count"], 0);
}

#[test]
fn list_forms_reads_one_form() {
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, FORM_JSON)]);
    let answer = call(
        "listForms",
        &json!({ "pageId": PAGE, "formId": FORM }),
        &mut transport,
    )
    .unwrap();
    assert_eq!(
        path(&transport, 1),
        format!("https://graph.facebook.com/v27.0/{FORM}")
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "pageId": PAGE, "count": 1, "forms": [ form_out() ] })
    );
}

#[test]
fn list_forms_refuses_bad_input() {
    for (input, needle) in [
        (json!({ "pageId": "x" }), "pageId"),
        (json!({ "pageId": PAGE, "formId": "x" }), "formId"),
        (json!({ "pageId": PAGE, "limit": 0 }), "limit"),
        (json!({ "pageId": PAGE, "limit": 501 }), "limit"),
    ] {
        let answer = call("listForms", &input, &mut FakeTransport::default());
        assert!(refused(&answer, needle), "{input}: {answer:?}");
    }
}

#[test]
#[expect(clippy::too_many_lines, reason = "one check per form parameter")]
fn create_form_sends_every_part_as_graph_takes_it() {
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"id":"987654321098765"}"#)]);
    let input = json!({
        "pageId": PAGE,
        "name": " Test drive ",
        "questions": [
            { "type": "full_name" },
            { "type": "EMAIL", "key": "work", "label": "Work email" },
            { "type": "CUSTOM", "key": "car", "label": "Which car?", "inlineContext": "Pick one",
              "options": [ "Model 3", { "value": "Model Y" }, { "key": "s", "value": "Model S" } ] }
        ],
        "privacyPolicyUrl": " https://example.com/privacy ",
        "privacyPolicyLinkText": "Our privacy policy",
        "locale": "en_us",
        "followUpActionUrl": "https://example.com/cars",
        "thankYouPage": { "title": "Thanks!", "body": "We'll call you.", "websiteUrl": "https://example.com", "buttonText": "Visit", "businessPhoneNumber": "+4930123", "countryCode": "DE" },
        "intro": { "title": "Book a test drive", "style": "list_style", "content": ["Free", "30 minutes"], "buttonText": "Go" },
        "disclaimer": { "title": "Consent", "body": "We store your data.", "checkboxes": [ { "key": "newsletter", "text": "Send news", "required": false, "checkedByDefault": true }, { "text": "I agree" } ] },
        "questionPageHeadline": "Tell us about you",
        "blockOrganic": true,
        "higherIntent": false,
        "trackingParameters": { "source": "winter" }
    });
    let answer = call("createForm", &input, &mut transport).unwrap();

    assert_eq!(transport.sent[1].method, Method::Post);
    assert_eq!(
        path(&transport, 1),
        format!("https://graph.facebook.com/v27.0/{PAGE}/leadgen_forms")
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(
        transport.header(1, "content-type"),
        Some("application/x-www-form-urlencoded")
    );
    let json_field =
        |key: &str| -> Value { serde_json::from_str(&field(&transport, 1, key).unwrap()).unwrap() };
    assert_eq!(field(&transport, 1, "name").as_deref(), Some("Test drive"));
    assert_eq!(
        json_field("questions"),
        json!([
            { "type": "FULL_NAME", "key": "full_name" },
            { "type": "EMAIL", "key": "work", "label": "Work email" },
            { "type": "CUSTOM", "key": "car", "label": "Which car?",
              "options": [ { "key": "car_1", "value": "Model 3" }, { "key": "car_2", "value": "Model Y" }, { "key": "s", "value": "Model S" } ],
              "inline_context": "Pick one" }
        ])
    );
    assert_eq!(
        json_field("privacy_policy"),
        json!({ "url": "https://example.com/privacy", "link_text": "Our privacy policy" })
    );
    assert_eq!(field(&transport, 1, "locale").as_deref(), Some("EN_US"));
    assert_eq!(
        field(&transport, 1, "follow_up_action_url").as_deref(),
        Some("https://example.com/cars")
    );
    assert_eq!(
        json_field("thank_you_page"),
        json!({ "title": "Thanks!", "button_type": "VIEW_WEBSITE", "website_url": "https://example.com",
                "body": "We'll call you.", "button_text": "Visit", "business_phone_number": "+4930123", "country_code": "DE" })
    );
    assert_eq!(
        json_field("context_card"),
        json!({ "style": "LIST_STYLE", "title": "Book a test drive", "content": ["Free", "30 minutes"], "button_text": "Go" })
    );
    assert_eq!(
        json_field("custom_disclaimer"),
        json!({ "body": { "text": "We store your data." }, "checkboxes": [
            { "text": "Send news", "is_required": false, "is_checked_by_default": true, "key": "newsletter" },
            { "text": "I agree", "is_required": true, "is_checked_by_default": false }
        ], "title": "Consent" })
    );
    assert_eq!(
        field(&transport, 1, "question_page_custom_headline").as_deref(),
        Some("Tell us about you")
    );
    assert_eq!(
        field(&transport, 1, "block_display_for_non_targeted_viewer").as_deref(),
        Some("true")
    );
    assert_eq!(
        field(&transport, 1, "is_optimized_for_quality").as_deref(),
        Some("false")
    );
    assert_eq!(
        json_field("tracking_parameters"),
        json!({ "source": "winter" })
    );

    assert_eq!(
        structured_of(&answer),
        json!({
            "formId": FORM, "pageId": PAGE, "name": "Test drive",
            "questions": [
                { "key": "full_name", "type": "FULL_NAME" },
                { "key": "work", "type": "EMAIL", "label": "Work email" },
                { "key": "car", "type": "CUSTOM", "label": "Which car?" }
            ]
        })
    );
}

#[test]
fn create_form_sends_only_what_is_given() {
    let mut transport =
        FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"id":"987654321098765"}"#)]);
    let input = json!({
        "pageId": PAGE, "name": "News", "questions": [ { "type": "EMAIL" } ],
        "privacyPolicyUrl": "http://example.com/privacy",
        "thankYouPage": { "title": "Thanks!" },
        "intro": {},
        "disclaimer": { "body": "Text" }
    });
    call("createForm", &input, &mut transport).unwrap();
    let body = String::from_utf8(transport.sent[1].body.clone()).unwrap();
    let keys: Vec<&str> = body
        .split('&')
        .map(|pair| pair.split_once('=').unwrap().0)
        .collect();
    assert_eq!(
        keys,
        [
            "name",
            "questions",
            "privacy_policy",
            "thank_you_page",
            "context_card",
            "custom_disclaimer"
        ]
    );
    assert_eq!(
        field(&transport, 1, "thank_you_page").as_deref(),
        Some(r#"{"title":"Thanks!","button_type":"NONE"}"#)
    );
    assert_eq!(field(&transport, 1, "context_card").as_deref(), Some("{}"));
    assert_eq!(
        field(&transport, 1, "privacy_policy").as_deref(),
        Some(r#"{"url":"http://example.com/privacy"}"#)
    );

    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"id":"1"}"#)]);
    let input = json!({ "pageId": PAGE, "name": "X", "questions": [ { "type": "PHONE" } ],
        "thankYouPage": { "title": "T", "buttonType": "call_business", "businessPhoneNumber": "+1" } });
    call("createForm", &input, &mut transport).unwrap();
    assert_eq!(
        field(&transport, 1, "thank_you_page").as_deref(),
        Some(r#"{"title":"T","button_type":"CALL_BUSINESS","business_phone_number":"+1"}"#)
    );
}

#[test]
fn create_form_passes_on_meta_s_explanation() {
    let refusal = r#"{"error":{"message":"Invalid parameter","code":100,"error_subcode":1892022,
        "error_user_title":"Form name taken","error_user_msg":"Pick another name."}}"#;
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (400, refusal)]);
    let input = json!({ "pageId": PAGE, "name": "X", "questions": [ { "type": "EMAIL" } ] });
    let answer = call("createForm", &input, &mut transport).unwrap();
    assert_eq!(
        error_of(&answer),
        "Facebook answered 400: Invalid parameter (code 100, subcode 1892022) — Form name taken: Pick another name."
    );
}

#[test]
#[expect(clippy::too_many_lines, reason = "one row per refused input")]
fn create_form_refuses_what_graph_would_refuse() {
    let base = || json!({ "pageId": PAGE, "name": "X", "questions": [ { "type": "EMAIL" } ] });
    let with = |key: &str, value: Value| {
        let mut input = base();
        input[key] = value;
        input
    };
    let cases = [
        (with("pageId", json!("x")), "pageId"),
        (with("name", json!("  ")), "name"),
        (with("questions", json!([])), "at least one"),
        (
            with("questions", json!([{ "type": "SHOE_SIZE" }])),
            "questions[].type",
        ),
        (
            with("questions", json!([{ "type": "CUSTOM", "label": "Q" }])),
            "needs a key",
        ),
        (
            with(
                "questions",
                json!([{ "type": "CUSTOM", "key": " ", "label": "Q" }]),
            ),
            "needs a key",
        ),
        (
            with("questions", json!([{ "type": "CUSTOM", "key": "q" }])),
            "needs a label",
        ),
        (
            with(
                "questions",
                json!([{ "type": "CUSTOM", "key": "q", "label": " " }]),
            ),
            "needs a label",
        ),
        (
            with(
                "questions",
                json!([{ "type": "EMAIL" }, { "type": "CUSTOM", "key": "email", "label": "E" }]),
            ),
            "used twice",
        ),
        (
            with(
                "questions",
                json!([{ "type": "CUSTOM", "key": "q", "label": "Q", "options": ["A", " "] }]),
            ),
            "options[1]",
        ),
        (
            with(
                "questions",
                json!([{ "type": "CUSTOM", "key": "q", "label": "Q", "options": [{ "key": "a", "value": "A" }, { "key": "a", "value": "B" }] }]),
            ),
            "own key",
        ),
        (
            with("privacyPolicyLinkText", json!("Privacy")),
            "needs privacyPolicyUrl",
        ),
        (
            with("privacyPolicyUrl", json!("example.com/privacy")),
            "privacyPolicyUrl",
        ),
        (
            with("privacyPolicyUrl", json!("https://example.com/a b")),
            "privacyPolicyUrl",
        ),
        (
            {
                let mut input = with("privacyPolicyUrl", json!("https://example.com"));
                input["privacyPolicyLinkText"] = json!("x".repeat(71));
                input
            },
            "70",
        ),
        (with("locale", json!("klingon")), "locale"),
        (
            with("followUpActionUrl", json!("ftp://example.com")),
            "followUpActionUrl",
        ),
        (
            with(
                "thankYouPage",
                json!({ "title": "T", "buttonType": "DANCE" }),
            ),
            "buttonType",
        ),
        (
            with(
                "thankYouPage",
                json!({ "title": "T", "websiteUrl": "nope" }),
            ),
            "websiteUrl",
        ),
        (with("intro", json!({ "style": "BOLD" })), "intro.style"),
        (
            with("trackingParameters", json!({ "n": 1 })),
            "trackingParameters",
        ),
    ];
    for (input, needle) in cases {
        let answer = call("createForm", &input, &mut FakeTransport::default());
        assert!(refused(&answer, needle), "{input}: {answer:?}");
    }
}

#[test]
fn set_form_status_archives_with_the_page_token() {
    let mut transport = FakeTransport::answering([(200, PAGE_TOKEN), (200, r#"{"success":true}"#)]);
    let input = json!({ "formId": FORM, "pageId": PAGE, "status": "archived" });
    let answer = call("setFormStatus", &input, &mut transport).unwrap();
    assert_eq!(transport.sent[1].method, Method::Post);
    assert_eq!(
        path(&transport, 1),
        format!("https://graph.facebook.com/v27.0/{FORM}")
    );
    assert_eq!(
        param(&transport, 1, "access_token").as_deref(),
        Some("EAAPage")
    );
    assert_eq!(field(&transport, 1, "status").as_deref(), Some("ARCHIVED"));
    assert_eq!(
        structured_of(&answer),
        json!({ "formId": FORM, "status": "ARCHIVED", "success": true })
    );

    for (input, needle) in [
        (
            json!({ "formId": "x", "pageId": PAGE, "status": "ACTIVE" }),
            "formId",
        ),
        (
            json!({ "formId": FORM, "pageId": "x", "status": "ACTIVE" }),
            "pageId",
        ),
        (
            json!({ "formId": FORM, "pageId": PAGE, "status": "DELETED" }),
            "status",
        ),
    ] {
        let answer = call("setFormStatus", &input, &mut FakeTransport::default());
        assert!(refused(&answer, needle), "{input}: {answer:?}");
    }
}
