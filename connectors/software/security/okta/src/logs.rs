// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The System Log: who did what, when, from where, and how it ended.

use mesher_connectors_kit::structured;
use mesher_connectors_kit::time::{DAY, format_day, parse_time};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    Api, Failure, Query, all_of, any_of, filled, invalid, is_id, limit, list, pick, quoted, text,
};

/// How an event ended.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Success,
    Failure,
    Allow,
    Deny,
    Challenge,
    Skipped,
    Unknown,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Self::Success => "SUCCESS",
            Self::Failure => "FAILURE",
            Self::Allow => "ALLOW",
            Self::Deny => "DENY",
            Self::Challenge => "CHALLENGE",
            Self::Skipped => "SKIPPED",
            Self::Unknown => "UNKNOWN",
        }
    }
}

/// searchSystemLog's input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Search {
    user: Option<String>,
    #[serde(default)]
    event_types: Vec<String>,
    outcome: Option<Outcome>,
    ip: Option<String>,
    target: Option<String>,
    query: Option<String>,
    filter: Option<String>,
    since: Option<String>,
    until: Option<String>,
    limit: Option<u64>,
    cursor: Option<String>,
}

/// Finds events, the newest first.
///
/// # Errors
///
/// [`Failure`] when a filter cannot be used or Okta refuses.
pub(crate) fn search(api: &mut Api<'_>, input: &Search, now: i64) -> Result<ToolResponse, Failure> {
    let size = limit(input.limit, 50, 200)?;
    let filter = filter(input)?;
    let query = match &input.query {
        Some(query) => Some(filled("query", query)?),
        None => None,
    };
    let words: Vec<&str> = query.unwrap_or_default().split_whitespace().collect();
    if words.len() > 10 || words.iter().any(|word| word.chars().count() > 40) {
        return Err(invalid(
            "query: Okta takes at most 10 words of at most 40 characters each; use user, target \
             or filter for ids and addresses",
        ));
    }
    let window = match &input.cursor {
        Some(cursor) => Window::of(cursor)?,
        None => Window::new(input, now)?,
    };
    let path = Query::default()
        .text("since", Some(&stamp(window.since)))
        .text("until", window.until.map(stamp).as_deref())
        .text("filter", filter.as_deref())
        .text("q", query)
        .text("sortOrder", Some("DESCENDING"))
        .page(size, window.after.as_deref())
        .on("/logs");
    let page = api.get(&path)?;
    let events: Vec<Value> = list(&page.value).iter().map(event).collect();
    let next = page.next.map(|after| window.cursor(&after));
    structured(&json!({
        "since": stamp(window.since), "until": window.until.map(stamp),
        "events": events, "nextCursor": next,
    }))
}

/// The stretch of time a search covers, in Unix seconds, and where in it
/// the page starts. A cursor carries all three: a time ago (`24h`) means
/// another time by the next call, and Okta's cursor belongs to the first.
#[derive(Debug)]
struct Window {
    since: i64,
    until: Option<i64>,
    after: Option<String>,
}

impl Window {
    /// The window of a search's first page.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when a time is not one, or they are swapped.
    fn new(input: &Search, now: i64) -> Result<Self, Failure> {
        let since = moment("since", input.since.as_deref().unwrap_or("7d"), now)?;
        let until = match &input.until {
            Some(until) => Some(moment("until", until, now)?),
            None => None,
        };
        if until.is_some_and(|until| until <= since) {
            return Err(invalid("until is not after since"));
        }
        let after = None;
        Ok(Self {
            since,
            until,
            after,
        })
    }

    /// The window and page a `nextCursor` names.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when `cursor` is not one of ours.
    fn of(cursor: &str) -> Result<Self, Failure> {
        let parse = || {
            let (since, rest) = cursor.split_once(':')?;
            let (until, after) = rest.split_once(':')?;
            Some((since.parse().ok()?, until.parse().ok(), after.to_owned()))
        };
        let (since, until, after) = parse()
            .ok_or_else(|| invalid("cursor: give the nextCursor of an earlier answer as it is"))?;
        let after = Some(after);
        Ok(Self {
            since,
            until,
            after,
        })
    }

    /// The `nextCursor` of the page that starts after Okta's `after`.
    fn cursor(&self, after: &str) -> String {
        let until = self.until.map(|until| until.to_string());
        format!("{}:{}:{after}", self.since, until.unwrap_or_default())
    }
}

