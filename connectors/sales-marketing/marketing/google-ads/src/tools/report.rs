// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `performanceReport`: impressions, clicks, cost and conversions by
//! account, campaign, ad group, ad, keyword or search term, without
//! writing GAQL. Money comes in currency units, not micros.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{count, date, ids, invalid, number, units};
use crate::Api;
use crate::wire::{self, SearchSettings};

/// The rows a report returns unless it says.
const DEFAULT_LIMIT: usize = 100;

/// The most rows a report may return: one page.
const MAX_LIMIT: usize = 10_000;

/// The date ranges GAQL names.
const PRESETS: [&str; 12] = [
    "TODAY",
    "YESTERDAY",
    "LAST_7_DAYS",
    "LAST_14_DAYS",
    "LAST_30_DAYS",
    "LAST_BUSINESS_WEEK",
    "LAST_WEEK_MON_SUN",
    "LAST_WEEK_SUN_SAT",
    "THIS_WEEK_MON_TODAY",
    "THIS_WEEK_SUN_TODAY",
    "THIS_MONTH",
    "LAST_MONTH",
];

/// What a report is broken down by.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Account,
    #[default]
    Campaign,
    AdGroup,
    Ad,
    Keyword,
    SearchTerm,
}

/// A status a report can be filtered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Status {
    Enabled,
    Paused,
    Removed,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "ENABLED",
            Self::Paused => "PAUSED",
            Self::Removed => "REMOVED",
        }
    }
}

/// The metric rows are sorted by, highest first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OrderBy {
    #[default]
    Cost,
    Clicks,
    Impressions,
    Conversions,
    ConversionsValue,
}

impl OrderBy {
    fn field(self) -> &'static str {
        match self {
            Self::Cost => "metrics.cost_micros",
            Self::Clicks => "metrics.clicks",
            Self::Impressions => "metrics.impressions",
            Self::Conversions => "metrics.conversions",
            Self::ConversionsValue => "metrics.conversions_value",
        }
    }
}

/// `performanceReport`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Report {
    customer_id: Option<String>,
    login_customer_id: Option<String>,
    #[serde(default)]
    level: Level,
    date_range: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    #[serde(default)]
    campaign_ids: Vec<String>,
    #[serde(default)]
    ad_group_ids: Vec<String>,
    #[serde(default)]
    status: Vec<Status>,
    #[serde(default)]
    segment_by_date: bool,
    #[serde(default)]
    order_by: OrderBy,
    limit: Option<usize>,
}

/// How a metric reads.
#[derive(Debug, Clone, Copy)]
enum Kind {
    /// An int64 count.
    Count,
    /// A ratio or a count of conversions, as the API gives it.
    Plain,
    /// Micros, given in currency units.
    Money,
}

/// The metrics every report has: GAQL field, answer field, kind.
const METRICS: [(&str, &str, Kind); 8] = [
    ("metrics.impressions", "impressions", Kind::Count),
    ("metrics.clicks", "clicks", Kind::Count),
    ("metrics.ctr", "ctr", Kind::Plain),
    ("metrics.average_cpc", "averageCpc", Kind::Money),
    ("metrics.cost_micros", "cost", Kind::Money),
    ("metrics.conversions", "conversions", Kind::Plain),
    ("metrics.conversions_value", "conversionsValue", Kind::Plain),
    (
        "metrics.cost_per_conversion",
        "costPerConversion",
        Kind::Money,
    ),
];

const CAMPAIGN: [(&str, &str); 2] = [
    ("campaign.id", "campaignId"),
    ("campaign.name", "campaignName"),
];
const AD_GROUP: [(&str, &str); 2] = [
    ("ad_group.id", "adGroupId"),
    ("ad_group.name", "adGroupName"),
];

/// What a level reads: its resource, its fields (GAQL field, answer
/// field) and the status field `status` filters.
struct Spec {
    from: &'static str,
    fields: Vec<(&'static str, &'static str)>,
    status: Option<&'static str>,
}

