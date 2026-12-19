// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getVisitorLog`: recent visits with what each visitor did, the real-time
//! counters, and one visitor's profile.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::period::{Period, When};
use crate::value::{self, Kind, pick};
use crate::{Client, Id, Params, api_error, invalid, params};

/// The most visits one call gives.
const MAX_VISITS: u32 = 100;

/// The visits a call gives unless asked for more.
const DEFAULT_VISITS: u32 = 20;

/// The most minutes the real-time counters look back.
const MAX_MINUTES: u32 = 2880;

/// `getVisitorLog`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct VisitorLogInput {
    site_id: Option<Id>,
    visitor_id: Option<String>,
    segment: Option<String>,
    period: Option<Period>,
    date: Option<String>,
    min_timestamp: Option<i64>,
    limit: Option<u32>,
    realtime_minutes: Option<u32>,
    include_actions: Option<bool>,
}

/// The visit log, the real-time counters, or one visitor's profile.
pub(crate) fn get_visitor_log(
    client: &mut Client<'_, impl Transport>,
    input: &VisitorLogInput,
) -> Result<ToolResponse, Failure> {
    let limit = input.limit.unwrap_or(DEFAULT_VISITS);
    if !(1..=MAX_VISITS).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_VISITS}")));
    }
    let minutes = input.realtime_minutes.unwrap_or(30);
    if minutes > MAX_MINUTES {
        return Err(invalid(format!(
            "realtimeMinutes must be 0 to {MAX_MINUTES}"
        )));
    }
    let when = match (&input.period, &input.date) {
        (None, None) => None,
        (period, date) => Some(When::new(*period, date.as_deref())?),
    };
    let visitor = input.visitor_id.as_deref().map(str::trim);
    if let Some(visitor) = visitor
        && !(visitor.len() == 16 && visitor.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(invalid(format!(
            "visitorId {visitor:?} is not a Matomo visitor id (16 hexadecimal characters)"
        )));
    }
    let segment = input
        .segment
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let actions = input.include_actions.unwrap_or(true);
    let site = client.site(input.site_id.as_ref())?;
    let mut base = params([("idSite", site.to_string())]);
    if let Some(segment) = segment {
        base.push(("segment".to_owned(), segment.to_owned()));
    }
    if let Some(visitor) = visitor {
        return profile(client, site, base, visitor, limit, actions);
    }
    let mut log = base.clone();
    log.push(("filter_limit".to_owned(), limit.to_string()));
    if let Some(when) = &when {
        log.extend(when.params());
    }
    if let Some(since) = input.min_timestamp {
        log.push(("minTimestamp".to_owned(), since.to_string()));
    }
    if !actions {
        log.push(("doNotFetchActions".to_owned(), "1".to_owned()));
    }
    let mut calls = vec![("Live.getLastVisitsDetails", log)];
    if minutes > 0 {
        let mut counters = base;
        counters.push(("lastMinutes".to_owned(), minutes.to_string()));
        calls.push(("Live.getCounters", counters));
    }
    let answers = client.bulk(&calls)?;
    let mut out = json!({ "siteId": site });
    if minutes > 0 {
        let mut counters = pick(
            value::list(&answers[1]).first().unwrap_or(&Value::Null),
            &[
                ("visits", "visits", Kind::Int),
                ("actions", "actions", Kind::Int),
                ("visitors", "visitors", Kind::Int),
                ("visitsConverted", "visitsConverted", Kind::Int),
            ],
        );
        counters["minutes"] = Value::from(minutes);
        out["realtime"] = counters;
    }
    let visits = visits(&answers[0], actions);
    out["count"] = Value::from(visits.len());
    out["visits"] = Value::Array(visits);
    structured(&out)
}

