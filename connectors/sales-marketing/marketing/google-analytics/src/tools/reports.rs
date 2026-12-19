// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `runReport` and `runRealtimeReport`: a Data API report of the
//! dimensions and metrics asked for, with rows as plain objects keyed by
//! field name and metric values as numbers.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Number, Value, json};

use super::invalid;
use crate::wire::{self, array, pick, text};
use crate::{Api, send_json};

/// The most dimensions a report takes.
const MAX_DIMENSIONS: usize = 9;

/// The most metrics a report takes.
const MAX_METRICS: usize = 10;

/// The most rows one request returns.
const MAX_LIMIT: u32 = 250_000;

/// The rows a report returns unless `limit` says otherwise.
const DEFAULT_LIMIT: u32 = 1000;

/// The most date ranges a report takes.
const MAX_DATE_RANGES: usize = 4;

/// The most minute ranges a realtime report takes.
const MAX_MINUTE_RANGES: usize = 2;

/// The most minutes back a realtime report reaches (Analytics 360; a
/// standard property reaches 30).
const MAX_MINUTES: u8 = 60;

/// A metric: its name, or a derived metric.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum MetricSpec {
    Name(String),
    Derived(Derived),
}

/// A metric with an expression, or one only used to filter or order.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Derived {
    name: String,
    expression: Option<String>,
    invisible: Option<bool>,
}

/// An order: a field name (`-` first for descending), or the API's
/// `OrderBy`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum OrderSpec {
    Name(String),
    Raw(Map<String, Value>),
}

/// A date range.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct DateRangeSpec {
    start_date: String,
    end_date: String,
    name: Option<String>,
}

/// A range of minutes before now.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct MinuteRangeSpec {
    start_minutes_ago: u8,
    end_minutes_ago: Option<u8>,
    name: Option<String>,
}

/// `runReport`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RunReport {
    property: Option<String>,
    #[serde(default)]
    dimensions: Vec<String>,
    metrics: Vec<MetricSpec>,
    start_date: Option<String>,
    end_date: Option<String>,
    date_ranges: Option<Vec<DateRangeSpec>>,
    filters: Option<Map<String, Value>>,
    dimension_filter: Option<Value>,
    metric_filter: Option<Value>,
    #[serde(default)]
    order_by: Vec<OrderSpec>,
    limit: Option<u32>,
    offset: Option<u64>,
    totals: Option<bool>,
    keep_empty_rows: Option<bool>,
    currency_code: Option<String>,
    comparisons: Option<Vec<Value>>,
    quota: Option<bool>,
}

/// `runRealtimeReport`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RunRealtimeReport {
    property: Option<String>,
    #[serde(default)]
    dimensions: Vec<String>,
    metrics: Vec<MetricSpec>,
    last_minutes: Option<u8>,
    minute_ranges: Option<Vec<MinuteRangeSpec>>,
    filters: Option<Map<String, Value>>,
    dimension_filter: Option<Value>,
    metric_filter: Option<Value>,
    #[serde(default)]
    order_by: Vec<OrderSpec>,
    limit: Option<u32>,
    totals: Option<bool>,
    quota: Option<bool>,
}

/// What both reports take.
struct Shared<'a> {
    dimensions: &'a [String],
    metrics: &'a [MetricSpec],
    filters: Option<&'a Map<String, Value>>,
    dimension_filter: Option<&'a Value>,
    metric_filter: Option<&'a Value>,
    order_by: &'a [OrderSpec],
    limit: Option<u32>,
    totals: Option<bool>,
    quota: Option<bool>,
}

/// A report of a property over date ranges.
pub fn run_report(
    api: &Api,
    transport: &mut impl Transport,
    input: &RunReport,
) -> Result<ToolResponse, Failure> {
    let mut body = shared_body(&Shared {
        dimensions: &input.dimensions,
        metrics: &input.metrics,
        filters: input.filters.as_ref(),
        dimension_filter: input.dimension_filter.as_ref(),
        metric_filter: input.metric_filter.as_ref(),
        order_by: &input.order_by,
        limit: input.limit,
        totals: input.totals,
        quota: input.quota,
    })?;
    body.insert("dateRanges".into(), date_ranges(input)?);
    let offset = input.offset.unwrap_or_default();
    if offset > 0 {
        body.insert("offset".into(), Value::String(offset.to_string()));
    }
    if let Some(keep) = input.keep_empty_rows {
        body.insert("keepEmptyRows".into(), Value::Bool(keep));
    }
    if let Some(currency) = &input.currency_code {
        body.insert("currencyCode".into(), Value::String(currency.clone()));
    }
    if let Some(comparisons) = &input.comparisons {
        body.insert("comparisons".into(), Value::Array(comparisons.clone()));
    }
    let id = wire::property_id(api, transport, input.property.as_deref())?;
    let url = api.data(&format!("properties/{id}:runReport"));
    let answer = wire::fetch(
        transport,
        send_json(Method::Post, url, &Value::Object(body)),
    )?;
    structured(&table(&id, &answer, Some(offset)))
}

