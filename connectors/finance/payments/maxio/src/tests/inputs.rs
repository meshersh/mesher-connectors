// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// Inputs refused before anything is sent: tool, body, part of the
/// refusal.
const REFUSED: &[(&str, &str, &str)] = &[
    (
        "findSubscriptions",
        r#"{"limit": 0}"#,
        "limit must be 1 to 200",
    ),
    (
        "findSubscriptions",
        r#"{"limit": 201}"#,
        "limit must be 1 to 200",
    ),
    ("findSubscriptions", r#"{"page": 0}"#, "page counts from 1"),
    (
        "findSubscriptions",
        r#"{"reference": "x", "state": "active"}"#,
        "reference finds one subscription",
    ),
    (
        "findSubscriptions",
        r#"{"dateField": "canceledAt"}"#,
        "dateField needs since or until",
    ),
    (
        "findSubscriptions",
        r#"{"since": "soon"}"#,
        "since \"soon\" is not a date",
    ),
    (
        "findSubscriptions",
        r#"{"until": "later"}"#,
        "until \"later\" is not a date",
    ),
    (
        "getSubscription",
        r"{}",
        "give the subscription's id or its reference",
    ),
    (
        "getSubscription",
        r#"{"id": 1, "reference": "x"}"#,
        "give the subscription's id or its reference",
    ),
    (
        "getSubscription",
        r#"{"reference": " "}"#,
        "give the subscription's id",
    ),
    (
        "createSubscription",
        r#"{"customerId": 1}"#,
        "give the product (its handle or id)",
    ),
    (
        "createSubscription",
        r#"{"pricePoint": "p", "customerId": 1, "components": [{"component": 1}]}"#,
        "pricePoint needs the product",
    ),
    (
        "createSubscription",
        r#"{"product": "p"}"#,
        "give one customer",
    ),
    (
        "createSubscription",
        r#"{"product": "p", "customerId": 1, "customerReference": "r"}"#,
        "give one customer",
    ),
    (
        "createSubscription",
        r#"{"product": "p", "customer": {"firstName": "A", "email": " "}}"#,
        "a new customer needs firstName, lastName and email: lastName, email missing",
    ),
    ("changeSubscription", r#"{"id": 1}"#, "nothing to change"),
    (
        "changeSubscription",
        r#"{"product": "p"}"#,
        "give the subscription's id",
    ),
    (
        "changeSubscription",
        r#"{"id": 1, "when": "now"}"#,
        "when applies to a product or pricePoint change",
    ),
    (
        "changeSubscription",
        r#"{"id": 1, "product": "p", "preservePeriod": true}"#,
        "preservePeriod applies to a product change with when now",
    ),
    (
        "changeSubscription",
        r#"{"id": 1, "preservePeriod": false, "newReference": "r"}"#,
        "preservePeriod applies",
    ),
    (
        "changeSubscription",
        r#"{"id": 1, "pricePoint": "p", "when": "now"}"#,
        "a change now migrates the subscription: give the product too",
    ),
    (
        "changeSubscription",
        r#"{"id": 1, "product": "p", "cancelProductChange": true}"#,
        "cancelProductChange cancels a scheduled change",
    ),
    (
        "changeSubscription",
        r#"{"id": 1, "memo": "m", "newReference": "r"}"#,
        "memo goes with components",
    ),
    (
        "changeSubscription",
        r#"{"id": 1, "when": "renewal", "memo": "m"}"#,
        "when applies to a product or pricePoint change; memo goes with components",
    ),
    (
        "setSubscriptionState",
        r#"{"action": "resume"}"#,
        "give the subscription's id",
    ),
    (
        "setSubscriptionState",
        r#"{"id": 1, "action": "pause", "message": "m"}"#,
        "message does not apply to pause",
    ),
    (
        "setSubscriptionState",
        r#"{"id": 1, "action": "cancelNow", "resumeAt": "2027-01-01", "couponCode": "C"}"#,
        "resumeAt, couponCode do not apply to cancelNow",
    ),
    (
        "setSubscriptionState",
        r#"{"id": 1, "action": "resume", "reasonCode": "r", "includeTrial": true, "preserveBalance": true, "resumePeriod": true}"#,
        "reasonCode, includeTrial, preserveBalance, resumePeriod do not apply to resume",
    ),
    ("findCustomers", r#"{"page": 0}"#, "page counts from 1"),
    (
        "findCustomers",
        r#"{"reference": "r", "query": "q"}"#,
        "reference finds one customer",
    ),
    (
        "findCustomers",
        r#"{"dateField": "updatedAt"}"#,
        "dateField needs since or until",
    ),
    (
        "findCustomers",
        r#"{"since": "x"}"#,
        "since \"x\" is not a date",
    ),
    (
        "findCustomers",
        r#"{"until": "y"}"#,
        "until \"y\" is not a date",
    ),
    (
        "getCustomer",
        r"{}",
        "give the customer's id or its reference",
    ),
    ("saveCustomer", r"{}", "nothing to save"),
    ("saveCustomer", r#"{"id": 1}"#, "nothing to save"),
    ("saveCustomer", r#"{"reference": "r"}"#, "nothing to save"),
    (
        "saveCustomer",
        r#"{"firstName": "A", "lastName": "B"}"#,
        "a new customer needs firstName, lastName and email: email missing",
    ),
    (
        "findInvoices",
        r#"{"limit": 500}"#,
        "limit must be 1 to 200",
    ),
    (
        "findInvoices",
        r#"{"uid": "inv_1", "status": "paid"}"#,
        "uid reads one invoice",
    ),
    (
        "findInvoices",
        r#"{"dateField": "paidDate"}"#,
        "dateField needs since or until",
    ),
    (
        "findInvoices",
        r#"{"since": "x"}"#,
        "since \"x\" is not a date",
    ),
    (
        "findInvoices",
        r#"{"until": "y"}"#,
        "until \"y\" is not a date",
    ),
    (
        "listCatalog",
        r#"{"include": []}"#,
        "include lists products, components or both",
    ),
    (
        "recordUsage",
        r#"{"id": 1, "component": "c", "quantity": 0}"#,
        "quantity must not be 0",
    ),
    (
        "recordUsage",
        r#"{"component": "c", "quantity": 1}"#,
        "give the subscription's id",
    ),
];

#[test]
fn input_maxio_would_refuse_is_refused_before_sending() {
    for (tool, body, part) in REFUSED {
        refused(tool, &serde_json::from_str(body).unwrap(), part);
    }
}

/// The request line `tool` sends for `body`, answered with `answer`.
fn query_of(tool: &str, body: &Value, answer: &str) -> String {
    let mut transport = FakeTransport::answering([(200, answer)]);
    ok(tool, body, &mut transport);
    line_of(&transport, 0)
}

#[test]
fn every_filter_value_reaches_the_query_as_maxio_names_it() {
    let states = [
        "active",
        "trialing",
        "past_due",
        "unpaid",
        "canceled",
        "expired",
        "on_hold",
        "awaiting_signup",
        "awaiting_signup_date",
        "trial_ended",
        "pending_cancellation",
        "pending_renewal",
        "suspended",
        "expired_cards",
        "prepaid_dunning",
    ];
    for state in states {
        let line = query_of("findSubscriptions", &json!({ "state": state }), "[]");
        assert!(line.ends_with(&format!("&state={state}")), "{line}");
    }
    let dates = [
        ("createdAt", "created_at"),
        ("updatedAt", "updated_at"),
        ("activatedAt", "activated_at"),
        ("canceledAt", "canceled_at"),
        ("expiresAt", "expires_at"),
        ("currentPeriodStartsAt", "current_period_starts_at"),
        ("currentPeriodEndsAt", "current_period_ends_at"),
        ("trialStartedAt", "trial_started_at"),
        ("trialEndedAt", "trial_ended_at"),
    ];
    for (field, name) in dates {
        let body = json!({ "dateField": field, "until": "today" });
        let line = query_of("findSubscriptions", &body, "[]");
        assert!(
            line.ends_with(&format!("date_field={name}&end_date=2026-12-20")),
            "{line}"
        );
    }
    let sorts = [
        ("signupDate", "signup_date"),
        ("createdAt", "created_at"),
        ("updatedAt", "updated_at"),
        ("periodEnd", "period_end"),
        ("nextAssessment", "next_assessment"),
        ("expiresAt", "expires_at"),
        ("totalPayments", "total_payments"),
        ("openBalance", "open_balance"),
    ];
    for (sort, name) in sorts {
        let body = json!({ "sort": sort, "direction": "asc" });
        let line = query_of("findSubscriptions", &body, "[]");
        assert!(
            line.ends_with(&format!("&sort={name}&direction=asc")),
            "{line}"
        );
    }
    let body = json!({ "product": "Pro (monthly)", "customerId": 7, "couponCode": "SAVE 10" });
    assert_eq!(
        query_of("findSubscriptions", &body, "[]"),
        "GET /subscriptions.json?page=1&per_page=20&product=Pro%20%28monthly%29&customer_id=7&coupon_code=SAVE%2010"
    );
    let line = query_of("findSubscriptions", &json!({ "product": "6153291" }), "[]");
    assert!(line.ends_with("&product=6153291"), "{line}");
}

#[test]
fn every_invoice_and_customer_filter_value_reaches_the_query() {
    let empty = r#"{"invoices": []}"#;
    for status in [
        "draft",
        "open",
        "pending",
        "paid",
        "voided",
        "canceled",
        "processing",
    ] {
        let line = query_of("findInvoices", &json!({ "status": status }), empty);
        assert!(line.ends_with(&format!("&status={status}")), "{line}");
    }
    for (field, name) in [
        ("issueDate", "issue_date"),
        ("dueDate", "due_date"),
        ("paidDate", "paid_date"),
        ("createdAt", "created_at"),
        ("updatedAt", "updated_at"),
    ] {
        let body = json!({ "dateField": field, "since": "yesterday", "until": "today" });
        let line = query_of("findInvoices", &body, empty);
        assert!(
            line.ends_with(&format!(
                "date_field={name}&start_date=2026-12-19&end_date=2026-12-20"
            )),
            "{line}"
        );
    }
    for (sort, name) in [
        ("number", "number"),
        ("issueDate", "issue_date"),
        ("dueDate", "due_date"),
        ("totalAmount", "total_amount"),
        ("dueAmount", "due_amount"),
        ("status", "status"),
        ("createdAt", "created_at"),
        ("updatedAt", "updated_at"),
    ] {
        let line = query_of("findInvoices", &json!({ "sort": sort }), empty);
        assert!(line.ends_with(&format!("&sort={name}")), "{line}");
    }
    let body = json!({ "subscriptionId": 9, "number": "2291" });
    assert_eq!(
        query_of("findInvoices", &body, empty),
        "GET /invoices.json?page=1&per_page=20&subscription_id=9&number=2291"
    );
    let body = json!({ "dateField": "updatedAt", "until": "today" });
    assert_eq!(
        query_of("findCustomers", &body, "[]"),
        "GET /customers.json?page=1&per_page=20&date_field=updated_at&end_date=2026-12-20"
    );
}

/// Each request `tool` sends for `body` (answered with `answers`): its
/// line and its body (null when it has none).
fn sent_body(tool: &str, body: &Value, answers: &[(u16, &str)]) -> Vec<(String, Value)> {
    let mut transport = FakeTransport::answering(answers.iter().copied());
    ok(tool, body, &mut transport);
    (0..transport.sent.len())
        .map(|n| {
            let sent = if transport.sent[n].body.is_empty() {
                Value::Null
            } else {
                transport.body(n)
            };
            (line_of(&transport, n), sent)
        })
        .collect()
}

/// A subscription answer.
fn subscription() -> String {
    json!({ "subscription": { "id": 5, "state": "active", "customer": { "id": 9 } } }).to_string()
}

#[test]
fn a_subscription_is_created_from_ids_and_on_off_components() {
    let answer = subscription();
    let body = json!({
        "product": 6153291,
        "pricePoint": "2104476",
        "customerId": 41022871,
        "components": [
            { "component": 1870010, "enabled": true, "pricePoint": 2200400 },
            { "component": "handle:seats", "quantity": 2.5, "pricePoint": "seats-standard" }
        ],
        "nextBillingAt": "2027-01-01T00:00:00Z",
        "currency": "EUR",
        "metafields": { "plan_owner": "Maya" }
    });
    let sent = sent_body("createSubscription", &body, &[(201, &answer)]);
    assert_eq!(
        sent,
        [(
            "POST /subscriptions.json".to_owned(),
            json!({ "subscription": {
                "product_id": 6153291,
                "product_price_point_id": 2104476,
                "customer_id": 41022871,
                "components": [
                    { "component_id": 1870010, "enabled": true, "price_point_id": 2200400 },
                    { "component_id": "handle:seats", "allocated_quantity": 2.5, "price_point_id": "seats-standard" }
                ],
                "next_billing_at": "2027-01-01T00:00:00Z",
                "currency": "EUR",
                "metafields": { "plan_owner": "Maya" }
            } })
        )]
    );
    let body = json!({ "components": [{ "component": "seats", "quantity": 3 }], "customerId": 1 });
    let sent = sent_body("createSubscription", &body, &[(201, &answer)]);
    assert_eq!(
        sent[0].1,
        json!({ "subscription": { "customer_id": 1, "components": [{ "component_id": "handle:seats", "allocated_quantity": 3 }] } })
    );
}

#[test]
fn a_change_sends_each_step_it_was_given() {
    let answer = subscription();
    let body = json!({
        "id": 5,
        "pricePoint": "pro-monthly-nonprofit",
        "paymentCollectionMethod": "remittance",
        "netTerms": 15,
        "newReference": "sub-5",
        "receivesInvoiceEmails": false,
        "expiresAt": "2027-06-30T00:00:00Z",
        "components": [{ "componentId": 1873301, "quantity": 4, "pricePoint": 2205001 }]
    });
    let sent = sent_body(
        "changeSubscription",
        &body,
        &[(200, &answer), (200, "[]"), (200, &answer)],
    );
    assert_eq!(
        sent,
        [
            (
                "PUT /subscriptions/5.json".to_owned(),
                json!({ "subscription": {
                    "product_price_point_handle": "pro-monthly-nonprofit",
                    "product_change_delayed": true,
                    "payment_collection_method": "remittance",
                    "net_terms": 15,
                    "reference": "sub-5",
                    "receives_invoice_emails": false,
                    "expires_at": "2027-06-30T00:00:00Z"
                } })
            ),
            (
                "POST /subscriptions/5/allocations.json".to_owned(),
                json!({ "allocations": [{ "component_id": 1873301, "quantity": 4, "price_point_id": 2205001 }] })
            ),
            ("GET /subscriptions/5.json".to_owned(), Value::Null),
        ]
    );
    let body = json!({ "id": 5, "cancelProductChange": true });
    let mut transport = FakeTransport::answering([(200, answer.as_str()), (200, answer.as_str())]);
    let got = ok("changeSubscription", &body, &mut transport);
    assert_eq!(got["done"], json!(["settings"]));
    assert_eq!(got["allocations"], Value::Null);
    assert_eq!(
        transport.body(0),
        json!({ "subscription": { "next_product_id": "" } })
    );
    let body = json!({ "id": 5, "product": 6153302, "pricePoint": 2104490, "when": "now", "preservePeriod": false });
    let sent = sent_body(
        "changeSubscription",
        &body,
        &[(200, &answer), (200, &answer)],
    );
    assert_eq!(
        sent[0].1,
        json!({ "migration": { "product_id": 6153302, "product_price_point_id": 2104490, "preserve_period": false } })
    );
}

#[test]
fn each_state_change_sends_its_request() {
    let answer = subscription();
    let message = r#"{"message": "This subscription will be canceled at the end of the current billing period"}"#;
    let cases = [
        (
            json!({ "id": 5, "action": "cancelAtPeriodEnd" }),
            vec![(200, message), (200, answer.as_str())],
            "POST /subscriptions/5/delayed_cancel.json",
            json!({}),
        ),
        (
            json!({ "id": 5, "action": "cancelNow", "message": "Fraud" }),
            vec![(200, answer.as_str())],
            "DELETE /subscriptions/5.json",
            json!({ "subscription": { "cancellation_message": "Fraud" } }),
        ),
        (
            json!({ "id": 5, "action": "pause" }),
            vec![(200, answer.as_str())],
            "POST /subscriptions/5/hold.json",
            json!({}),
        ),
        (
            json!({ "id": 5, "action": "resume" }),
            vec![(200, answer.as_str())],
            "POST /subscriptions/5/resume.json",
            json!({}),
        ),
        (
            json!({ "id": 5, "action": "reactivate", "includeTrial": true, "preserveBalance": false, "couponCode": "BACK10" }),
            vec![(200, answer.as_str())],
            "PUT /subscriptions/5/reactivate.json",
            json!({ "include_trial": true, "preserve_balance": false, "coupon_code": "BACK10" }),
        ),
    ];
    for (body, answers, line, sent) in cases {
        let got = sent_body("setSubscriptionState", &body, &answers);
        assert_eq!(got[0], (line.to_owned(), sent), "{body}");
    }
}

#[test]
fn usage_names_a_price_point_and_handles_are_encoded() {
    let answer = json!({ "usage": { "id": 1, "quantity": 2.5 } }).to_string();
    let body = json!({ "id": 5, "component": "handle:api calls", "quantity": 2.5, "pricePoint": "api-calls-standard" });
    let sent = sent_body("recordUsage", &body, &[(200, &answer)]);
    assert_eq!(
        sent,
        [(
            "POST /subscriptions/5/components/handle:api%20calls/usages.json".to_owned(),
            json!({ "usage": { "quantity": 2.5, "price_point_id": "api-calls-standard" } })
        )]
    );
}

#[test]
fn a_customer_without_a_reference_is_created_and_an_id_updates() {
    let answer = json!({ "customer": { "id": 12 } }).to_string();
    let body = json!({ "firstName": "A", "lastName": "B", "email": "a@b.example", "address2": "Unit 4", "taxExempt": true, "parentId": 3, "locale": "fr-FR", "vatNumber": "FR1", "city": "Paris", "state": "75", "zip": "75001", "address": "1 rue", "phone": "+33" });
    let sent = sent_body("saveCustomer", &body, &[(201, &answer)]);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "POST /customers.json");
    assert_eq!(sent[0].1["customer"]["address_2"], "Unit 4");
    assert_eq!(sent[0].1["customer"]["parent_id"], 3);
    let mut transport = FakeTransport::answering([(201, answer.as_str())]);
    assert_eq!(ok("saveCustomer", &body, &mut transport)["created"], true);
    let body = json!({ "id": 12, "reference": "acme-12" });
    let sent = sent_body("saveCustomer", &body, &[(200, &answer)]);
    assert_eq!(sent[0].0, "PUT /customers/12.json");
}
