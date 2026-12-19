// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `querySearchAnalytics`: clicks, impressions, CTR and position by any
//! dimensions, with the period's totals and, on request, the same report
//! for the period before or the year before, joined row by row.

use std::collections::HashMap;

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::invalid;
use crate::dates::{self, day, format, year_before};
use crate::wire::{self, array, pick, site_path};
use crate::{Api, post_json};

/// The most rows one request gives.
const MAX_ROWS: u32 = 25_000;

/// The most values a filter list takes.
const MAX_VALUES: usize = 1000;

/// The metrics every row has.
const METRICS: [&str; 4] = ["clicks", "impressions", "ctr", "position"];

/// What rows are grouped by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase", serialize = "SCREAMING_SNAKE_CASE"))]
pub enum Dimension {
    Date,
    Query,
    Page,
    Country,
    Device,
    SearchAppearance,
    Hour,
    BrandedClassification,
}

/// How a filter compares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase", serialize = "SCREAMING_SNAKE_CASE"))]
pub enum Operator {
    Equals,
    NotEquals,
    Contains,
    NotContains,
    IncludingRegex,
    ExcludingRegex,
}

/// Where in Google the results were shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase", serialize = "SCREAMING_SNAKE_CASE"))]
pub enum SearchType {
    Web,
    Image,
    Video,
    News,
    Discover,
    GoogleNews,
    WebMultimodal,
}

/// How data is aggregated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase", serialize = "SCREAMING_SNAKE_CASE"))]
pub enum Aggregation {
    Auto,
    ByProperty,
    ByPage,
    ByNewsShowcasePanel,
}

/// Which data to include.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase", serialize = "SCREAMING_SNAKE_CASE"))]
pub enum DataState {
    Final,
    All,
    HourlyAll,
}

/// All of search, or generative AI features only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all(deserialize = "camelCase", serialize = "SCREAMING_SNAKE_CASE"))]
pub enum Scope {
    Overall,
    GenerativeAi,
}

/// The period a report is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Compare {
    PreviousPeriod,
    PreviousYear,
}

/// A filter on one dimension.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    dimension: Dimension,
    operator: Option<Operator>,
    expression: Option<String>,
    values: Option<Vec<String>>,
}

/// `querySearchAnalytics`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Query {
    site: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    #[serde(default)]
    dimensions: Vec<Dimension>,
    #[serde(default)]
    filters: Vec<Filter>,
    search_type: Option<SearchType>,
    aggregation_type: Option<Aggregation>,
    data_state: Option<DataState>,
    scope: Option<Scope>,
    row_limit: Option<u32>,
    start_row: Option<u32>,
    totals: Option<bool>,
    compare_to: Option<Compare>,
}

/// A dimension's name in rows: `searchAppearance` for `SEARCH_APPEARANCE`.
fn name_of(api_name: &str) -> String {
    let mut out = String::new();
    for (i, word) in api_name.split('_').enumerate() {
        let lower = word.to_lowercase();
        if i == 0 {
            out.push_str(&lower);
        } else {
            let mut chars = lower.chars();
            out.extend(chars.next().map(|c| c.to_ascii_uppercase()));
            out.push_str(chars.as_str());
        }
    }
    out
}

/// The API name of `value`, a unit variant.
fn api_name(value: &impl Serialize) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|name| name.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The day `text` (or `default`) names, for `field`.
fn day_of(text: Option<&str>, default: &str, field: &str, today: i64) -> Result<i64, Failure> {
    let text = text.unwrap_or(default);
    day(text, today).ok_or_else(|| {
        invalid(format!(
            "{field} {text:?} is not a date: give YYYY-MM-DD, today, yesterday or NdaysAgo"
        ))
    })
}

/// The filter group, after the checks the API would make.
fn filter_group(filters: &[Filter]) -> Result<Option<Value>, Failure> {
    let mut singles = Vec::new();
    let mut lists = Vec::new();
    for filter in filters {
        let dimension = api_name(&filter.dimension);
        if matches!(filter.dimension, Dimension::Date | Dimension::Hour) {
            return Err(invalid(format!(
                "filters cannot use {}: narrow the dates instead",
                name_of(&dimension)
            )));
        }
        match (&filter.expression, &filter.values) {
            (Some(expression), None) => singles.push(json!({
                "dimension": dimension,
                "operator": filter.operator.unwrap_or(Operator::Equals),
                "expression": expression,
            })),
            (None, Some(values)) => {
                if !matches!(filter.dimension, Dimension::Country | Dimension::Device) {
                    return Err(invalid("values (a list) filters only country and device"));
                }
                if filter.operator.is_some_and(|op| op != Operator::Equals) {
                    return Err(invalid(
                        "values matches any of them exactly: leave operator out",
                    ));
                }
                if values.is_empty() || values.len() > MAX_VALUES {
                    return Err(invalid(format!("values holds 1 to {MAX_VALUES} items")));
                }
                lists.push(json!({ "dimension": dimension, "expressions": values }));
            }
            _ => {
                return Err(invalid(format!(
                    "a {} filter needs expression or values, not both",
                    name_of(&dimension)
                )));
            }
        }
    }
    if singles.is_empty() && lists.is_empty() {
        return Ok(None);
    }
    let mut group = json!({ "groupType": "AND" });
    if !singles.is_empty() {
        group["filters"] = Value::Array(singles);
    }
    if !lists.is_empty() {
        group["filterLists"] = Value::Array(lists);
    }
    Ok(Some(group))
}