impl Level {
    fn spec(self) -> Spec {
        let parents = |own: &[(&'static str, &'static str)]| {
            CAMPAIGN
                .iter()
                .chain(AD_GROUP.iter())
                .chain(own)
                .copied()
                .collect()
        };
        match self {
            Self::Account => Spec {
                from: "customer",
                fields: vec![
                    ("customer.id", "customerId"),
                    ("customer.descriptive_name", "customerName"),
                ],
                status: None,
            },
            Self::Campaign => Spec {
                from: "campaign",
                fields: CAMPAIGN
                    .iter()
                    .copied()
                    .chain([
                        ("campaign.status", "campaignStatus"),
                        ("campaign.advertising_channel_type", "channelType"),
                    ])
                    .collect(),
                status: Some("campaign.status"),
            },
            Self::AdGroup => Spec {
                from: "ad_group",
                fields: parents(&[("ad_group.status", "adGroupStatus")]),
                status: Some("ad_group.status"),
            },
            Self::Ad => Spec {
                from: "ad_group_ad",
                fields: parents(&[
                    ("ad_group_ad.ad.id", "adId"),
                    ("ad_group_ad.ad.type", "adType"),
                    ("ad_group_ad.status", "adStatus"),
                    ("ad_group_ad.ad.final_urls", "finalUrls"),
                ]),
                status: Some("ad_group_ad.status"),
            },
            Self::Keyword => Spec {
                from: "keyword_view",
                fields: parents(&[
                    ("ad_group_criterion.criterion_id", "criterionId"),
                    ("ad_group_criterion.keyword.text", "keyword"),
                    ("ad_group_criterion.keyword.match_type", "matchType"),
                    ("ad_group_criterion.status", "keywordStatus"),
                ]),
                status: Some("ad_group_criterion.status"),
            },
            Self::SearchTerm => Spec {
                from: "search_term_view",
                fields: parents(&[
                    ("search_term_view.search_term", "searchTerm"),
                    ("search_term_view.status", "searchTermStatus"),
                ]),
                status: None,
            },
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    customer_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency_code: Option<String>,
    level: Level,
    date_range: String,
    rows: Vec<Map<String, Value>>,
    row_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_rows: Option<u64>,
    truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    totals: Option<Map<String, Value>>,
    query: String,
}

/// The report `input` asks for, in one search.
pub fn report(
    api: &Api,
    transport: &mut impl Transport,
    input: &Report,
) -> Result<ToolResponse, Failure> {
    let (query, date_range) = gaql(input)?;
    let account = api.account(
        input.customer_id.as_deref(),
        input.login_customer_id.as_deref(),
    )?;
    let settings = SearchSettings {
        return_total_results_count: true,
        return_summary_row: true,
    };
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    let searched = wire::search(api, transport, &account, &query, limit, settings)?;
    let spec = input.level.spec();
    let currency_code = searched
        .rows
        .iter()
        .find_map(|row| row.pointer("/customer/currencyCode")?.as_str())
        .map(str::to_owned);
    let rows: Vec<Map<String, Value>> = searched
        .rows
        .iter()
        .map(|row| {
            let mut out = Map::new();
            let date = input.segment_by_date.then_some(("segments.date", "date"));
            for (field, key) in date.iter().chain(&spec.fields) {
                if let Some(value) = pick(row, field) {
                    out.insert((*key).into(), value);
                }
            }
            out.extend(metrics(row.get("metrics")));
            out
        })
        .collect();
    let total_rows = searched.total_results_count;
    structured(&Answer {
        customer_id: account.id,
        currency_code,
        level: input.level,
        date_range,
        row_count: rows.len(),
        truncated: searched.truncated || total_rows.is_some_and(|total| total > rows.len() as u64),
        rows,
        total_rows,
        totals: searched
            .summary_row
            .as_ref()
            .map(|summary| metrics(summary.get("metrics"))),
        query,
    })
}

/// The GAQL query of `input`, and its date range in words.
fn gaql(input: &Report) -> Result<(String, String), Failure> {
    let level = input.level;
    let spec = level.spec();
    let during = match (&input.date_range, &input.start_date, &input.end_date) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => {
            return Err(invalid("give dateRange or startDate and endDate, not both"));
        }
        (preset, None, None) => preset_range(preset.as_deref().unwrap_or("LAST_30_DAYS"))?,
        (None, Some(start), Some(end)) => {
            let (start, end) = (date(start, "startDate")?, date(end, "endDate")?);
            if start > end {
                return Err(invalid("startDate is after endDate"));
            }
            (
                format!("BETWEEN '{start}' AND '{end}'"),
                format!("{start} to {end}"),
            )
        }
        (None, _, _) => return Err(invalid("give both startDate and endDate")),
    };
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_LIMIT}")));
    }
    let mut select: Vec<&str> = spec.fields.iter().map(|(field, _)| *field).collect();
    select.push("customer.currency_code");
    if input.segment_by_date {
        select.push("segments.date");
    }
    select.extend(METRICS.iter().map(|(field, _, _)| *field));
    let mut conditions = vec![format!("segments.date {}", during.0)];
    if !input.campaign_ids.is_empty() {
        if level == Level::Account {
            return Err(invalid(
                "campaignIds filters campaign level and below, not account",
            ));
        }
        let ids = ids(&input.campaign_ids, "campaignIds")?.join(", ");
        conditions.push(format!("campaign.id IN ({ids})"));
    }
    if !input.ad_group_ids.is_empty() {
        if matches!(level, Level::Account | Level::Campaign) {
            return Err(invalid("adGroupIds filters ad_group level and below"));
        }
        let ids = ids(&input.ad_group_ids, "adGroupIds")?.join(", ");
        conditions.push(format!("ad_group.id IN ({ids})"));
    }
    if !input.status.is_empty() {
        let field = spec.status.ok_or_else(|| {
            invalid("status filters campaign, ad_group, ad and keyword levels only")
        })?;
        let statuses: Vec<String> = input
            .status
            .iter()
            .map(|status| format!("'{}'", status.as_str()))
            .collect();
        conditions.push(format!("{field} IN ({})", statuses.join(", ")));
    }
    let order = if input.segment_by_date {
        format!("segments.date, {} DESC", input.order_by.field())
    } else {
        format!("{} DESC", input.order_by.field())
    };
    let query = format!(
        "SELECT {} FROM {} WHERE {} ORDER BY {order} LIMIT {limit}",
        select.join(", "),
        spec.from,
        conditions.join(" AND ")
    );
    Ok((query, during.1))
}