/// A report of the last minutes of a property.
pub fn run_realtime(
    api: &Api,
    transport: &mut impl Transport,
    input: &RunRealtimeReport,
) -> Result<ToolResponse, Failure> {
    let mut body = shared_body(&Shared {
        dimensions: &input.dimensions,
        metrics: &input.metrics,
        filters: input.filters.as_ref(),
        dimension_filter: input.dimension_filter.as_ref(),
        metric_filter: input.metric_filter.as_ref(),
        order_by: &input.order_by,
        limit: input.limit,
        totals: input.totals,
        quota: input.quota,
    })?;
    body.insert("minuteRanges".into(), minute_ranges(input)?);
    let id = wire::property_id(api, transport, input.property.as_deref())?;
    let url = api.data(&format!("properties/{id}:runRealtimeReport"));
    let answer = wire::fetch(
        transport,
        send_json(Method::Post, url, &Value::Object(body)),
    )?;
    structured(&table(&id, &answer, None))
}

/// The body fields both reports share, checked.
fn shared_body(shared: &Shared<'_>) -> Result<Map<String, Value>, Failure> {
    if shared.metrics.is_empty() || shared.metrics.len() > MAX_METRICS {
        return Err(invalid(format!("metrics: give 1 to {MAX_METRICS}")));
    }
    if shared.dimensions.len() > MAX_DIMENSIONS {
        return Err(invalid(format!(
            "dimensions: give at most {MAX_DIMENSIONS}"
        )));
    }
    let limit = shared.limit.unwrap_or(DEFAULT_LIMIT);
    if limit == 0 || limit > MAX_LIMIT {
        return Err(invalid(format!("limit must be 1 to {MAX_LIMIT}")));
    }
    let metrics: Vec<Value> = shared.metrics.iter().map(metric).collect();
    let metric_names: Vec<&str> = shared.metrics.iter().map(metric_name).collect();
    let mut body = Map::new();
    let dimensions: Vec<Value> = shared
        .dimensions
        .iter()
        .map(|name| json!({ "name": name }))
        .collect();
    if !dimensions.is_empty() {
        body.insert("dimensions".into(), Value::Array(dimensions));
    }
    body.insert("metrics".into(), Value::Array(metrics));
    if let Some(filter) = dimension_filter(shared.filters, shared.dimension_filter)? {
        body.insert("dimensionFilter".into(), filter);
    }
    if let Some(filter) = shared.metric_filter {
        body.insert("metricFilter".into(), filter.clone());
    }
    let orders = shared
        .order_by
        .iter()
        .map(|order| order_by(order, &metric_names))
        .collect::<Result<Vec<Value>, Failure>>()?;
    if !orders.is_empty() {
        body.insert("orderBys".into(), Value::Array(orders));
    }
    body.insert("limit".into(), Value::String(limit.to_string()));
    if shared.totals.unwrap_or(false) {
        body.insert("metricAggregations".into(), json!(["TOTAL"]));
    }
    if shared.quota.unwrap_or(false) {
        body.insert("returnPropertyQuota".into(), Value::Bool(true));
    }
    Ok(body)
}

/// A metric as the API takes it.
fn metric(spec: &MetricSpec) -> Value {
    match spec {
        MetricSpec::Name(name) => json!({ "name": name }),
        MetricSpec::Derived(derived) => {
            let mut out = Map::new();
            out.insert("name".into(), Value::String(derived.name.clone()));
            if let Some(expression) = &derived.expression {
                out.insert("expression".into(), Value::String(expression.clone()));
            }
            if let Some(invisible) = derived.invisible {
                out.insert("invisible".into(), Value::Bool(invisible));
            }
            Value::Object(out)
        }
    }
}

fn metric_name(spec: &MetricSpec) -> &str {
    match spec {
        MetricSpec::Name(name) => name,
        MetricSpec::Derived(derived) => &derived.name,
    }
}

