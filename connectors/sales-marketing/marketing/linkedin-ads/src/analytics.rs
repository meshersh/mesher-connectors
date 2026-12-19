// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Ad analytics: `adAnalytics` with the analytics finder (one pivot) or
//! the statistics finder (up to three), names for campaign, group and
//! account pivots, and totals.

use std::fmt::Write as _;

use std::collections::{BTreeSet, HashMap};

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Number, Value, json};

use crate::accounts::{account_id, account_info};
use crate::{Ctx, Id, Kind, civil, elements, ids_of, invalid, names, restli};

/// What a report shows unless the agent picks.
const DEFAULT_METRICS: [&str; 7] = [
    "impressions",
    "clicks",
    "costInLocalCurrency",
    "landingPageClicks",
    "totalEngagements",
    "externalWebsiteConversions",
    "oneClickLeads",
];

/// The most metrics a report asks for: `LinkedIn` takes 20 fields, and
/// `dateRange` and `pivotValues` are two of them.
const MAX_METRICS: usize = 18;

/// The most ids one name lookup sends.
const NAME_CHUNK: usize = 100;

/// Metrics that add up across rows.
const ADDITIVE: [&str; 33] = [
    "impressions",
    "clicks",
    "costInLocalCurrency",
    "costInUsd",
    "landingPageClicks",
    "totalEngagements",
    "externalWebsiteConversions",
    "externalWebsitePostClickConversions",
    "externalWebsitePostViewConversions",
    "conversionValueInLocalCurrency",
    "oneClickLeads",
    "oneClickLeadFormOpens",
    "qualifiedLeads",
    "likes",
    "comments",
    "shares",
    "follows",
    "reactions",
    "companyPageClicks",
    "otherEngagements",
    "videoViews",
    "videoStarts",
    "videoCompletions",
    "videoFirstQuartileCompletions",
    "videoMidpointCompletions",
    "videoThirdQuartileCompletions",
    "sends",
    "opens",
    "actionClicks",
    "adUnitClicks",
    "textUrlClicks",
    "jobApplications",
    "registrations",
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ReportInput {
    account_id: Option<Id>,
    start: String,
    end: Option<String>,
    #[serde(default)]
    pivots: Vec<String>,
    time_granularity: Option<String>,
    #[serde(default)]
    metrics: Vec<String>,
    #[serde(default)]
    campaign_ids: Vec<Id>,
    #[serde(default)]
    campaign_group_ids: Vec<Id>,
}

/// A `YYYY-MM-DD` day as year, month and day; else an error naming `field`.
fn day(text: &str, field: &str) -> Result<(i64, i64, i64), Failure> {
    let text = text.trim();
    let wrong = || invalid(format!("{field} {text:?}: use a day such as 2027-01-31"));
    match parse_time(text) {
        Some(seconds) if text.len() == 10 => Ok(civil(seconds.div_euclid(86_400))),
        _ => Err(wrong()),
    }
}

fn day_text((year, month, day): (i64, i64, i64)) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

/// The pivots, checked: 1 to 3, a MEMBER_ one alone.
fn pivots(given: &[String]) -> Result<Vec<String>, Failure> {
    let pivots: Vec<String> = if given.is_empty() {
        vec!["CAMPAIGN".into()]
    } else {
        given
            .iter()
            .map(|pivot| pivot.trim().to_ascii_uppercase())
            .collect()
    };
    if pivots.len() > 3 {
        return Err(invalid("pivots: at most 3"));
    }
    if pivots.iter().any(|pivot| {
        pivot.is_empty()
            || !pivot
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    }) {
        return Err(invalid(
            "pivots: use values such as CAMPAIGN, CREATIVE or MEMBER_SENIORITY",
        ));
    }
    if pivots.len() > 1 && pivots.iter().any(|pivot| pivot.starts_with("MEMBER_")) {
        return Err(invalid("pivots: a MEMBER_ pivot goes alone"));
    }
    Ok(pivots)
}

/// The metrics, checked.
fn metrics(given: &[String]) -> Result<Vec<String>, Failure> {
    let metrics: Vec<String> = if given.is_empty() {
        DEFAULT_METRICS
            .iter()
            .map(|metric| (*metric).to_owned())
            .collect()
    } else {
        given
            .iter()
            .map(|metric| metric.trim().to_owned())
            .collect()
    };
    if metrics.len() > MAX_METRICS {
        return Err(invalid(format!("metrics: at most {MAX_METRICS}")));
    }
    if metrics
        .iter()
        .any(|metric| metric.is_empty() || !metric.bytes().all(|b| b.is_ascii_alphanumeric()))
    {
        return Err(invalid(
            "metrics: use metric names such as impressions or costInLocalCurrency",
        ));
    }
    Ok(metrics)
}

/// `getAdAnalytics`.
pub(crate) fn get_ad_analytics(
    ctx: &mut Ctx<impl Transport>,
    input: &ReportInput,
) -> Result<ToolResponse, Failure> {
    let start = day(&input.start, "start")?;
    let end = input
        .end
        .as_deref()
        .map(|end| day(end, "end"))
        .transpose()?;
    if end.is_some_and(|end| end < start) {
        return Err(invalid("end must not be before start"));
    }
    let pivots = pivots(&input.pivots)?;
    let metrics = metrics(&input.metrics)?;
    let granularity = input.time_granularity.as_deref().unwrap_or("ALL");
    if !["ALL", "DAILY", "MONTHLY", "YEARLY"].contains(&granularity) {
        return Err(invalid(
            "timeGranularity: use ALL, DAILY, MONTHLY or YEARLY",
        ));
    }
    let campaigns = ids_of(&input.campaign_ids, Kind::Campaign, "campaignIds")?;
    let groups = ids_of(&input.campaign_group_ids, Kind::Group, "campaignGroupIds")?;
    let account = account_id(ctx, input.account_id.as_ref())?;
    let info = account_info(ctx, &account)?;

    let finder = if pivots.len() == 1 {
        format!("q=analytics&pivot={}", pivots[0])
    } else {
        format!("q=statistics&pivots=List({})", pivots.join(","))
    };
    let mut range = format!("(start:{}", restli::date(start));
    if let Some(end) = end {
        let _ = write!(range, ",end:{}", restli::date(end));
    }
    range.push(')');
    let mut fields = metrics.clone();
    fields.extend(["dateRange".to_owned(), "pivotValues".to_owned()]);
    let facet = if !campaigns.is_empty() {
        format!("campaigns={}", urn_list(Kind::Campaign, &campaigns))
    } else if !groups.is_empty() {
        format!("campaignGroups={}", urn_list(Kind::Group, &groups))
    } else {
        format!(
            "accounts={}",
            urn_list(Kind::Account, std::slice::from_ref(&account))
        )
    };
    let answer = ctx.get(&format!(
        "adAnalytics?{finder}&timeGranularity={granularity}&dateRange={range}&{facet}&fields={}",
        fields.join(",")
    ))?;
    let items = elements(&answer);

    let names = lookup_names(ctx, &account, info.name.as_deref(), &pivots, &items)?;
    let rows: Vec<Value> = items
        .iter()
        .map(|item| row(item, &metrics, names.as_ref()))
        .collect();
    let mut out = Map::new();
    out.insert("accountId".into(), account.into());
    out.insert("currency".into(), info.currency.into());
    out.insert("start".into(), day_text(start).into());
    if let Some(end) = end {
        out.insert("end".into(), day_text(end).into());
    }
    out.insert("pivots".into(), json!(pivots));
    out.insert("count".into(), rows.len().into());
    out.insert("totals".into(), totals(&rows, &metrics));
    out.insert("rows".into(), rows.into());
    structured(&Value::Object(out))
}

fn urn_list(kind: Kind, ids: &[String]) -> String {
    let urns: Vec<String> = ids.iter().map(|id| kind.urn(id)).collect();
    restli::list(&urns)
}

/// Names of the campaigns, groups and account the rows' pivot values
/// name, when a pivot is one of those; `None` when none is.
fn lookup_names(
    ctx: &mut Ctx<impl Transport>,
    account: &str,
    account_name: Option<&str>,
    pivots: &[String],
    items: &[Value],
) -> Result<Option<HashMap<String, String>>, Failure> {
    let mut found = HashMap::new();
    let mut any = false;
    for (index, pivot) in pivots.iter().enumerate() {
        let (kind, resource) = match pivot.as_str() {
            "CAMPAIGN" => (Kind::Campaign, "adCampaigns"),
            "CAMPAIGN_GROUP" => (Kind::Group, "adCampaignGroups"),
            "ACCOUNT" => {
                any = true;
                if let Some(name) = account_name {
                    found.insert(Kind::Account.urn(account), name.to_owned());
                }
                continue;
            }
            _ => continue,
        };
        any = true;
        let urns: BTreeSet<String> = items
            .iter()
            .filter_map(|item| item["pivotValues"][index].as_str().map(str::to_owned))
            .collect();
        let urns: Vec<String> = urns.into_iter().collect();
        for chunk in urns.chunks(NAME_CHUNK) {
            let search = restli::search(&[("id", chunk.to_vec())], None).unwrap_or_default();
            let answer = ctx.get(&format!(
                "adAccounts/{account}/{resource}?q=search&search={search}&pageSize=1000"
            ))?;
            for (id, name) in names(&elements(&answer)) {
                found.insert(kind.urn(&id), name);
            }
        }
    }
    Ok(any.then_some(found))
}

/// One element as a row: its days, pivot values (with names) and metrics.
fn row(item: &Value, metrics: &[String], names: Option<&HashMap<String, String>>) -> Value {
    let mut out = Map::new();
    for key in ["start", "end"] {
        let date = &item["dateRange"][key];
        if let (Some(year), Some(month), Some(day)) = (
            date["year"].as_i64(),
            date["month"].as_i64(),
            date["day"].as_i64(),
        ) {
            out.insert(key.into(), day_text((year, month, day)).into());
        }
    }
    let values = item["pivotValues"].as_array().cloned().unwrap_or_default();
    if let Some(names) = names {
        let labels: Vec<Value> = values
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .and_then(|urn| names.get(urn))
                    .map_or(Value::Null, |name| Value::from(name.as_str()))
            })
            .collect();
        out.insert("names".into(), labels.into());
    }
    out.insert("pivotValues".into(), values.into());
    for metric in metrics {
        if let Some(value) = item.get(metric) {
            out.insert(metric.clone(), value.clone());
        }
    }
    Value::Object(out)
}