/// A checked report: what every request of the call shares.
struct Report {
    site: String,
    start: i64,
    end: i64,
    dimensions: Vec<Dimension>,
    shared: Map<String, Value>,
    row_limit: u32,
    start_row: u32,
}

impl Report {
    /// The request body for `start` to `end`, grouped by the dimensions
    /// when `grouped`, from row `start_row` up to `row_limit` rows.
    fn body(&self, start: i64, end: i64, grouped: bool, row_limit: u32, start_row: u32) -> Value {
        let mut body = Map::new();
        body.insert("startDate".into(), json!(format(start)));
        body.insert("endDate".into(), json!(format(end)));
        if grouped {
            if !self.dimensions.is_empty() {
                body.insert("dimensions".into(), json!(self.dimensions));
            }
            body.insert("rowLimit".into(), json!(row_limit));
            if start_row > 0 {
                body.insert("startRow".into(), json!(start_row));
            }
        }
        body.extend(self.shared.clone());
        Value::Object(body)
    }
}

/// The input checked, before anything is sent.
fn check(input: &Query, today: i64) -> Result<(Report, Option<Compare>, bool), Failure> {
    let start = day_of(input.start_date.as_deref(), "28daysAgo", "startDate", today)?;
    let end = day_of(input.end_date.as_deref(), "yesterday", "endDate", today)?;
    if start > end {
        return Err(invalid(format!(
            "startDate {} is after endDate {}",
            format(start),
            format(end)
        )));
    }
    let dims = &input.dimensions;
    if let Some((i, _)) = dims
        .iter()
        .enumerate()
        .find(|(i, d)| dims[..*i].contains(d))
    {
        return Err(invalid(format!(
            "dimension {} is given twice",
            name_of(&api_name(&dims[i]))
        )));
    }
    let hourly = dims.contains(&Dimension::Hour);
    let data_state = match input.data_state {
        None if hourly => Some(DataState::HourlyAll),
        Some(state) if hourly && state != DataState::HourlyAll => {
            return Err(invalid("the hour dimension needs dataState hourlyAll"));
        }
        state => state,
    };
    let by_page = dims.contains(&Dimension::Page)
        || input.filters.iter().any(|f| f.dimension == Dimension::Page);
    if by_page && input.aggregation_type == Some(Aggregation::ByProperty) {
        return Err(invalid(
            "aggregationType byProperty cannot group or filter by page: use auto",
        ));
    }
    if input.compare_to.is_some() && (hourly || dims.contains(&Dimension::Date)) {
        return Err(invalid(
            "compareTo joins rows by their keys, which dates never share: query each period, or leave date and hour out",
        ));
    }
    let row_limit = input.row_limit.unwrap_or(1000);
    if !(1..=MAX_ROWS).contains(&row_limit) {
        return Err(invalid(format!("rowLimit is 1 to {MAX_ROWS}")));
    }
    let mut shared = Map::new();
    if let Some(group) = filter_group(&input.filters)? {
        shared.insert("dimensionFilterGroups".into(), json!([group]));
    }
    for (key, value) in [
        ("type", input.search_type.map(|v| api_name(&v))),
        (
            "aggregationType",
            input.aggregation_type.map(|v| api_name(&v)),
        ),
        ("dataState", data_state.map(|v| api_name(&v))),
        ("scope", input.scope.map(|v| api_name(&v))),
    ] {
        if let Some(value) = value {
            shared.insert(key.into(), json!(value));
        }
    }
    let start_row = input.start_row.unwrap_or(0);
    let totals = input.totals.unwrap_or(true) && !dims.is_empty() && start_row == 0;
    let report = Report {
        site: String::new(),
        start,
        end,
        dimensions: dims.clone(),
        shared,
        row_limit,
        start_row,
    };
    Ok((report, input.compare_to, totals))
}

/// A number as JSON: whole numbers without a fraction, others to six
/// decimals.
fn number(value: f64) -> Value {
    let rounded = (value * 1e6).round() / 1e6;
    if rounded.fract() == 0.0 && rounded.abs() < 9e15 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a whole number under 2^53 converts exactly"
        )]
        return Value::from(rounded as i64);
    }
    Value::from(rounded)
}

