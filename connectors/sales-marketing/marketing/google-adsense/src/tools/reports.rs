// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `runReport` and `runSavedReport`: earnings and traffic reports, ad hoc
//! or saved, over a preset or custom date range, with an optional
//! comparison with the period or year before.

use mesher_connectors_kit::{Failure, Transport, structured, with_query};
use mesher_sdk::{ConnectorError, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::dates::{self, format};
use crate::tools::{given, invalid};
use crate::wire::{array, choices, collect, fetch, matching, number, text};
use crate::{Api, get, wire};

/// The metrics a report gives unless told otherwise: what the `AdSense`
/// home page shows.
const DEFAULT_METRICS: [&str; 7] = [
    "ESTIMATED_EARNINGS",
    "PAGE_VIEWS",
    "PAGE_VIEWS_RPM",
    "IMPRESSIONS",
    "IMPRESSIONS_RPM",
    "CLICKS",
    "COST_PER_CLICK",
];

/// Every metric the API reports on.
const METRICS: [&str; 36] = [
    "PAGE_VIEWS",
    "AD_REQUESTS",
    "MATCHED_AD_REQUESTS",
    "TOTAL_IMPRESSIONS",
    "IMPRESSIONS",
    "INDIVIDUAL_AD_IMPRESSIONS",
    "CLICKS",
    "PAGE_VIEWS_SPAM_RATIO",
    "AD_REQUESTS_SPAM_RATIO",
    "MATCHED_AD_REQUESTS_SPAM_RATIO",
    "IMPRESSIONS_SPAM_RATIO",
    "INDIVIDUAL_AD_IMPRESSIONS_SPAM_RATIO",
    "CLICKS_SPAM_RATIO",
    "AD_REQUESTS_COVERAGE",
    "PAGE_VIEWS_CTR",
    "AD_REQUESTS_CTR",
    "MATCHED_AD_REQUESTS_CTR",
    "IMPRESSIONS_CTR",
    "INDIVIDUAL_AD_IMPRESSIONS_CTR",
    "ACTIVE_VIEW_MEASURABILITY",
    "ACTIVE_VIEW_VIEWABILITY",
    "ACTIVE_VIEW_TIME",
    "ESTIMATED_EARNINGS",
    "PAGE_VIEWS_RPM",
    "AD_REQUESTS_RPM",
    "MATCHED_AD_REQUESTS_RPM",
    "IMPRESSIONS_RPM",
    "INDIVIDUAL_AD_IMPRESSIONS_RPM",
    "COST_PER_CLICK",
    "ADS_PER_IMPRESSION",
    "TOTAL_EARNINGS",
    "WEBSEARCH_RESULT_PAGES",
    "FUNNEL_REQUESTS",
    "FUNNEL_IMPRESSIONS",
    "FUNNEL_CLICKS",
    "FUNNEL_RPM",
];

/// Every dimension the API reports by (`HOSTED_CUSTOM_CHANNEL_ID` is
/// documented as not supported).
const DIMENSIONS: [&str; 55] = [
    "DATE",
    "WEEK",
    "MONTH",
    "ACCOUNT_NAME",
    "AD_CLIENT_ID",
    "HOSTED_AD_CLIENT_ID",
    "PRODUCT_NAME",
    "PRODUCT_CODE",
    "AD_UNIT_NAME",
    "AD_UNIT_ID",
    "AD_UNIT_SIZE_NAME",
    "AD_UNIT_SIZE_CODE",
    "CUSTOM_CHANNEL_NAME",
    "CUSTOM_CHANNEL_ID",
    "OWNED_SITE_DOMAIN_NAME",
    "OWNED_SITE_ID",
    "PAGE_URL",
    "URL_CHANNEL_NAME",
    "URL_CHANNEL_ID",
    "BUYER_NETWORK_NAME",
    "BUYER_NETWORK_ID",
    "BID_TYPE_NAME",
    "BID_TYPE_CODE",
    "CREATIVE_SIZE_NAME",
    "CREATIVE_SIZE_CODE",
    "DOMAIN_NAME",
    "DOMAIN_CODE",
    "COUNTRY_NAME",
    "COUNTRY_CODE",
    "PLATFORM_TYPE_NAME",
    "PLATFORM_TYPE_CODE",
    "TARGETING_TYPE_NAME",
    "TARGETING_TYPE_CODE",
    "TRAFFIC_SOURCE_NAME",
    "TRAFFIC_SOURCE_CODE",
    "CONTENT_PLATFORM_NAME",
    "CONTENT_PLATFORM_CODE",
    "AD_PLACEMENT_NAME",
    "AD_PLACEMENT_CODE",
    "REQUESTED_AD_TYPE_NAME",
    "REQUESTED_AD_TYPE_CODE",
    "SERVED_AD_TYPE_NAME",
    "SERVED_AD_TYPE_CODE",
    "AD_FORMAT_NAME",
    "AD_FORMAT_CODE",
    "CUSTOM_SEARCH_STYLE_NAME",
    "CUSTOM_SEARCH_STYLE_ID",
    "DOMAIN_REGISTRANT",
    "WEBSEARCH_QUERY_STRING",
    "OS_TYPE_NAME",
    "OS_TYPE_CODE",
    "BROWSER_TYPE_NAME",
    "BROWSER_TYPE_CODE",
    "WEBVIEW_TYPE_NAME",
    "WEBVIEW_TYPE_CODE",
];

/// The dimensions that split a report by time, which cannot be filtered
/// on or compared across periods.
const TIME_DIMENSIONS: [&str; 3] = ["DATE", "WEEK", "MONTH"];

/// Rows a report gives unless told otherwise.
const DEFAULT_LIMIT: u32 = 1000;

/// The most rows the API gives.
const MAX_LIMIT: u32 = 100_000;

/// A date range: the API's presets and three this connector works out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Preset {
    Today,
    Yesterday,
    #[serde(rename = "LAST_7_DAYS")]
    Last7Days,
    #[default]
    #[serde(rename = "LAST_30_DAYS")]
    Last30Days,
    #[serde(rename = "LAST_90_DAYS")]
    Last90Days,
    MonthToDate,
    LastMonth,
    YearToDate,
    LastYear,
}