/// The `filters` shorthand and the `dimensionFilter` given, joined with
/// AND.
fn dimension_filter(
    filters: Option<&Map<String, Value>>,
    raw: Option<&Value>,
) -> Result<Option<Value>, Failure> {
    let mut all = Vec::new();
    for (name, wanted) in filters.into_iter().flatten() {
        all.push(match wanted {
            Value::String(value) => json!({ "filter": {
                "fieldName": name, "stringFilter": { "matchType": "EXACT", "value": value } } }),
            Value::Array(values) if !values.is_empty() && values.iter().all(Value::is_string) => {
                json!({ "filter": { "fieldName": name, "inListFilter": { "values": values } } })
            }
            _ => {
                return Err(invalid(format!(
                    "filters.{name} must be a value or a list of values"
                )));
            }
        });
    }
    all.extend(raw.cloned());
    Ok(match all.len() {
        0 => None,
        1 => all.pop(),
        _ => Some(json!({ "andGroup": { "expressions": all } })),
    })
}

/// An order as the API takes it: a name sorts by that metric when the
/// report has it, else by that dimension.
fn order_by(spec: &OrderSpec, metrics: &[&str]) -> Result<Value, Failure> {
    match spec {
        OrderSpec::Raw(raw) => Ok(Value::Object(raw.clone())),
        OrderSpec::Name(name) => {
            let (desc, name) = name
                .strip_prefix('-')
                .map_or((false, name.as_str()), |rest| (true, rest));
            if name.is_empty() {
                return Err(invalid(
                    "orderBy: give a field name, - first for descending",
                ));
            }
            Ok(if metrics.contains(&name) {
                json!({ "metric": { "metricName": name }, "desc": desc })
            } else {
                json!({ "dimension": { "dimensionName": name }, "desc": desc })
            })
        }
    }
}

/// `true` for a date the API takes: `YYYY-MM-DD`, `today`, `yesterday` or
/// `NdaysAgo`.
fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    let iso = bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, b)| match at {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    let ago = text
        .strip_suffix("daysAgo")
        .is_some_and(|days| !days.is_empty() && days.bytes().all(|b| b.is_ascii_digit()));
    iso || ago || text == "today" || text == "yesterday"
}

/// A checked date.
fn date(text: &str, field: &str) -> Result<Value, Failure> {
    if !is_date(text) {
        return Err(invalid(format!(
            "{field} {text:?} is not a date: use YYYY-MM-DD, today, yesterday or NdaysAgo"
        )));
    }
    Ok(Value::String(text.to_owned()))
}

/// The report's date ranges: `dateRanges`, else `startDate` to `endDate`
/// (the last 28 days by default).
fn date_ranges(input: &RunReport) -> Result<Value, Failure> {
    let Some(ranges) = &input.date_ranges else {
        let start = input.start_date.as_deref().unwrap_or("28daysAgo");
        let end = input.end_date.as_deref().unwrap_or("yesterday");
        return Ok(
            json!([{ "startDate": date(start, "startDate")?, "endDate": date(end, "endDate")? }]),
        );
    };
    if input.start_date.is_some() || input.end_date.is_some() {
        return Err(invalid(
            "give startDate and endDate, or dateRanges, not both",
        ));
    }
    if ranges.is_empty() || ranges.len() > MAX_DATE_RANGES {
        return Err(invalid(format!("dateRanges: give 1 to {MAX_DATE_RANGES}")));
    }
    let mut out = Vec::new();
    for range in ranges {
        let mut item = Map::new();
        item.insert("startDate".into(), date(&range.start_date, "startDate")?);
        item.insert("endDate".into(), date(&range.end_date, "endDate")?);
        if let Some(name) = &range.name {
            item.insert("name".into(), Value::String(name.clone()));
        }
        out.push(Value::Object(item));
    }
    Ok(Value::Array(out))
}

