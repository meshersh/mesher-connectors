// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport};
use serde_json::{Value, json};

use super::{ACCOUNT, API, account_record, answer_of, call, call_with, invalid_of, one_account};

#[test]
fn accounts_are_listed_with_their_children() {
    let two = json!({ "accounts": [
        account_record(ACCOUNT, "Example Media"),
        account_record("accounts/pub-2", "Other")
    ] });
    let children = json!({ "accounts": [account_record("accounts/pub-3", "Child")] });
    let (out, transport) = answer_of(
        "listAccounts",
        &json!({ "includeChildren": true }),
        &[two.to_string(), children.to_string(), "{}".into()],
    );
    assert_eq!(transport.sent[0].url, format!("{API}/accounts"));
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/{ACCOUNT}:listChildAccounts")
    );
    assert_eq!(
        out["accounts"][0],
        json!({
            "account": ACCOUNT,
            "publisherId": "pub-1234567890123456",
            "displayName": "Example Media",
            "state": "READY",
            "timeZone": "Europe/Berlin",
            "premium": false,
            "pendingTasks": [],
            "createTime": "2019-04-02T09:15:00Z"
        })
    );
    assert_eq!(out["accounts"][1]["account"], "accounts/pub-3");
    assert_eq!(out["accounts"][1]["parent"], ACCOUNT);
    assert_eq!(out["accounts"][2]["account"], "accounts/pub-2");
    let (out, transport) = answer_of("listAccounts", &json!({}), &[two.to_string()]);
    assert_eq!(transport.sent.len(), 1);
    assert_eq!(out["accounts"].as_array().unwrap().len(), 2);
}

/// The answers of a status call on a named account: the account, alerts,
/// policy issues, payments and sites.
fn status_answers() -> Vec<String> {
    let issue = json!({
        "name": format!("{ACCOUNT}/policyIssues/1"),
        "site": "blog.example.com",
        "entityType": "PAGE",
        "uri": "blog.example.com/a",
        "action": "WARNED",
        "policyTopics": [{ "topic": "deceptive-practices", "type": "POLICY", "mustFix": false }],
        "adRequestCount": "1840",
        "firstDetectedDate": { "year": 2026, "month": 12, "day": 10 },
        "lastDetectedDate": { "year": 2026, "month": 12, "day": 17 },
        "warningEscalationDate": { "year": 2026, "month": 12, "day": 0 },
        "adClients": ["ca-pub-1234567890123456"]
    });
    let payments = json!({ "payments": [
        { "name": format!("{ACCOUNT}/payments/unpaid"), "amount": "€412.58" },
        { "name": format!("{ACCOUNT}/payments/youtube-unpaid"), "amount": "€3.10" },
        { "name": format!("{ACCOUNT}/payments/2026-10-21"), "amount": "€355.40", "date": { "year": 2026, "month": 10, "day": 21 } },
        { "name": format!("{ACCOUNT}/payments/2026-11-21"), "amount": "€380.12", "date": { "year": 2026, "month": 11, "day": 21 } },
        { "name": format!("{ACCOUNT}/payments/2026-09-21"), "amount": "€300.00", "date": { "year": 2026, "month": 9, "day": 21 } }
    ] });
    let sites = json!({ "sites": [
        { "name": format!("{ACCOUNT}/sites/a"), "domain": "a.example.com", "state": "READY" },
        { "name": format!("{ACCOUNT}/sites/b"), "domain": "b.example.com", "state": "READY" },
        { "name": format!("{ACCOUNT}/sites/c"), "domain": "c.example.com", "state": "NEEDS_ATTENTION", "autoAdsEnabled": false }
    ] });
    vec![
        account_record(ACCOUNT, "Example Media").to_string(),
        json!({ "alerts": [{ "name": "x", "type": "payment-hold", "severity": "SEVERE", "message": "Hold" }] }).to_string(),
        json!({ "policyIssues": [issue] }).to_string(),
        payments.to_string(),
        sites.to_string(),
    ]
}

#[test]
fn status_gathers_alerts_issues_payments_and_sites() {
    let (out, transport) = answer_of(
        "getAccountStatus",
        &json!({ "account": "pub-1234567890123456", "payments": 2, "languageCode": " de " }),
        &status_answers(),
    );
    let urls: Vec<&str> = transport.sent.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            format!("{API}/{ACCOUNT}"),
            format!("{API}/{ACCOUNT}/alerts?languageCode=de"),
            format!("{API}/{ACCOUNT}/policyIssues"),
            format!("{API}/{ACCOUNT}/payments"),
            format!("{API}/{ACCOUNT}/sites"),
        ]
    );
    assert_eq!(out["account"]["displayName"], "Example Media");
    assert_eq!(
        out["alerts"],
        json!([{ "type": "payment-hold", "severity": "SEVERE", "message": "Hold" }])
    );
    assert_eq!(
        out["policyIssues"][0],
        json!({
            "site": "blog.example.com",
            "entityType": "PAGE",
            "uri": "blog.example.com/a",
            "action": "WARNED",
            "policyTopics": [{ "topic": "deceptive-practices", "type": "POLICY" }],
            "adRequestCount": 1840,
            "firstDetected": "2026-12-10",
            "lastDetected": "2026-12-17",
            "adClients": ["ca-pub-1234567890123456"],
            "policyIssue": format!("{ACCOUNT}/policyIssues/1")
        })
    );
    assert_eq!(
        out["unpaid"],
        json!([
            { "kind": "adsense", "amount": "€412.58" },
            { "kind": "youtube", "amount": "€3.10" }
        ])
    );
    assert_eq!(
        out["payments"],
        json!([
            { "date": "2026-11-21", "amount": "€380.12" },
            { "date": "2026-10-21", "amount": "€355.40" }
        ])
    );
    assert_eq!(out["sites"]["total"], 3);
    assert_eq!(
        out["sites"]["byState"],
        json!({ "READY": 2, "NEEDS_ATTENTION": 1 })
    );
    assert_eq!(
        out["sites"]["notReady"],
        json!([{ "site": format!("{ACCOUNT}/sites/c"), "domain": "c.example.com", "state": "NEEDS_ATTENTION", "autoAdsEnabled": false }])
    );
}