/// A report's time zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TimeZone {
    AccountTimeZone,
    GoogleTimeZone,
}

/// What a report is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Compare {
    PreviousPeriod,
    PreviousYear,
}

/// How a filter matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Operator {
    #[default]
    Equals,
    Contains,
}

/// One filter: the rows whose `dimension` matches any of `values`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Filter {
    dimension: String,
    #[serde(default)]
    operator: Operator,
    values: Vec<String>,
}

/// The dates and output options every report takes.
#[derive(Debug, Clone, Default)]
struct Options {
    date_range: Option<Preset>,
    start_date: Option<String>,
    end_date: Option<String>,
    currency_code: Option<String>,
    language_code: Option<String>,
    reporting_time_zone: Option<TimeZone>,
}

/// `runReport` input.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ReportInput {
    account: Option<String>,
    date_range: Option<Preset>,
    start_date: Option<String>,
    end_date: Option<String>,
    metrics: Option<Vec<String>>,
    dimensions: Option<Vec<String>>,
    filters: Option<Vec<Filter>>,
    order_by: Option<Vec<String>>,
    limit: Option<u32>,
    currency_code: Option<String>,
    language_code: Option<String>,
    reporting_time_zone: Option<TimeZone>,
    compare_to: Option<Compare>,
}

/// The days of a report: a preset the API works out, or a first and last
/// day (days since the epoch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Period {
    Api(&'static str),
    Custom(i64, i64),
}

/// The period the dates of `options` name, at day `today`.
fn period(options: &Options, today: i64) -> Result<Period, Failure> {
    let start = given(options.start_date.as_ref());
    let end = given(options.end_date.as_ref());
    match (options.date_range, start, end) {
        (Some(_), Some(_), _) | (Some(_), _, Some(_)) => Err(invalid(
            "give dateRange, or startDate and endDate, not both",
        )),
        (None, Some(start), Some(end)) => {
            let first = day_of(start, "startDate", today)?;
            let last = day_of(end, "endDate", today)?;
            if first > last {
                return Err(invalid(format!("startDate {start} is after endDate {end}")));
            }
            Ok(Period::Custom(first, last))
        }
        (None, Some(_), None) | (None, None, Some(_)) => {
            Err(invalid("give both startDate and endDate"))
        }
        (preset, None, None) => Ok(preset_period(preset.unwrap_or_default(), today)),
    }
}

