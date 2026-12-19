// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Store presence: category ranks and top charts (`/ranks`), keyword ranks
//! (`/aso`) and featured placements (`/featured`).

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    CATEGORY_FIELDS, Client, Query, api_error, bounded, choices, countries, country, day_number,
    entries, invalid, joined, list, pick, product, push, upstream,
};
use mesher_connectors_kit::time::format_day;

/// The most products one ranks report covers.
const MAX_RANK_PRODUCTS: usize = 20;

/// How often ranks are sampled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Sampling {
    Daily,
    Hourly,
}

impl Sampling {
    /// Its name, in the tool and in Appfigures.
    fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Hourly => "hourly",
        }
    }
}

/// The time zone rank times are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TimeZone {
    User,
    Utc,
    Est,
}

impl TimeZone {
    /// Its name, in the tool and in Appfigures.
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Utc => "utc",
            Self::Est => "est",
        }
    }
}

/// `getRanks`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetRanksInput {
    products: Vec<u64>,
    countries: Option<Vec<String>>,
    start: Option<String>,
    end: Option<String>,
    granularity: Option<Sampling>,
    top: Option<u32>,
    time_zone: Option<TimeZone>,
}

/// The `start` and `end` days asked for, `end` defaulting to today and
/// `start` to `days - 1` days before it.
///
/// # Errors
///
/// [`Failure::Connector`] for a day that is not one, or `start` after
/// `end`.
fn period(
    start: Option<&str>,
    end: Option<&str>,
    days: i64,
    today: i64,
) -> Result<(i64, i64), Failure> {
    let end = end.map_or(Ok(today), |end| day_number("end", end, today))?;
    let start = start.map_or(Ok(end - (days - 1)), |start| {
        day_number("start", start, today)
    })?;
    if start > end {
        return Err(invalid(format!(
            "start {} is after end {}",
            format_day(start),
            format_day(end)
        )));
    }
    Ok((start, end))
}

/// Where apps stood in their store categories each day (or hour) of a
/// period, by country: one series per app, country and category chart.
pub(crate) fn get_ranks(
    client: &mut Client<'_, impl Transport>,
    input: &GetRanksInput,
    today: i64,
) -> Result<ToolResponse, Failure> {
    if input.products.is_empty() || input.products.len() > MAX_RANK_PRODUCTS {
        return Err(invalid(format!(
            "products takes 1 to {MAX_RANK_PRODUCTS} product ids"
        )));
    }
    let (start, end) = period(input.start.as_deref(), input.end.as_deref(), 7, today)?;
    let sampling = input.granularity.unwrap_or(Sampling::Daily);
    let mut query = Query::new();
    let codes = input
        .countries
        .as_deref()
        .filter(|codes| !codes.is_empty())
        .map_or_else(|| Ok("US".to_owned()), |codes| countries(codes, ","))?;
    push(&mut query, "countries", codes);
    push(
        &mut query,
        "filter",
        bounded("top", input.top, 400, 1, 1000)?.to_string(),
    );
    if let Some(zone) = input.time_zone {
        push(&mut query, "tz", zone.as_str());
    }
    let path = format!(
        "ranks/{}/{}/{}/{}",
        joined(&input.products, ";"),
        sampling.as_str(),
        format_day(start),
        format_day(end)
    );
    let ranks = client.get(&path, &query)?;
    let series = list(&ranks["data"]).iter().map(series).collect::<Vec<_>>();
    structured(&json!({
        "start": format_day(start),
        "end": format_day(end),
        "granularity": sampling.as_str(),
        "dates": ranks["dates"].as_array().cloned().unwrap_or_default(),
        "count": series.len(),
        "series": series,
    }))
}

/// One app's ranks in one country and category: its latest known position
/// and change, its best, and every position and change in date order.
fn series(item: &Value) -> Value {
    let mut out = pick(item, &[("product_id", "productId"), ("country", "country")]);
    out.insert(
        "category".to_owned(),
        Value::Object(pick(&item["category"], &CATEGORY_FIELDS)),
    );
    let positions = item["positions"].as_array().cloned().unwrap_or_default();
    let deltas = item["deltas"].as_array().cloned().unwrap_or_default();
    let latest = positions.iter().rposition(|position| !position.is_null());
    if let Some(at) = latest {
        out.insert("position".to_owned(), positions[at].clone());
        out.insert(
            "delta".to_owned(),
            deltas.get(at).cloned().unwrap_or_default(),
        );
    }
    if let Some(best) = positions.iter().filter_map(Value::as_u64).min() {
        out.insert("best".to_owned(), best.into());
    }
    out.insert("positions".to_owned(), positions.into());
    out.insert("deltas".to_owned(), deltas.into());
    Value::Object(out)
}