/// The filter expression of the inputs, `None` without any.
fn filter(input: &Search) -> Result<Option<String>, Failure> {
    let mut terms = Vec::new();
    if let Some(user) = &input.user {
        let user = filled("user", user)?;
        let key = if is_id(user, "00u") {
            "id"
        } else {
            "alternateId"
        };
        terms.push(any_of(&[
            format!("actor.{key} eq {}", quoted(user)),
            format!("target.{key} eq {}", quoted(user)),
        ]));
    }
    if !input.event_types.is_empty() {
        let mut any = Vec::new();
        for kind in &input.event_types {
            let kind = filled("eventTypes", kind)?;
            any.push(match kind.strip_suffix('*') {
                Some(start) => format!("eventType sw {}", quoted(filled("eventTypes", start)?)),
                None => format!("eventType eq {}", quoted(kind)),
            });
        }
        terms.push(any_of(&any));
    }
    if let Some(outcome) = input.outcome {
        terms.push(format!("outcome.result eq {}", quoted(outcome.as_str())));
    }
    if let Some(ip) = &input.ip {
        terms.push(format!("client.ipAddress eq {}", quoted(filled("ip", ip)?)));
    }
    if let Some(target) = &input.target {
        terms.push(format!(
            "target.id eq {}",
            quoted(filled("target", target)?)
        ));
    }
    if let Some(filter) = &input.filter {
        let filter = filled("filter", filter)?;
        terms.push(if terms.is_empty() {
            filter.to_owned()
        } else {
            format!("({filter})")
        });
    }
    Ok(all_of(&terms))
}

/// The time `value` names, in Unix seconds: a time ago (`30m`, `24h`,
/// `7d`), or an ISO 8601 date or date-time.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when it names none.
fn moment(field: &str, value: &str, now: i64) -> Result<i64, Failure> {
    let value = value.trim();
    let ago = [("m", 60), ("h", 3600), ("d", DAY)]
        .into_iter()
        .find_map(|(unit, seconds)| {
            let count: u32 = value.strip_suffix(unit)?.parse().ok()?;
            Some(now - i64::from(count) * seconds)
        });
    ago.or_else(|| parse_time(value)).ok_or_else(|| {
        invalid(format!(
            "{field} {value:?} is not a time: give 30m, 24h, 7d, 2026-12-01 or \
             2026-12-01T09:30:00Z"
        ))
    })
}

/// `seconds` since the epoch as Okta takes times.
fn stamp(seconds: i64) -> String {
    let clock = seconds.rem_euclid(DAY);
    format!(
        "{}T{:02}:{:02}:{:02}.000Z",
        format_day(seconds.div_euclid(DAY)),
        clock / 3600,
        clock / 60 % 60,
        clock % 60
    )
}

/// What the answer shows of an event.
fn event(event: &Value) -> Value {
    let who = |who: &Value| {
        json!({
            "type": who["type"], "id": who["id"],
            "name": who["displayName"], "login": who["alternateId"],
        })
    };
    let client = &event["client"];
    let place: Vec<&str> = ["city", "state", "country"]
        .iter()
        .map(|part| text(&client["geographicalContext"][*part]))
        .filter(|part| !part.is_empty())
        .collect();
    let agent = &client["userAgent"];
    let device: Vec<&str> = [&agent["browser"], &agent["os"], &client["device"]]
        .into_iter()
        .map(text)
        .filter(|part| !part.is_empty())
        .collect();
    let targets: Vec<Value> = list(&event["target"]).iter().map(who).collect();
    let mut out = pick(event, &["uuid", "published", "eventType"]);
    out.insert("message".into(), event["displayMessage"].clone());
    out.insert("severity".into(), event["severity"].clone());
    out.insert("outcome".into(), event["outcome"]["result"].clone());
    out.insert("reason".into(), event["outcome"]["reason"].clone());
    out.insert("actor".into(), who(&event["actor"]));
    out.insert("ip".into(), client["ipAddress"].clone());
    out.insert("place".into(), place.join(", ").into());
    out.insert("device".into(), device.join(", ").into());
    out.insert("targets".into(), targets.into());
    let session = &event["authenticationContext"]["externalSessionId"];
    out.insert("sessionId".into(), session.clone());
    out.insert("transactionId".into(), event["transaction"]["id"].clone());
    Value::Object(out)
}