/// The period of a preset at day `today`.
fn preset_period(preset: Preset, today: i64) -> Period {
    match preset {
        Preset::Today => Period::Api("TODAY"),
        Preset::Yesterday => Period::Api("YESTERDAY"),
        Preset::Last7Days => Period::Api("LAST_7_DAYS"),
        Preset::Last30Days => Period::Api("LAST_30_DAYS"),
        Preset::MonthToDate => Period::Api("MONTH_TO_DATE"),
        Preset::YearToDate => Period::Api("YEAR_TO_DATE"),
        Preset::Last90Days => Period::Custom(today - 90, today - 1),
        Preset::LastMonth => Period::Custom(
            dates::previous_month_start(today),
            dates::month_start(today) - 1,
        ),
        Preset::LastYear => Period::Custom(
            dates::previous_year_start(today),
            dates::year_start(today) - 1,
        ),
    }
}

/// The day `text` names, or why it names none.
fn day_of(text: &str, field: &str, today: i64) -> Result<i64, Failure> {
    dates::day(text, today).ok_or_else(|| {
        invalid(format!(
            "{field} {text:?} is not a date: give YYYY-MM-DD, today, yesterday or NdaysAgo"
        ))
    })
}

/// The period before `first`..`last` that `compare` names: the previous
/// calendar month for a whole month, else as many days just before; or
/// the same dates a year before.
fn previous(first: i64, last: i64, compare: Compare) -> (i64, i64) {
    match compare {
        Compare::PreviousYear => (dates::year_before(first), dates::year_before(last)),
        Compare::PreviousPeriod if dates::is_whole_month(first, last) => {
            (dates::previous_month_start(first), first - 1)
        }
        Compare::PreviousPeriod => {
            let days = last - first + 1;
            (first - days, first - 1)
        }
    }
}

/// The query of a report's dates and output options.
fn date_query(period: Period, options: &Options) -> Vec<(&'static str, Option<String>)> {
    let mut query = Vec::new();
    match period {
        Period::Api(preset) => query.push(("dateRange", Some(preset.to_owned()))),
        Period::Custom(first, last) => {
            query.push(("dateRange", Some("CUSTOM".to_owned())));
            let (start_year, start_month, start_day) = dates::civil(first);
            let (end_year, end_month, end_day) = dates::civil(last);
            for (key, value) in [
                ("startDate.year", start_year),
                ("startDate.month", start_month),
                ("startDate.day", start_day),
                ("endDate.year", end_year),
                ("endDate.month", end_month),
                ("endDate.day", end_day),
            ] {
                query.push((key, Some(value.to_string())));
            }
        }
    }
    let zone = options.reporting_time_zone.map(|zone| match zone {
        TimeZone::AccountTimeZone => "ACCOUNT_TIME_ZONE".to_owned(),
        TimeZone::GoogleTimeZone => "GOOGLE_TIME_ZONE".to_owned(),
    });
    query.push((
        "currencyCode",
        given(options.currency_code.as_ref()).map(str::to_uppercase),
    ));
    query.push((
        "languageCode",
        given(options.language_code.as_ref()).map(str::to_owned),
    ));
    query.push(("reportingTimeZone", zone));
    query
}

/// `names` upper-cased, each one of `known` (`what` names the list), at
/// least one and no repeats.
fn names(given: &[String], known: &[&str], what: &str) -> Result<Vec<String>, Failure> {
    let mut out: Vec<String> = Vec::new();
    for name in given {
        let upper = name.trim().to_uppercase();
        if !known.contains(&upper.as_str()) {
            return Err(invalid(format!(
                "{name:?} is not one of the API's {what}: see the skill's list"
            )));
        }
        if !out.contains(&upper) {
            out.push(upper);
        }
    }
    Ok(out)
}