/// A category as `getTopCharts` takes it: its id, or its name.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum CategoryRef {
    Id(u64),
    Name(String),
}

/// A chart within a category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Chart {
    Free,
    Paid,
    TopGrossing,
}

impl Chart {
    /// Appfigures' name for it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Paid => "paid",
            Self::TopGrossing => "topgrossing",
        }
    }
}

/// `getTopCharts`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetTopChartsInput {
    country: String,
    category: CategoryRef,
    chart: Option<Chart>,
    store: Option<String>,
    device: Option<String>,
    hour: Option<String>,
    count: Option<u32>,
    offset: Option<u32>,
}

/// The apps at the top of a store's category chart in a country, now or
/// at an hour of the last day. A category named by name (`Games`,
/// `Games/Puzzle`, `Productivity`) is looked up first, narrowed by `store`
/// and `device`.
pub(crate) fn get_top_charts(
    client: &mut Client<'_, impl Transport>,
    input: &GetTopChartsInput,
) -> Result<ToolResponse, Failure> {
    let country = country(&input.country)?;
    let chart = input.chart.unwrap_or(Chart::Free);
    let time = match &input.hour {
        None => "current".to_owned(),
        Some(hour) => hour_of(hour)?,
    };
    let count = bounded("count", input.count, 100, 1, 1000)?;
    let offset = bounded("offset", input.offset, 0, 0, 999)?;
    let category = match &input.category {
        CategoryRef::Id(id) => *id,
        CategoryRef::Name(name) => match name.trim().parse::<u64>() {
            Ok(id) => id,
            Err(_) => category_id(
                client,
                name,
                input.store.as_deref(),
                input.device.as_deref(),
            )?,
        },
    };
    let mut query = Query::new();
    push(&mut query, "count", count.to_string());
    push(&mut query, "start", offset.to_string());
    let path = format!(
        "ranks/snapshots/{time}/{country}/{category}/{}",
        chart.as_str()
    );
    let snapshot = client.get(&path, &query)?;
    let first = snapshot["page_start"].as_u64().unwrap_or(u64::from(offset));
    let apps = list(&snapshot["entries"])
        .iter()
        .zip(first + 1..)
        .map(|(entry, rank)| {
            let mut out = Map::new();
            out.insert("rank".to_owned(), rank.into());
            out.extend(product(entry));
            Value::Object(out)
        })
        .collect::<Vec<_>>();
    let mut out = pick(
        &snapshot,
        &[
            ("country", "country"),
            ("timestamp", "timestamp"),
            ("total_count", "total"),
        ],
    );
    out.insert(
        "category".to_owned(),
        Value::Object(pick(&snapshot["category"], &CATEGORY_FIELDS)),
    );
    out.insert("chart".to_owned(), chart.as_str().into());
    out.insert("count".to_owned(), apps.len().into());
    out.insert("apps".to_owned(), apps.into());
    structured(&Value::Object(out))
}

/// `hour` as Appfigures' snapshot time, `YYYY-MM-DDTHH`.
///
/// # Errors
///
/// [`Failure::Connector`] for anything else.
fn hour_of(hour: &str) -> Result<String, Failure> {
    let hour = hour.trim();
    let valid = hour.len() == 13
        && hour.as_bytes()[10] == b'T'
        && mesher_connectors_kit::time::parse_time(&format!("{hour}:00")).is_some();
    if valid {
        Ok(hour.to_owned())
    } else {
        Err(invalid(format!(
            "hour {hour:?} is not an hour such as 2026-12-18T14 (within the last 24 hours)"
        )))
    }
}