/// The realtime report's minute ranges: `minuteRanges`, else the last
/// `lastMinutes` (30 by default).
fn minute_ranges(input: &RunRealtimeReport) -> Result<Value, Failure> {
    let Some(ranges) = &input.minute_ranges else {
        let last = input.last_minutes.unwrap_or(30);
        if last == 0 || last > MAX_MINUTES {
            return Err(invalid(format!("lastMinutes must be 1 to {MAX_MINUTES}")));
        }
        return Ok(json!([{ "startMinutesAgo": last - 1, "endMinutesAgo": 0 }]));
    };
    if input.last_minutes.is_some() {
        return Err(invalid("give lastMinutes or minuteRanges, not both"));
    }
    if ranges.is_empty() || ranges.len() > MAX_MINUTE_RANGES {
        return Err(invalid(format!(
            "minuteRanges: give 1 to {MAX_MINUTE_RANGES}"
        )));
    }
    let mut out = Vec::new();
    for range in ranges {
        let end = range.end_minutes_ago.unwrap_or(0);
        if range.start_minutes_ago >= MAX_MINUTES || end > range.start_minutes_ago {
            return Err(invalid(format!(
                "minuteRanges: startMinutesAgo must be at most {} and at least endMinutesAgo",
                MAX_MINUTES - 1
            )));
        }
        let mut item = Map::new();
        item.insert("startMinutesAgo".into(), range.start_minutes_ago.into());
        item.insert("endMinutesAgo".into(), end.into());
        if let Some(name) = &range.name {
            item.insert("name".into(), Value::String(name.clone()));
        }
        out.push(Value::Object(item));
    }
    Ok(Value::Array(out))
}

/// A metric value as a number: an integer for `TYPE_INTEGER`, else a
/// float; text the API sends that is not a number stays text.
fn number(value: &str, kind: &str) -> Value {
    if kind == "TYPE_INTEGER"
        && let Ok(whole) = value.parse::<i64>()
    {
        return whole.into();
    }
    value
        .parse::<f64>()
        .ok()
        .and_then(Number::from_f64)
        .map_or_else(|| Value::String(value.to_owned()), Value::Number)
}

/// A row as an object keyed by field name.
fn flat(row: &Value, dimensions: &[&str], metrics: &[(&str, &str)]) -> Value {
    let mut out = Map::new();
    for (name, value) in dimensions.iter().zip(array(row, "dimensionValues")) {
        out.insert(
            (*name).to_owned(),
            Value::String(text(value, "/value").to_owned()),
        );
    }
    for ((name, kind), value) in metrics.iter().zip(array(row, "metricValues")) {
        out.insert((*name).to_owned(), number(text(value, "/value"), kind));
    }
    Value::Object(out)
}

/// The tool's answer for a report of property `id`; `offset` is the first
/// row asked for, for a report that pages.
fn table(id: &str, answer: &Value, offset: Option<u64>) -> Value {
    let dimensions: Vec<&str> = array(answer, "dimensionHeaders")
        .iter()
        .map(|header| text(header, "/name"))
        .collect();
    let metrics: Vec<(&str, &str)> = array(answer, "metricHeaders")
        .iter()
        .map(|header| (text(header, "/name"), text(header, "/type")))
        .collect();
    let rows: Vec<Value> = array(answer, "rows")
        .iter()
        .map(|row| flat(row, &dimensions, &metrics))
        .collect();
    let row_count = answer
        .get("rowCount")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    let mut out = Map::new();
    out.insert("propertyId".into(), Value::String(id.to_owned()));
    out.insert("rowCount".into(), row_count.into());
    if let Some(offset) = offset {
        let next = offset + rows.len() as u64;
        if next < row_count {
            out.insert("nextOffset".into(), next.into());
        }
    }
    let types: Map<String, Value> = metrics
        .iter()
        .map(|(name, kind)| ((*name).to_owned(), Value::String((*kind).to_owned())))
        .collect();
    out.insert("metricTypes".into(), Value::Object(types));
    out.insert("rows".into(), Value::Array(rows));
    let totals: Vec<Value> = array(answer, "totals")
        .iter()
        .map(|row| flat(row, &dimensions, &metrics))
        .collect();
    if !totals.is_empty() {
        out.insert("totals".into(), Value::Array(totals));
    }
    let metadata = pick(
        answer,
        &[
            ("currencyCode", "/metadata/currencyCode"),
            ("timeZone", "/metadata/timeZone"),
            ("emptyReason", "/metadata/emptyReason"),
            ("subjectToThresholding", "/metadata/subjectToThresholding"),
            ("dataLossFromOtherRow", "/metadata/dataLossFromOtherRow"),
            ("samplingMetadatas", "/metadata/samplingMetadatas"),
            ("dataTruncationReasons", "/metadata/dataTruncationReasons"),
            ("quota", "/propertyQuota"),
        ],
    );
    out.extend(metadata);
    Value::Object(out)
}