/// One visitor's profile and latest visits.
fn profile(
    client: &mut Client<'_, impl Transport>,
    site: u64,
    base: Params,
    visitor: &str,
    limit: u32,
    actions: bool,
) -> Result<ToolResponse, Failure> {
    let mut query = base;
    query.extend(params([
        ("visitorId", visitor.to_owned()),
        ("limitVisits", limit.to_string()),
    ]));
    let profile = client.call("Live.getVisitorProfile", &query)?;
    if !profile.is_object() {
        return Err(api_error(format!(
            "Matomo has no visitor {visitor} on site {site}"
        )));
    }
    let visits = visits(&profile["lastVisits"], actions);
    let mut summary = pick(
        &profile,
        &[
            ("visitorId", "visitorId", Kind::Text),
            ("userId", "userId", Kind::Text),
            ("totalVisits", "totalVisits", Kind::Int),
            ("totalVisitDuration", "totalVisitDurationSeconds", Kind::Int),
            ("totalActions", "totalActions", Kind::Int),
            ("totalPageViews", "totalPageviews", Kind::Int),
            ("totalSearches", "totalSearches", Kind::Int),
            ("totalEvents", "totalEvents", Kind::Int),
            ("totalGoalConversions", "totalGoalConversions", Kind::Int),
            (
                "totalEcommerceConversions",
                "totalEcommerceOrders",
                Kind::Int,
            ),
            (
                "totalEcommerceRevenue",
                "totalEcommerceRevenue",
                Kind::Float,
            ),
            ("totalAbandonedCarts", "totalAbandonedCarts", Kind::Int),
            ("firstVisit", "firstVisit", Kind::Raw),
            ("lastVisit", "lastVisit", Kind::Raw),
            ("hasMoreVisits", "hasMoreVisits", Kind::Flag),
        ],
    );
    summary["visits"] = Value::Array(visits);
    structured(&json!({ "siteId": site, "profile": summary }))
}

/// Visits as the log shows them, with their actions when asked.
fn visits(list: &Value, actions: bool) -> Vec<Value> {
    value::list(list)
        .iter()
        .map(|visit| {
            let mut out = pick(
                visit,
                &[
                    ("idVisit", "visitId", Kind::Int),
                    ("visitorId", "visitorId", Kind::Text),
                    ("userId", "userId", Kind::Text),
                    ("firstActionTimestamp", "startedAt", Kind::Int),
                    ("lastActionDateTime", "lastActionAt", Kind::Text),
                    ("visitDuration", "durationSeconds", Kind::Int),
                    ("actions", "actions", Kind::Int),
                    ("visitorType", "visitorType", Kind::Text),
                    ("visitCount", "visitCount", Kind::Int),
                    ("visitConverted", "converted", Kind::Flag),
                    ("visitEcommerceStatus", "ecommerceStatus", Kind::Text),
                    ("totalEcommerceRevenue", "ecommerceRevenue", Kind::Float),
                    ("referrerTypeName", "referrerType", Kind::Text),
                    ("referrerName", "referrerName", Kind::Text),
                    ("referrerKeyword", "referrerKeyword", Kind::Text),
                    ("referrerUrl", "referrerUrl", Kind::Text),
                    ("campaignName", "campaignName", Kind::Text),
                    ("campaignSource", "campaignSource", Kind::Text),
                    ("campaignMedium", "campaignMedium", Kind::Text),
                    ("country", "country", Kind::Text),
                    ("region", "region", Kind::Text),
                    ("city", "city", Kind::Text),
                    ("deviceType", "deviceType", Kind::Text),
                    ("operatingSystem", "operatingSystem", Kind::Text),
                    ("browser", "browser", Kind::Text),
                    ("languageCode", "language", Kind::Text),
                ],
            );
            if actions {
                out["actionDetails"] = Value::Array(
                    value::list(&visit["actionDetails"])
                        .iter()
                        .map(|action| {
                            pick(
                                action,
                                &[
                                    ("type", "type", Kind::Text),
                                    ("url", "url", Kind::Text),
                                    ("pageTitle", "title", Kind::Text),
                                    ("timestamp", "timestamp", Kind::Int),
                                    ("timeSpent", "timeSpentSeconds", Kind::Int),
                                    ("siteSearchKeyword", "searchKeyword", Kind::Text),
                                    ("eventCategory", "eventCategory", Kind::Text),
                                    ("eventAction", "eventAction", Kind::Text),
                                    ("eventName", "eventName", Kind::Text),
                                    ("eventValue", "eventValue", Kind::Float),
                                    ("goalName", "goalName", Kind::Text),
                                    ("orderId", "orderId", Kind::Text),
                                    ("revenue", "revenue", Kind::Float),
                                    ("itemDetails", "items", Kind::Raw),
                                ],
                            )
                        })
                        .collect(),
                );
            }
            out
        })
        .collect()
}