/// The id of the one category named `name` (its full name, `Games/Puzzle`,
/// or its last part), of `store` and `device` when given.
///
/// # Errors
///
/// [`Failure::Api`] when no category or several match, listing choices.
fn category_id(
    client: &mut Client<'_, impl Transport>,
    name: &str,
    store: Option<&str>,
    device: Option<&str>,
) -> Result<u64, Failure> {
    let wanted = name.trim().to_lowercase();
    let all = client.get("data/categories", &Query::new())?;
    let all = entries(&all);
    let fits = |category: &&Value| {
        let field = |key: &str| category[key].as_str().unwrap_or_default().to_lowercase();
        store.is_none_or(|store| field("store") == store.trim().to_lowercase())
            && device.is_none_or(|device| field("device") == device.trim().to_lowercase())
    };
    let named = |category: &&Value| {
        let full = category["name"].as_str().unwrap_or_default().to_lowercase();
        full == wanted || full.rsplit('/').next() == Some(wanted.as_str())
    };
    let found = all.iter().filter(fits).filter(named).collect::<Vec<_>>();
    let label = |category: &&Value| {
        format!(
            "{} ({} {} {})",
            category["id"],
            category["store"].as_str().unwrap_or_default(),
            category["device"].as_str().unwrap_or_default(),
            category["name"].as_str().unwrap_or_default()
        )
    };
    match found.as_slice() {
        [one] => one["id"]
            .as_u64()
            .ok_or_else(|| upstream("a category without an id")),
        [] => {
            let near = all
                .iter()
                .filter(fits)
                .filter(|category| {
                    category["name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_lowercase()
                        .contains(&wanted)
                })
                .map(|category| label(&category))
                .collect::<Vec<_>>();
            let hint = if near.is_empty() {
                String::new()
            } else {
                format!(": did you mean {}", choices(&near))
            };
            Err(api_error(format!(
                "no store category is named {name:?}{hint}"
            )))
        }
        several => {
            let labels = several.iter().map(label).collect::<Vec<_>>();
            Err(api_error(format!(
                "several categories are named {name:?}: give category as an id, or narrow by \
                 store and device: {}",
                choices(&labels)
            )))
        }
    }
}

/// The device keyword ranks are read on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Device {
    Handheld,
    Tablet,
}

impl Device {
    /// Appfigures' name for it.
    fn as_str(self) -> &'static str {
        match self {
            Self::Handheld => "handheld",
            Self::Tablet => "tablet",
        }
    }
}

/// `getKeywordRanks`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetKeywordRanksInput {
    product_id: u64,
    country: String,
    device: Option<Device>,
    start: Option<String>,
    end: Option<String>,
    granularity: Option<Sampling>,
    page: Option<u32>,
    count: Option<u32>,
}

/// Where an app ranks in store search for each keyword the account tracks,
/// in one country: position, change, popularity and competitiveness, with
/// a summary of the page.
pub(crate) fn get_keyword_ranks(
    client: &mut Client<'_, impl Transport>,
    input: &GetKeywordRanksInput,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let country = country(&input.country)?;
    let sampling = input.granularity.unwrap_or(Sampling::Daily);
    let (start, end) = period(input.start.as_deref(), input.end.as_deref(), 7, today)?;
    let limit = match sampling {
        Sampling::Daily => 31,
        Sampling::Hourly => 14,
    };
    if end - start >= limit {
        return Err(invalid(format!(
            "{} keyword ranks cover less than {limit} days: narrow start and end",
            sampling.as_str()
        )));
    }
    let page = bounded("page", input.page, 1, 1, 1000)?;
    let count = bounded("count", input.count, 100, 1, 500)?;
    let mut query = Query::new();
    push(&mut query, "group_by", "keyword");
    push(&mut query, "products", input.product_id.to_string());
    push(&mut query, "countries", country.clone());
    push(&mut query, "start_date", format_day(start));
    push(&mut query, "end_date", format_day(end));
    push(&mut query, "granularity", sampling.as_str());
    push(&mut query, "normalize", "true");
    if let Some(device) = input.device {
        push(&mut query, "device", device.as_str());
    }
    push(&mut query, "page", page.to_string());
    push(&mut query, "count", count.to_string());
    let ranks = client.get("aso", &query)?;
    let keywords = list(&ranks["results"])
        .iter()
        .map(|keyword| {
            Value::Object(pick(
                keyword,
                &[
                    ("keyword_id", "keywordId"),
                    ("keyword_term", "keyword"),
                    ("position", "position"),
                    ("delta", "delta"),
                    ("starting_position", "startingPosition"),
                    ("last_change", "lastChange"),
                    ("popularity", "popularity"),
                    ("competitiveness", "competitiveness"),
                    ("num_apps", "appsRanking"),
                ],
            ))
        })
        .collect::<Vec<_>>();
    let mut out = pick(
        &ranks["metadata"]["resultset"],
        &[("total_count", "total"), ("total_pages", "pages")],
    );
    out.insert("productId".to_owned(), input.product_id.into());
    out.insert("country".to_owned(), country.into());
    out.insert("start".to_owned(), format_day(start).into());
    out.insert("end".to_owned(), format_day(end).into());
    out.insert("page".to_owned(), page.into());
    out.insert("summary".to_owned(), summary(&keywords));
    out.insert("count".to_owned(), keywords.len().into());
    out.insert("keywords".to_owned(), keywords.into());
    structured(&Value::Object(out))
}