/// The GAQL condition and words of a preset date range.
fn preset_range(preset: &str) -> Result<(String, String), Failure> {
    if !PRESETS.contains(&preset) {
        return Err(invalid(format!(
            "dateRange {preset:?} is not one of {}",
            PRESETS.join(", ")
        )));
    }
    Ok((format!("DURING {preset}"), preset.to_owned()))
}

/// The value of GAQL `field` in `row`, where the API names it in
/// camelCase: `ad_group_ad.ad.final_urls` is `adGroupAd.ad.finalUrls`.
fn pick(row: &Value, field: &str) -> Option<Value> {
    field
        .split('.')
        .try_fold(row, |value, segment| value.get(camel(segment)))
        .cloned()
}

/// `snake_case` in `camelCase`.
fn camel(snake: &str) -> String {
    let mut out = String::with_capacity(snake.len());
    let mut upper = false;
    for c in snake.chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// The report's metrics from a row's `metrics`: counts as integers, money
/// in currency units; a metric the API left out is zero.
fn metrics(metrics: Option<&Value>) -> Map<String, Value> {
    METRICS
        .iter()
        .map(|(field, key, kind)| {
            let name = camel(field.trim_start_matches("metrics."));
            let raw = metrics.and_then(|metrics| metrics.get(&name));
            let value = match kind {
                Kind::Count => Value::from(count(raw)),
                Kind::Plain => Value::from(number(raw)),
                Kind::Money => Value::from(units(number(raw))),
            };
            ((*key).to_owned(), value)
        })
        .collect()
}