#[test]
fn status_lists_twelve_payments_by_default() {
    let payments: Vec<Value> = (1..=15)
        .map(|day| json!({ "name": format!("{ACCOUNT}/payments/{day}"), "amount": "€1", "date": { "year": 2026, "month": 1, "day": day } }))
        .collect();
    let mut answers = status_answers();
    answers[3] = json!({ "payments": payments }).to_string();
    let issue = json!({ "policyIssues": [{ "name": "i", "site": "x.com" }] });
    answers[2] = issue.to_string();
    let (out, _) = answer_of(
        "getAccountStatus",
        &json!({ "account": "pub-1234567890123456" }),
        &answers,
    );
    assert_eq!(out["payments"].as_array().unwrap().len(), 12);
    assert_eq!(out["payments"][0]["date"], "2026-01-15");
    assert_eq!(
        out["policyIssues"][0],
        json!({ "site": "x.com", "policyTopics": [], "policyIssue": "i" })
    );
}

#[test]
fn an_account_is_found_by_id_name_or_as_the_only_one() {
    let accounts = json!({ "accounts": [
        account_record(ACCOUNT, "Example Media"),
        account_record("accounts/pub-2", "Example Shop"),
        account_record("accounts/pub-3", "Other")
    ] })
    .to_string();
    for (given, sent) in [
        ("accounts/pub-77", "accounts/pub-77"),
        ("ca-pub-77", "accounts/pub-77"),
        (" PUB-77 ", "accounts/pub-77"),
    ] {
        let (out, transport) = answer_of("listSites", &json!({ "account": given }), &["{}".into()]);
        assert_eq!(transport.sent[0].url, format!("{API}/{sent}/sites"));
        assert_eq!(out["account"], sent);
    }
    for (given, sent) in [
        ("example shop", "accounts/pub-2"),
        ("pub-2x", "accounts/pub-2"),
        ("oth", "accounts/pub-3"),
    ] {
        let mut answers = vec![accounts.clone(), "{}".into()];
        if given == "pub-2x" {
            answers[0] =
                json!({ "accounts": [account_record("accounts/pub-2x", "Odd")] }).to_string();
        }
        let (_, transport) = answer_of("listSites", &json!({ "account": given }), &answers);
        let expected = if given == "pub-2x" {
            "accounts/pub-2x"
        } else {
            sent
        };
        assert_eq!(
            transport.sent[1].url,
            format!("{API}/{expected}/sites"),
            "{given}"
        );
    }
    let settings = FakeSettings::new([("account", "Other")]);
    let mut transport = FakeTransport::answering([(200, accounts.as_str()), (200, "{}")]);
    call_with(
        "listSites",
        &json!({ "account": " " }),
        &mut transport,
        &settings,
    )
    .unwrap();
    assert_eq!(transport.sent[1].url, format!("{API}/accounts/pub-3/sites"));
    let (_, transport) = answer_of("listSites", &json!({}), &[one_account(), "{}".into()]);
    assert_eq!(transport.sent[1].url, format!("{API}/{ACCOUNT}/sites"));
}

#[test]
fn an_account_that_is_missing_or_ambiguous_is_refused_with_choices() {
    let many: Vec<Value> = (0..22)
        .map(|n| account_record(&format!("accounts/pub-{n}"), &format!("Site {n}")))
        .collect();
    let many = json!({ "accounts": many }).to_string();
    let ask = |body: Value, answer: &str| {
        let mut transport = FakeTransport::answering([(200, answer)]);
        invalid_of(call("listSites", &body, &mut transport))
    };
    let none = ask(json!({}), r#"{"accounts":[]}"#);
    assert!(none.contains("no AdSense account"), "{none}");
    let several = ask(json!({}), &many);
    assert!(
        several.starts_with(
            "pass account (a publisher ID): 22 accounts match: accounts/pub-0 (Site 0)"
        ),
        "{several}"
    );
    assert!(several.ends_with("and 2 more"), "{several}");
    let missing = ask(json!({ "account": "Nope" }), &one_account());
    assert_eq!(
        missing,
        format!("no AdSense account matches \"Nope\": you have {ACCOUNT} (Example Media)")
    );
}