/// A metric's value as a number: `LinkedIn` sends money as strings.
fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

pub(crate) fn rounded(value: f64, places: i32) -> Value {
    let scale = 10f64.powi(places);
    let value = (value * scale).round() / scale;
    if value.fract() == 0.0 && value.abs() < 9e15 {
        #[expect(clippy::cast_possible_truncation, reason = "a whole number below 2^53")]
        let whole = value as i64;
        Value::from(whole)
    } else {
        Number::from_f64(value).map_or(Value::Null, Value::Number)
    }
}

/// The additive metrics summed over `rows`, with ctr, cpc and cpm.
fn totals(rows: &[Value], metrics: &[String]) -> Value {
    let mut sums: Vec<(&str, f64)> = Vec::new();
    for metric in metrics
        .iter()
        .filter(|metric| ADDITIVE.contains(&metric.as_str()))
    {
        let sum = rows
            .iter()
            .filter_map(|row| number(&row[metric.as_str()]))
            .sum();
        sums.push((metric, sum));
    }
    let get = |key: &str| {
        sums.iter()
            .find(|(name, _)| *name == key)
            .map(|(_, sum)| *sum)
    };
    let mut out = Map::new();
    for (metric, sum) in &sums {
        out.insert((*metric).to_owned(), rounded(*sum, 6));
    }
    let impressions = get("impressions").filter(|count| *count > 0.0);
    let clicks = get("clicks").filter(|count| *count > 0.0);
    let cost = get("costInLocalCurrency");
    if let (Some(clicks), Some(impressions)) = (get("clicks"), impressions) {
        out.insert("ctr".into(), rounded(clicks / impressions, 6));
    }
    if let (Some(cost), Some(clicks)) = (cost, clicks) {
        out.insert("cpc".into(), rounded(cost / clicks, 4));
    }
    if let (Some(cost), Some(impressions)) = (cost, impressions) {
        out.insert("cpm".into(), rounded(cost / impressions * 1000.0, 4));
    }
    Value::Object(out)
}
