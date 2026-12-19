// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Suppressions: why an address gets no email (bounces, blocks, invalid
//! emails, spam reports, global and group unsubscribes), the newest
//! entries of one list, and lifting an address off them.

use mesher_connectors_kit::{Failure, Transport, encode, structured, with_query};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Api;
use crate::sendgrid::{Lookup, NameOrId, decode, fetch, found, id_text, invalid, str_of};
use crate::time::seconds;

/// The most entries one page of a suppression list gives.
const MAX_LIMIT: u32 = 500;

/// A suppression list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Addresses that bounced.
    Bounces,
    /// Addresses a receiving server blocked.
    Blocks,
    /// Malformed or unknown addresses.
    InvalidEmails,
    /// Recipients who marked email as spam.
    SpamReports,
    /// Global unsubscribes: no email at all.
    Unsubscribes,
}

impl Kind {
    /// Every list, in the order the answers give them.
    const ALL: [Self; 5] = [
        Self::Bounces,
        Self::Blocks,
        Self::InvalidEmails,
        Self::SpamReports,
        Self::Unsubscribes,
    ];

    /// Its name in the tools.
    const fn name(self) -> &'static str {
        match self {
            Self::Bounces => "bounces",
            Self::Blocks => "blocks",
            Self::InvalidEmails => "invalidEmails",
            Self::SpamReports => "spamReports",
            Self::Unsubscribes => "unsubscribes",
        }
    }

    /// The path of the whole list.
    const fn list(self) -> &'static str {
        match self {
            Self::Bounces => "/v3/suppression/bounces",
            Self::Blocks => "/v3/suppression/blocks",
            Self::InvalidEmails => "/v3/suppression/invalid_emails",
            Self::SpamReports => "/v3/suppression/spam_reports",
            Self::Unsubscribes => "/v3/suppression/unsubscribes",
        }
    }

    /// The path of `email`'s entry, to read or delete.
    fn entry(self, email: &str) -> String {
        match self {
            Self::Unsubscribes => format!("/v3/asm/suppressions/global/{}", encode(email)),
            other => format!("{}/{}", other.list(), encode(email)),
        }
    }
}

/// The input of `findSuppressions`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FindSuppressions {
    email: Option<String>,
    kind: Option<Kind>,
    since: Option<Value>,
    until: Option<Value>,
    limit: Option<u32>,
    offset: Option<u32>,
    search: Option<String>,
}

/// `findSuppressions`: with `email`, every list it is on (and the
/// unsubscribe groups it left); with `kind`, that list's entries.
pub fn find_suppressions(
    api: &Api,
    transport: &mut impl Transport,
    input: &FindSuppressions,
) -> Result<ToolResponse, Failure> {
    match (input.email.as_deref().map(str::trim), input.kind) {
        (Some(email), None) if !email.is_empty() => {
            let listing = input.since.is_some()
                || input.until.is_some()
                || input.limit.is_some()
                || input.offset.is_some()
                || input.search.is_some();
            if listing {
                return Err(invalid(
                    "email checks one address; since, until, limit, offset and search page a kind",
                ));
            }
            check_email(api, transport, email)
        }
        (None, Some(kind)) => list(api, transport, input, kind),
        _ => Err(invalid(
            "give email (to check one address) or kind (to list bounces, blocks, \
             invalidEmails, spamReports or unsubscribes)",
        )),
    }
}

/// Every list `email` is on, and the groups it unsubscribed from.
fn check_email(
    api: &Api,
    transport: &mut impl Transport,
    email: &str,
) -> Result<ToolResponse, Failure> {
    let mut out = json!({ "email": email, "suppressed": false });
    let mut suppressed = false;
    for kind in Kind::ALL {
        let answer = found(transport, api.get(&kind.entry(email)))?;
        let body: Value = match answer {
            Some(response) => decode(&response.body)?,
            None => Value::Null,
        };
        if kind == Kind::Unsubscribes {
            let listed = !str_of(&body, "recipient_email").is_empty();
            suppressed |= listed;
            out["globalUnsubscribe"] = json!(listed);
        } else {
            let entries = match body {
                Value::Array(entries) => entries,
                _ => Vec::new(),
            };
            suppressed |= !entries.is_empty();
            out[kind.name()] = Value::Array(entries);
        }
    }
    let path = format!("/v3/asm/suppressions/{}", encode(email));
    let groups: Value = fetch(transport, api.get(&path))?;
    let left: Vec<Value> = groups
        .get("suppressions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|g| g.get("suppressed").and_then(Value::as_bool) == Some(true))
        .map(|g| json!({ "id": g.get("id"), "name": str_of(g, "name") }))
        .collect();
    suppressed |= !left.is_empty();
    out["groupUnsubscribes"] = Value::Array(left);
    out["suppressed"] = json!(suppressed);
    structured(&out)
}

/// A page of the `kind` list, newest entries as `SendGrid` orders them.
fn list(
    api: &Api,
    transport: &mut impl Transport,
    input: &FindSuppressions,
    kind: Kind,
) -> Result<ToolResponse, Failure> {
    let limit = input.limit.unwrap_or(50);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_LIMIT}")));
    }
    let since = input
        .since
        .as_ref()
        .map(|at| seconds("since", at))
        .transpose()?;
    let until = input
        .until
        .as_ref()
        .map(|at| seconds("until", at))
        .transpose()?;
    let url = with_query(
        kind.list(),
        [
            ("start_time", since.map(|s| s.to_string())),
            ("end_time", until.map(|s| s.to_string())),
            ("limit", Some(limit.to_string())),
            ("offset", input.offset.map(|o| o.to_string())),
            (
                "email",
                input
                    .search
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
            ),
        ],
    );
    let entries: Vec<Value> = fetch(transport, api.get(&url))?;
    let more = entries.len() >= limit as usize;
    structured(&json!({ "kind": kind.name(), "entries": entries, "more": more }))
}

/// The input of `removeSuppression`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveSuppression {
    email: String,
    #[serde(default)]
    from: Vec<Kind>,
    #[serde(default)]
    groups: Vec<NameOrId>,
}

/// `removeSuppression`: lets email reach `email` again by taking it off
/// the lists and unsubscribe groups named.
pub fn remove_suppression(
    api: &Api,
    transport: &mut impl Transport,
    input: &RemoveSuppression,
) -> Result<ToolResponse, Failure> {
    let email = input.email.trim();
    if email.is_empty() || (input.from.is_empty() && input.groups.is_empty()) {
        return Err(invalid(
            "give the email and the lists to take it off: from (bounces, blocks, \
             invalidEmails, spamReports, unsubscribes) and/or groups",
        ));
    }
    let mut removed = Vec::new();
    let mut not_listed = Vec::new();
    for kind in &input.from {
        let gone = found(transport, api.delete(&kind.entry(email)))?.is_some();
        if gone { &mut removed } else { &mut not_listed }.push(json!(kind.name()));
    }
    let groups = Lookup::Groups.resolve(api, transport, &input.groups)?;
    for group in groups {
        let path = format!(
            "/v3/asm/groups/{}/suppressions/{}",
            encode(&id_text(&group)),
            encode(email)
        );
        let gone = found(transport, api.delete(&path))?.is_some();
        let shown = json!({ "group": group.get("id"), "name": group.get("name") });
        if gone { &mut removed } else { &mut not_listed }.push(shown);
    }
    structured(&json!({ "email": email, "removed": removed, "notListed": not_listed }))
}