/// How the keywords on a page rank: how many rank at all, in the top 5,
/// 25 and 100, their average position, and how many moved up or down.
fn summary(keywords: &[Value]) -> Value {
    let positions = keywords
        .iter()
        .filter_map(|keyword| keyword["position"].as_u64())
        .collect::<Vec<_>>();
    let within = |top: u64| {
        positions
            .iter()
            .filter(|position| **position <= top)
            .count()
    };
    let moved = |up: bool| {
        keywords
            .iter()
            .filter_map(|keyword| keyword["delta"].as_i64())
            .filter(|delta| if up { *delta > 0 } else { *delta < 0 })
            .count()
    };
    let average = if positions.is_empty() {
        Value::Null
    } else {
        #[expect(
            clippy::cast_precision_loss,
            reason = "positions are at most a few hundred"
        )]
        let average = positions.iter().sum::<u64>() as f64 / positions.len() as f64;
        json!((average * 10.0).round() / 10.0)
    };
    json!({
        "ranked": positions.len(),
        "unranked": keywords.len() - positions.len(),
        "top5": within(5),
        "top25": within(25),
        "top100": within(100),
        "averagePosition": average,
        "movedUp": moved(true),
        "movedDown": moved(false),
    })
}

/// `getFeatured`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetFeaturedInput {
    product_id: Option<u64>,
    products: Option<Vec<u64>>,
    countries: Option<Vec<String>>,
    start: Option<String>,
    end: Option<String>,
}

/// Where apps were featured in the stores over a period: for one app every
/// placement (country, page, positions); else a summary per app (countries
/// and paths) for the apps named or all of the account's.
pub(crate) fn get_featured(
    client: &mut Client<'_, impl Transport>,
    input: &GetFeaturedInput,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let (start, end) = period(input.start.as_deref(), input.end.as_deref(), 30, today)?;
    let (start, end) = (format_day(start), format_day(end));
    if let Some(id) = input.product_id {
        if input.products.is_some() {
            return Err(invalid(
                "give productId for one app's placements, or products for a summary",
            ));
        }
        let mut query = Query::new();
        if let Some(codes) = input.countries.as_deref().filter(|codes| !codes.is_empty()) {
            push(&mut query, "countries", countries(codes, ",")?);
        }
        let full = client.get(&format!("featured/full/{id}/{start}/{end}"), &query)?;
        let placements = match &full {
            Value::Object(map) => map
                .iter()
                .filter(|(_, item)| item.is_object())
                .map(|(key, item)| placement(key, item))
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        return structured(&json!({
            "view": "placements",
            "productId": id,
            "start": start,
            "end": end,
            "count": placements.len(),
            "placements": placements,
        }));
    }
    if input.countries.is_some() {
        return Err(invalid("countries goes with productId"));
    }
    let mut query = Query::new();
    if let Some(products) = input.products.as_deref().filter(|ids| !ids.is_empty()) {
        push(&mut query, "products", joined(products, ";"));
    }
    let summary = client.get(&format!("featured/summary/{start}/{end}"), &query)?;
    let products = entries(&summary)
        .iter()
        .map(|item| {
            Value::Object(pick(
                item,
                &[
                    ("product_id", "productId"),
                    ("start", "start"),
                    ("end", "end"),
                    ("countries", "countries"),
                    ("paths", "paths"),
                ],
            ))
        })
        .collect::<Vec<_>>();
    structured(&json!({
        "view": "summary",
        "start": start,
        "end": end,
        "count": products.len(),
        "products": products,
    }))
}

/// One featured placement: where it was seen, when, and how high.
fn placement(key: &str, item: &Value) -> Value {
    let mut out = Map::new();
    out.insert("featuredCategoryId".to_owned(), key.into());
    out.extend(pick(
        item,
        &[
            ("country", "country"),
            ("viewed_from", "viewedFrom"),
            ("crumbs", "path"),
            ("start_date", "start"),
            ("end_date", "end"),
            ("highest_position", "highestPosition"),
            ("lowest_position", "lowestPosition"),
            ("positions", "positions"),
        ],
    ));
    out.insert(
        "category".to_owned(),
        Value::Object(pick(&item["base_category"], &CATEGORY_FIELDS)),
    );
    Value::Object(out)
}