/// The metrics of a row.
fn metrics(row: &Value) -> Map<String, Value> {
    let fields: Vec<(&str, String)> = METRICS.iter().map(|m| (*m, format!("/{m}"))).collect();
    let pointers: Vec<(&str, &str)> = fields.iter().map(|(m, p)| (*m, p.as_str())).collect();
    pick(row, &pointers)
}

/// `current` with the `previous` metrics and the change from them.
fn compared(
    mut current: Map<String, Value>,
    previous: Option<&Map<String, Value>>,
) -> Map<String, Value> {
    let Some(previous) = previous else {
        return current;
    };
    let mut change = Map::new();
    for metric in METRICS {
        let now = current.get(metric).and_then(Value::as_f64);
        let then = previous.get(metric).and_then(Value::as_f64);
        if let (Some(now), Some(then)) = (now, then) {
            change.insert(metric.into(), number(now - then));
        }
    }
    current.insert("previous".into(), Value::Object(previous.clone()));
    current.insert("change".into(), Value::Object(change));
    current
}

/// The totals of a report with no dimensions: its one row, or zero
/// clicks and impressions when there was no data.
fn totals_of(answer: &Value) -> Map<String, Value> {
    array(answer, "rows").first().map_or_else(
        || {
            let mut zero = Map::new();
            zero.insert("clicks".into(), json!(0));
            zero.insert("impressions".into(), json!(0));
            zero
        },
        metrics,
    )
}

/// The key that joins a row with the same row of another period.
fn join_key(row: &Value) -> String {
    array(row, "keys")
        .iter()
        .map(|key| key.as_str().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\u{1f}")
}

/// Runs the report, its totals and, with `compareTo`, the same for the
/// period it is compared with.
pub fn query(
    api: &Api,
    transport: &mut impl Transport,
    input: &Query,
    now: i64,
) -> Result<ToolResponse, Failure> {
    let (mut report, compare, with_totals) = check(input, dates::today(now))?;
    report.site = wire::site(api, transport, input.site.as_deref())?;
    let url = api.webmasters(&format!(
        "{}/searchAnalytics/query",
        site_path(&report.site)
    ));
    let mut send = |body: &Value| wire::fetch(transport, post_json(url.clone(), body));
    let (start, end) = (report.start, report.end);
    let answer = send(&report.body(start, end, true, report.row_limit, report.start_row))?;
    let totals = if with_totals {
        Some(totals_of(&send(&report.body(start, end, false, 0, 0))?))
    } else {
        None
    };
    let previous_range = compare.map(|compare| match compare {
        Compare::PreviousPeriod => (start - (end - start + 1), start - 1),
        Compare::PreviousYear => (year_before(start), year_before(end)),
    });
    let mut previous_rows = HashMap::new();
    let mut previous_totals = None;
    if let Some((from, to)) = previous_range {
        let before = send(&report.body(from, to, true, MAX_ROWS, 0))?;
        for row in array(&before, "rows") {
            previous_rows.insert(join_key(row), metrics(row));
        }
        if with_totals {
            previous_totals = Some(totals_of(&send(&report.body(from, to, false, 0, 0))?));
        }
    }
    let names: Vec<String> = report
        .dimensions
        .iter()
        .map(|d| name_of(&api_name(d)))
        .collect();
    let rows: Vec<Value> = array(&answer, "rows")
        .iter()
        .map(|row| {
            let mut out = Map::new();
            for (name, key) in names.iter().zip(array(row, "keys")) {
                out.insert(name.clone(), key.clone());
            }
            let current = metrics(row);
            out.extend(compared(current, previous_rows.get(&join_key(row))));
            Value::Object(out)
        })
        .collect();
    let mut out = Map::new();
    out.insert("site".into(), json!(report.site));
    out.insert("startDate".into(), json!(format(start)));
    out.insert("endDate".into(), json!(format(end)));
    out.insert("dimensions".into(), json!(names));
    let full_page = u32::try_from(rows.len()).is_ok_and(|n| n == report.row_limit);
    out.insert("rowCount".into(), json!(rows.len()));
    out.insert("rows".into(), Value::Array(rows));
    if full_page {
        out.insert(
            "nextStartRow".into(),
            json!(report.start_row + report.row_limit),
        );
    }
    if let Some(totals) = totals {
        out.insert(
            "totals".into(),
            Value::Object(compared(totals, previous_totals.as_ref())),
        );
    }
    if let Some((from, to)) = previous_range {
        out.insert(
            "comparedWith".into(),
            json!({ "startDate": format(from), "endDate": format(to) }),
        );
    }
    out.extend(pick(
        &answer,
        &[
            ("aggregation", "/responseAggregationType"),
            ("firstIncompleteDate", "/metadata/firstIncompleteDate"),
            ("firstIncompleteHour", "/metadata/firstIncompleteHour"),
        ],
    ));
    structured(&Value::Object(out))
}