/// A filter as the API writes it: `DIMENSION==a,DIMENSION==b` (any of the
/// values), commas and backslashes in them escaped.
fn filter(filter: &Filter) -> Result<String, Failure> {
    let dimension = names(
        std::slice::from_ref(&filter.dimension),
        &DIMENSIONS,
        "dimensions",
    )?
    .concat();
    if TIME_DIMENSIONS.contains(&dimension.as_str()) {
        return Err(invalid(format!(
            "{dimension} cannot be filtered: narrow the dates instead"
        )));
    }
    if filter.values.is_empty() {
        return Err(invalid(format!("the {dimension} filter has no values")));
    }
    let operator = match filter.operator {
        Operator::Equals => "==",
        Operator::Contains => "=@",
    };
    Ok(filter
        .values
        .iter()
        .map(|value| {
            let escaped = value.replace('\\', "\\\\").replace(',', "\\,");
            format!("{dimension}{operator}{escaped}")
        })
        .collect::<Vec<_>>()
        .join(","))
}

/// The sort order: as given (each a requested metric or dimension, with
/// an optional `+` or `-`), else by the time dimension, else by the first
/// metric, highest first.
fn order(
    given: Option<&[String]>,
    metrics: &[String],
    dimensions: &[String],
) -> Result<Vec<String>, Failure> {
    let Some(given) = given.filter(|given| !given.is_empty()) else {
        if let Some(time) = dimensions
            .iter()
            .find(|d| TIME_DIMENSIONS.contains(&d.as_str()))
        {
            return Ok(vec![format!("+{time}")]);
        }
        if dimensions.is_empty() {
            return Ok(Vec::new());
        }
        return Ok(vec![format!("-{}", metrics[0])]);
    };
    given
        .iter()
        .map(|entry| {
            let entry = entry.trim();
            let (sign, name) = match entry.chars().next() {
                Some(sign @ ('+' | '-')) => (sign.to_string(), &entry[1..]),
                _ => (String::from("+"), entry),
            };
            let upper = name.trim().to_uppercase();
            if metrics.contains(&upper) || dimensions.contains(&upper) {
                Ok(format!("{sign}{upper}"))
            } else {
                Err(invalid(format!(
                    "orderBy {entry:?} is not one of the report's metrics or dimensions"
                )))
            }
        })
        .collect()
}

/// Runs an ad hoc report, compared with an earlier period when asked.
pub fn run(
    api: &Api,
    transport: &mut impl Transport,
    input: &ReportInput,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let options = Options {
        date_range: input.date_range,
        start_date: input.start_date.clone(),
        end_date: input.end_date.clone(),
        currency_code: input.currency_code.clone(),
        language_code: input.language_code.clone(),
        reporting_time_zone: input.reporting_time_zone,
    };
    let today = dates::today(now);
    let period = period(&options, today)?;
    let metrics = match input.metrics.as_deref() {
        Some(given) if !given.is_empty() => names(given, &METRICS, "metrics")?,
        _ => DEFAULT_METRICS.iter().map(|m| (*m).to_owned()).collect(),
    };
    let dimensions = names(
        input.dimensions.as_deref().unwrap_or_default(),
        &DIMENSIONS,
        "dimensions",
    )?;
    let filters = input
        .filters
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(filter)
        .collect::<Result<Vec<_>, _>>()?;
    let order = order(input.order_by.as_deref(), &metrics, &dimensions)?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    if limit == 0 || limit > MAX_LIMIT {
        return Err(invalid(format!("limit is 1 to {MAX_LIMIT}")));
    }
    if input.compare_to.is_some()
        && let Some(time) = dimensions
            .iter()
            .find(|d| TIME_DIMENSIONS.contains(&d.as_str()))
    {
        return Err(invalid(format!(
            "compareTo cannot be used with {time}: run each period on its own"
        )));
    }
    let account = wire::account(api, transport, input.account.as_deref())?;
    let url = api.url(&format!("{account}/reports:generate"));
    let query = |period: Period| {
        let mut query = date_query(period, &options);
        query.extend(metrics.iter().map(|m| ("metrics", Some(m.clone()))));
        query.extend(dimensions.iter().map(|d| ("dimensions", Some(d.clone()))));
        query.extend(filters.iter().map(|f| ("filters", Some(f.clone()))));
        query.extend(order.iter().map(|o| ("orderBy", Some(o.clone()))));
        query.push(("limit", Some(limit.to_string())));
        with_query(&url, query)
    };
    let answer = fetch(transport, get(query(period)))?;
    let mut report = shape(&answer);
    if let Some(compare) = input.compare_to {
        let (first, last) = range_of(&answer)?;
        let (from, to) = previous(first, last, compare);
        let before = fetch(transport, get(query(Period::Custom(from, to))))?;
        compare_with(&mut report, &shape(&before));
        report.insert(
            "comparedWith".into(),
            json!({ "startDate": format(from), "endDate": format(to) }),
        );
    }
    report.insert("account".into(), Value::String(account));
    structured(&Value::Object(report))
}

