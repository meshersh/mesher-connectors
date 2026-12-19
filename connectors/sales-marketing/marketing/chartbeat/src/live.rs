// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The Real-Time API: who is on the site now (quickstats, referrers,
//! locations) and the pages they read.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::{Api, Client, Query, bounded, compact, counts, joined, optional};

/// `getLiveOverview`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Overview {
    host: Option<String>,
    path: Option<String>,
    section: Option<String>,
    sections: Option<Vec<Part>>,
    limit: Option<u32>,
}

/// A part of the live overview, one request each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Part {
    Overview,
    Referrers,
    Geo,
}

/// The location kinds `top_geo` counts, and their names in the answer.
const PLACES: [(&str, &str); 4] = [
    ("countries", "countries"),
    ("regions", "regions"),
    ("cities", "cities"),
    ("metro_codes", "metroCodes"),
];

/// Who is on the site now: the parts asked for, in a fixed order.
///
/// # Errors
///
/// [`Failure::Connector`] for input Chartbeat would refuse, and as
/// [`Client::get`].
pub(crate) fn overview<T: Transport>(
    client: &mut Client<'_, T>,
    input: &Overview,
) -> Result<ToolResponse, Failure> {
    let host = client.host(input.host.as_deref())?;
    let limit = bounded("limit", input.limit, 10, 1, 100)?.to_string();
    let path = optional("path", input.path.as_deref())?;
    let section = optional("section", input.section.as_deref())?;
    let parts = input
        .sections
        .clone()
        .unwrap_or_else(|| vec![Part::Overview, Part::Referrers, Part::Geo]);
    if parts.is_empty() {
        return Err(crate::invalid(
            "sections is empty: leave it out for every part",
        ));
    }
    let mut out = Map::new();
    out.insert("host".to_owned(), Value::String(host.clone()));
    for part in [Part::Overview, Part::Referrers, Part::Geo] {
        if !parts.contains(&part) {
            continue;
        }
        let mut query: Query = vec![("host", host.clone())];
        match part {
            Part::Overview => {
                query.extend(path.clone().map(|path| ("path", path)));
                query.extend(section.clone().map(|section| ("section", section)));
                query.extend([
                    ("all_platforms", "1".to_owned()),
                    ("loyalty", "1".to_owned()),
                ]);
                let body = client.get(Api::Main, "live/quickstats/v4/", &query, &[])?;
                let stats = body.pointer("/data/stats").cloned().unwrap_or(body);
                out.insert("overview".to_owned(), compact(stats));
            }
            Part::Referrers => {
                query.extend(path.clone().map(|path| ("path", path)));
                query.push(("limit", limit.clone()));
                let body = client.get(Api::Main, "live/referrers/v3/", &query, &[])?;
                out.insert(
                    "referrers".to_owned(),
                    Value::Array(counts(&body["referrers"], "referrer")),
                );
            }
            Part::Geo => {
                query.push(("limit", limit.clone()));
                let body = client.get(Api::Main, "live/top_geo/v1/", &query, &[])?;
                let geo = PLACES
                    .iter()
                    .map(|(from, to)| {
                        (
                            (*to).to_owned(),
                            Value::Array(counts(&body["geo"][*from], "name")),
                        )
                    })
                    .collect();
                out.insert("geo".to_owned(), Value::Object(geo));
            }
        }
    }
    structured(&Value::Object(out))
}

/// `getLiveTopPages`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TopPages {
    host: Option<String>,
    limit: Option<u32>,
    sort_by: Option<SortBy>,
    sections: Option<Vec<String>>,
    authors: Option<Vec<String>>,
    min_concurrents: Option<u32>,
    recirculation: Option<bool>,
}

/// What ranks the top pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SortBy {
    Concurrents,
    EngagedTime,
    New,
    Returning,
    Social,
    Links,
    Internal,
    Direct,
    Search,
}

impl SortBy {
    /// The `sort_by` Chartbeat takes; none for its default, concurrents.
    fn param(self) -> Option<&'static str> {
        match self {
            Self::Concurrents => None,
            Self::EngagedTime => Some("engaged_time"),
            Self::New => Some("new"),
            Self::Returning => Some("returning"),
            Self::Social => Some("social"),
            Self::Links => Some("links"),
            Self::Internal => Some("internal"),
            Self::Direct => Some("direct"),
            Self::Search => Some("search"),
        }
    }
}

/// The pages with the most readers now, each with its concurrents and
/// its histograms cut to their summaries.
///
/// # Errors
///
/// [`Failure::Connector`] for input Chartbeat would refuse, and as
/// [`Client::get`].
pub(crate) fn top_pages<T: Transport>(
    client: &mut Client<'_, T>,
    input: &TopPages,
) -> Result<ToolResponse, Failure> {
    let host = client.host(input.host.as_deref())?;
    let limit = bounded("limit", input.limit, 10, 1, 500)?;
    let mut query: Query = vec![("host", host.clone()), ("limit", limit.to_string())];
    if let Some(sections) = &input.sections {
        query.push(("section", joined("sections", sections)?));
    }
    if let Some(authors) = &input.authors {
        query.push(("author", joined("authors", authors)?));
    }
    if let Some(least) = input.min_concurrents {
        query.push((
            "exclude_people",
            bounded("minConcurrents", Some(least), 1, 1, u32::MAX)?.to_string(),
        ));
    }
    query.extend(
        input
            .sort_by
            .and_then(SortBy::param)
            .map(|sort| ("sort_by", sort.to_owned())),
    );
    if input.recirculation == Some(true) {
        query.push(("now_on", "1".to_owned()));
    }
    query.extend([
        ("all_platforms", "1".to_owned()),
        ("loyalty", "1".to_owned()),
        ("types", "1".to_owned()),
    ]);
    let body = client.get(Api::Main, "live/toppages/v3/", &query, &[])?;
    let pages = body["pages"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(page)
        .collect();
    let mut out = Map::new();
    out.insert("host".to_owned(), Value::String(host));
    out.insert("pages".to_owned(), Value::Array(pages));
    structured(&Value::Object(out))
}

/// A top page with its histograms cut and its concurrents beside its stats.
fn page(value: Value) -> Value {
    let mut value = compact(value);
    if let Value::Object(map) = &mut value {
        let people = map
            .get("stats")
            .map_or(Value::Null, |stats| stats["people"].clone());
        map.insert("concurrents".to_owned(), people);
    }
    value
}
