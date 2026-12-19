// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listAccounts` and `getAccountStatus`: the accounts a user reaches, and
//! what needs attention in one (alerts, policy issues, payments, sites).

use mesher_connectors_kit::{Failure, Transport, structured, with_query};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::tools::{account as account_view, given, site};
use crate::wire::{array, collect, fetch, number, pick, put_date, text};
use crate::{Api, get, wire};

/// Paid payments `getAccountStatus` lists unless told otherwise.
const DEFAULT_PAYMENTS: usize = 12;

/// `listAccounts` input.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ListInput {
    /// Also list each account's child (sub-)accounts.
    #[serde(default)]
    include_children: bool,
}

/// Lists the accounts, with their children when asked.
pub fn list(
    api: &Api,
    transport: &mut impl Transport,
    input: &ListInput,
) -> Result<ToolResponse, Failure> {
    let accounts = collect(transport, &api.url("accounts"), "accounts")?;
    let mut out = Vec::new();
    for account in &accounts {
        out.push(account_view(account));
        if input.include_children {
            let name = text(account, "/name");
            let url = api.url(&format!("{name}:listChildAccounts"));
            for child in collect(transport, &url, "accounts")? {
                let mut view = account_view(&child);
                view["parent"] = Value::String(name.into());
                out.push(view);
            }
        }
    }
    structured(&json!({ "accounts": out }))
}

/// `getAccountStatus` input.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StatusInput {
    account: Option<String>,
    /// How many paid payments to list, newest first.
    payments: Option<usize>,
    /// The language of alert messages (BCP-47).
    language_code: Option<String>,
}

/// An account's details, alerts, policy issues, payments and sites.
pub fn status(
    api: &Api,
    transport: &mut impl Transport,
    input: &StatusInput,
) -> Result<ToolResponse, Failure> {
    let name = wire::account(api, transport, input.account.as_deref())?;
    let account = fetch(transport, get(api.url(&name)))?;
    let alerts_url = with_query(
        &api.url(&format!("{name}/alerts")),
        [(
            "languageCode",
            given(input.language_code.as_ref()).map(str::to_owned),
        )],
    );
    let alerts = fetch(transport, get(alerts_url))?;
    let issues = collect(
        transport,
        &api.url(&format!("{name}/policyIssues")),
        "policyIssues",
    )?;
    let payments = fetch(transport, get(api.url(&format!("{name}/payments"))))?;
    let sites = collect(transport, &api.url(&format!("{name}/sites")), "sites")?;
    let (unpaid, paid) = payments_of(
        array(&payments, "payments"),
        input.payments.unwrap_or(DEFAULT_PAYMENTS),
    );
    structured(&json!({
        "account": account_view(&account),
        "alerts": array(&alerts, "alerts").iter().map(alert).collect::<Vec<_>>(),
        "policyIssues": issues.iter().map(policy_issue).collect::<Vec<_>>(),
        "unpaid": unpaid,
        "payments": paid,
        "sites": sites_summary(&sites),
    }))
}

/// An alert as the tool gives it.
fn alert(alert: &Value) -> Value {
    Value::Object(pick(
        alert,
        &[
            ("type", "/type"),
            ("severity", "/severity"),
            ("message", "/message"),
        ],
    ))
}

/// A policy issue as the tool gives it: counts as numbers, dates as
/// `YYYY-MM-DD`.
fn policy_issue(issue: &Value) -> Value {
    let mut out = pick(
        issue,
        &[
            ("site", "/site"),
            ("entityType", "/entityType"),
            ("siteSection", "/siteSection"),
            ("uri", "/uri"),
            ("action", "/action"),
        ],
    );
    let topics: Vec<Value> = array(issue, "policyTopics")
        .iter()
        .map(|topic| Value::Object(pick(topic, &[("topic", "/topic"), ("type", "/type")])))
        .collect();
    out.insert("policyTopics".into(), Value::Array(topics));
    if let Some(count) = issue.get("adRequestCount") {
        out.insert("adRequestCount".into(), number(count));
    }
    put_date(&mut out, "firstDetected", issue, "/firstDetectedDate");
    put_date(&mut out, "lastDetected", issue, "/lastDetectedDate");
    put_date(
        &mut out,
        "warningEscalation",
        issue,
        "/warningEscalationDate",
    );
    out.extend(pick(
        issue,
        &[("adClients", "/adClients"), ("policyIssue", "/name")],
    ));
    Value::Object(out)
}

/// The unpaid balances (`AdSense` and `YouTube`) and the newest `limit`
/// paid payments, newest first.
fn payments_of(payments: &[Value], limit: usize) -> (Vec<Value>, Vec<Value>) {
    let mut unpaid = Vec::new();
    let mut paid = Vec::new();
    for payment in payments {
        let name = text(payment, "/name");
        let amount = Value::String(text(payment, "/amount").into());
        if name.ends_with("/youtube-unpaid") {
            unpaid.push(json!({ "kind": "youtube", "amount": amount }));
        } else if name.ends_with("/unpaid") {
            unpaid.push(json!({ "kind": "adsense", "amount": amount }));
        } else {
            let mut out = Map::new();
            put_date(&mut out, "date", payment, "/date");
            out.insert("amount".into(), amount);
            paid.push(Value::Object(out));
        }
    }
    paid.sort_by(|a, b| text(b, "/date").cmp(text(a, "/date")));
    paid.truncate(limit);
    (unpaid, paid)
}

/// How many sites there are in each state, and those not ready.
fn sites_summary(sites: &[Value]) -> Value {
    let mut by_state = Map::new();
    for one in sites {
        let state = text(one, "/state");
        let count = by_state.get(state).and_then(Value::as_u64).unwrap_or(0);
        by_state.insert(state.into(), Value::from(count + 1));
    }
    let attention: Vec<Value> = sites
        .iter()
        .filter(|one| text(one, "/state") != "READY")
        .map(site)
        .collect();
    json!({ "total": sites.len(), "byState": by_state, "notReady": attention })
}