/// `runSavedReport` input.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SavedInput {
    account: Option<String>,
    /// The saved report to run: its title, ID or resource name; none
    /// lists them.
    report: Option<String>,
    date_range: Option<Preset>,
    start_date: Option<String>,
    end_date: Option<String>,
    currency_code: Option<String>,
    language_code: Option<String>,
    reporting_time_zone: Option<TimeZone>,
}

/// Lists the saved reports, or runs the one named.
pub fn saved(
    api: &Api,
    transport: &mut impl Transport,
    input: &SavedInput,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let options = Options {
        date_range: input.date_range,
        start_date: input.start_date.clone(),
        end_date: input.end_date.clone(),
        currency_code: input.currency_code.clone(),
        language_code: input.language_code.clone(),
        reporting_time_zone: input.reporting_time_zone,
    };
    let period = period(&options, dates::today(now))?;
    let account = wire::account(api, transport, input.account.as_deref())?;
    let list_url = api.url(&format!("{account}/reports/saved"));
    let Some(wanted) = given(input.report.as_ref()) else {
        let reports = collect(transport, &list_url, "savedReports")?;
        let listed: Vec<Value> = reports.iter().map(saved_report).collect();
        return structured(&json!({ "account": account, "savedReports": listed }));
    };
    let chosen = if wanted.starts_with("accounts/") && wanted.contains("/reports/") {
        json!({ "name": wanted })
    } else {
        let reports = collect(transport, &list_url, "savedReports")?;
        match matching(&reports, wanted, "/title").as_slice() {
            [one] => (*one).clone(),
            [] => {
                return Err(invalid(format!(
                    "no saved report matches {wanted:?}: you have {}",
                    choices(&reports.iter().collect::<Vec<_>>(), "/title")
                )));
            }
            several => {
                return Err(invalid(format!(
                    "pass report as its resource name: {} match: {}",
                    several.len(),
                    choices(several, "/title")
                )));
            }
        }
    };
    let name = text(&chosen, "/name");
    if !wire::is_resource_name(name) {
        return Err(invalid(format!("report {name:?} is not a resource name")));
    }
    let url = api.url(&format!("{name}/saved:generate"));
    let answer = fetch(
        transport,
        get(with_query(&url, date_query(period, &options))),
    )?;
    let mut report = shape(&answer);
    report.insert("account".into(), Value::String(account));
    report.insert("savedReport".into(), saved_report(&chosen));
    structured(&Value::Object(report))
}

/// A saved report as the tool gives it.
fn saved_report(report: &Value) -> Value {
    Value::Object(wire::pick(
        report,
        &[("report", "/name"), ("title", "/title")],
    ))
}

/// The first and last day a report covers.
fn range_of(answer: &Value) -> Result<(i64, i64), Failure> {
    let day = |key: &str| {
        answer
            .get(key)
            .and_then(wire::date)
            .and_then(|text| dates::day(&text, 0))
    };
    match (day("startDate"), day("endDate")) {
        (Some(first), Some(last)) => Ok((first, last)),
        _ => Err(Failure::Connector(ConnectorError::Upstream(
            "Google AdSense sent a report without its dates".into(),
        ))),
    }
}

/// A report as the tools give it: headers, rows as objects keyed by
/// column, totals and averages of the metrics, dates and counts.
fn shape(answer: &Value) -> Map<String, Value> {
    let headers = array(answer, "headers");
    let names: Vec<&str> = headers.iter().map(|h| text(h, "/name")).collect();
    let dimension: Vec<bool> = headers
        .iter()
        .map(|h| text(h, "/type") == "DIMENSION")
        .collect();
    let row = |row: &Value, metrics_only: bool| {
        let mut out = Map::new();
        for (i, cell) in array(row, "cells").iter().enumerate() {
            let (Some(name), Some(is_dimension)) = (names.get(i), dimension.get(i)) else {
                break;
            };
            let value = cell.get("value").cloned().unwrap_or(Value::Null);
            if *is_dimension {
                if !metrics_only {
                    out.insert((*name).to_owned(), value);
                }
            } else {
                out.insert((*name).to_owned(), number(&value));
            }
        }
        out
    };
    let rows: Vec<Value> = array(answer, "rows")
        .iter()
        .map(|r| Value::Object(row(r, false)))
        .collect();
    let mut out = Map::new();
    for (key, pointer) in [("startDate", "/startDate"), ("endDate", "/endDate")] {
        wire::put_date(&mut out, key, answer, pointer);
    }
    let headers: Vec<Value> = headers
        .iter()
        .map(|h| {
            Value::Object(wire::pick(
                h,
                &[
                    ("name", "/name"),
                    ("type", "/type"),
                    ("currencyCode", "/currencyCode"),
                ],
            ))
        })
        .collect();
    out.insert("headers".into(), Value::Array(headers));
    let matched = answer
        .get("totalMatchedRows")
        .map_or_else(|| Value::from(rows.len()), number);
    let truncated = matched.as_u64().is_some_and(|m| m > rows.len() as u64);
    out.insert("rows".into(), Value::Array(rows));
    for key in ["totals", "averages"] {
        if let Some(found) = answer.get(key) {
            out.insert(key.into(), Value::Object(row(found, true)));
        }
    }
    out.insert("totalMatchedRows".into(), matched);
    out.insert("truncated".into(), Value::Bool(truncated));
    let warnings = array(answer, "warnings");
    if !warnings.is_empty() {
        out.insert("warnings".into(), Value::Array(warnings.to_vec()));
    }
    out
}

/// Adds `previous` and `change` (this period minus the earlier one) to
/// each row of `report` found in `before`, and to its totals.
fn compare_with(report: &mut Map<String, Value>, before: &Map<String, Value>) {
    let dimensions: Vec<String> = report
        .get("headers")
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
        .iter()
        .filter(|h| text(h, "/type") == "DIMENSION")
        .map(|h| text(h, "/name").to_owned())
        .collect();
    let key = |row: &Value| -> Vec<Value> {
        dimensions
            .iter()
            .map(|d| row.get(d).cloned().unwrap_or(Value::Null))
            .collect()
    };
    let earlier: Vec<(Vec<Value>, &Value)> = before
        .get("rows")
        .and_then(Value::as_array)
        .map_or_default(Vec::as_slice)
        .iter()
        .map(|row| (key(row), row))
        .collect();
    let rows = report.get_mut("rows").and_then(Value::as_array_mut);
    for row in rows.into_iter().flatten() {
        let wanted = key(row);
        if let Some((_, old)) = earlier.iter().find(|(k, _)| *k == wanted) {
            let metrics = metrics_of(old, &dimensions);
            attach(row, &metrics);
        }
    }
    if let (Some(totals), Some(old)) = (report.get_mut("totals"), before.get("totals")) {
        let metrics = metrics_of(old, &dimensions);
        attach(totals, &metrics);
    }
}

/// The metric values of `row` (its fields but the dimensions).
fn metrics_of(row: &Value, dimensions: &[String]) -> Map<String, Value> {
    row.as_object().map_or_default(|fields| {
        fields
            .iter()
            .filter(|(name, _)| !dimensions.contains(name))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect()
    })
}

/// Puts `previous` and the `change` of each metric found in both on
/// `row`.
fn attach(row: &mut Value, previous: &Map<String, Value>) {
    let mut change = Map::new();
    for (name, old) in previous {
        if let Some(diff) = row.get(name).and_then(|now| difference(now, old)) {
            change.insert(name.clone(), diff);
        }
    }
    row["previous"] = Value::Object(previous.clone());
    row["change"] = Value::Object(change);
}

/// `now` minus `old`: whole when both are, else to six decimals.
fn difference(now: &Value, old: &Value) -> Option<Value> {
    if let (Some(a), Some(b)) = (now.as_i64(), old.as_i64()) {
        return Some(Value::from(a - b));
    }
    let diff = now.as_f64()? - old.as_f64()?;
    serde_json::Number::from_f64((diff * 1e6).round() / 1e6).map(Value::Number)
}
