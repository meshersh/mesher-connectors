// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `getOverview`, `getReport` and `listReports`.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::period::{Period, When, iso_day};
use crate::value::{self, Kind, pick, pick_map};
use crate::{Client, Id, Params, invalid, params, upstream};

/// The most rows one `getReport` call asks for.
const MAX_LIMIT: u32 = 10_000;

/// The rows `getReport` gives unless asked for more.
const DEFAULT_LIMIT: u32 = 100;

/// Parameters `getReport` sets itself, which `parameters` may not change.
const RESERVED: [&str; 18] = [
    "module",
    "method",
    "format",
    "token_auth",
    "force_api_session",
    "idSite",
    "period",
    "date",
    "segment",
    "apiModule",
    "apiAction",
    "format_metrics",
    "hideMetricsDoc",
    "showTimer",
    "filter_limit",
    "filter_offset",
    "filter_sort_column",
    "filter_sort_order",
];

/// The parameters a shortcut sets.
type Fixed = &'static [(&'static str, &'static str)];

/// Report names `getReport` takes for `Module.action`, with the parameters
/// each one sets.
pub(crate) const SHORTCUTS: [(&str, &str, Fixed); 34] = [
    ("visitsSummary", "VisitsSummary.get", &[]),
    ("pages", "Actions.getPageUrls", &[]),
    ("pageTitles", "Actions.getPageTitles", &[]),
    ("entryPages", "Actions.getEntryPageUrls", &[]),
    ("exitPages", "Actions.getExitPageUrls", &[]),
    ("outlinks", "Actions.getOutlinks", &[]),
    ("downloads", "Actions.getDownloads", &[]),
    ("siteSearchKeywords", "Actions.getSiteSearchKeywords", &[]),
    ("channels", "Referrers.getReferrerType", &[]),
    ("referrers", "Referrers.getAll", &[]),
    ("websites", "Referrers.getWebsites", &[]),
    ("searchEngines", "Referrers.getSearchEngines", &[]),
    ("keywords", "Referrers.getKeywords", &[]),
    ("campaigns", "Referrers.getCampaigns", &[]),
    ("socials", "Referrers.getSocials", &[]),
    ("countries", "UserCountry.getCountry", &[]),
    ("regions", "UserCountry.getRegion", &[]),
    ("cities", "UserCountry.getCity", &[]),
    ("languages", "UserLanguage.getLanguage", &[]),
    ("deviceTypes", "DevicesDetection.getType", &[]),
    ("browsers", "DevicesDetection.getBrowsers", &[]),
    ("operatingSystems", "DevicesDetection.getOsFamilies", &[]),
    (
        "visitsByHour",
        "VisitTime.getVisitInformationPerLocalTime",
        &[],
    ),
    ("visitsByDayOfWeek", "VisitTime.getByDayOfWeek", &[]),
    ("newVsReturning", "VisitFrequency.get", &[]),
    ("eventCategories", "Events.getCategory", &[]),
    ("eventActions", "Events.getAction", &[]),
    ("eventNames", "Events.getName", &[]),
    ("goals", "Goals.get", &[]),
    ("ecommerce", "Goals.get", &[("idGoal", "ecommerceOrder")]),
    ("products", "Goals.getItemsName", &[]),
    ("productSkus", "Goals.getItemsSku", &[]),
    ("productCategories", "Goals.getItemsCategory", &[]),
    (
        "abandonedCartProducts",
        "Goals.getItemsName",
        &[("abandonedCarts", "1")],
    ),
];

/// `getOverview`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct OverviewInput {
    site_id: Option<Id>,
    period: Option<Period>,
    date: Option<String>,
    segment: Option<String>,
    compare: Option<bool>,
}

/// A period's visits, pageviews, conversions and revenue, beside the
/// period before.
pub(crate) fn get_overview(
    client: &mut Client<'_, impl Transport>,
    input: &OverviewInput,
) -> Result<ToolResponse, Failure> {
    let when = When::new(input.period, input.date.as_deref())?;
    when.single()?;
    let segment = segment_of(input.segment.as_deref());
    let site = client.site(input.site_id.as_ref())?;
    let today = if when.is_relative() {
        site_today(client, site, segment.as_deref())?
    } else {
        0
    };
    let (current, previous) = when.window(today)?;
    let compare = input.compare.unwrap_or(true);
    let mut windows = vec![&current];
    if compare {
        windows.push(&previous);
    }
    let mut calls = vec![(
        "SitesManager.getSiteFromId",
        params([("idSite", site.to_string())]),
    )];
    for window in &windows {
        let mut base = params([("idSite", site.to_string())]);
        base.extend(window.params());
        if let Some(segment) = &segment {
            base.push(("segment".to_owned(), segment.clone()));
        }
        base.push(("format_metrics".to_owned(), "0".to_owned()));
        let mut ecommerce = base.clone();
        ecommerce.push(("idGoal".to_owned(), "ecommerceOrder".to_owned()));
        calls.extend([
            ("VisitsSummary.get", base.clone()),
            ("Actions.get", base.clone()),
            ("Goals.get", base),
            ("Goals.get", ecommerce),
        ]);
    }
    let answers = client.bulk(&calls)?;
    let info = &answers[0];
    let shop = value::flag(&info["ecommerce"]);
    let current_kpis = kpis(&answers[1..5], shop);
    let (previous_kpis, change) = if compare {
        let before = kpis(&answers[5..9], shop);
        let change = change(&current_kpis, &before);
        (Value::Object(before), change)
    } else {
        (Value::Null, Value::Null)
    };
    let mut out = json!({
        "siteId": site,
        "siteName": value::text(&info["name"]),
        "currency": value::text(&info["currency"]),
        "period": current.period.as_str(),
        "date": current.date,
    });
    if compare {
        out["previousDate"] = Value::String(previous.date.clone());
    }
    if let Some(segment) = segment {
        out["segment"] = Value::String(segment);
    }
    out["current"] = Value::Object(current_kpis);
    out["previous"] = previous_kpis;
    out["change"] = change;
    structured(&out)
}

/// The site's today, in days since the epoch, as Matomo counts it in the
/// site's time zone.
fn site_today(
    client: &mut Client<'_, impl Transport>,
    site: u64,
    segment: Option<&str>,
) -> Result<i64, Failure> {
    let mut query = params([
        ("idSite", site.to_string()),
        ("period", "day".to_owned()),
        ("date", "last1".to_owned()),
        ("columns", "nb_visits".to_owned()),
    ]);
    if let Some(segment) = segment {
        query.push(("segment".to_owned(), segment.to_owned()));
    }
    let days = client.call("VisitsSummary.get", &query)?;
    days.as_object()
        .and_then(|days| days.keys().next())
        .and_then(|day| iso_day(day))
        .ok_or_else(|| upstream("no date for today"))
}

/// The overview's figures from the answers of `VisitsSummary.get`,
/// `Actions.get`, `Goals.get` and its ecommerce orders; the ecommerce
/// figures only for a shop.
fn kpis(answers: &[Value], shop: bool) -> Map<String, Value> {
    let mut out = Map::new();
    let parts = [
        pick_map(
            &answers[0],
            &[
                ("nb_visits", "visits", Kind::Int),
                ("nb_uniq_visitors", "uniqueVisitors", Kind::Int),
                ("nb_users", "users", Kind::Int),
                ("nb_actions", "actions", Kind::Int),
                ("nb_actions_per_visit", "actionsPerVisit", Kind::Float),
                ("avg_time_on_site", "avgTimeOnSiteSeconds", Kind::Float),
                ("bounce_rate", "bounceRate", Kind::Float),
                ("nb_visits_converted", "convertedVisits", Kind::Int),
            ],
        ),
        pick_map(
            &answers[1],
            &[
                ("nb_pageviews", "pageviews", Kind::Int),
                ("nb_uniq_pageviews", "uniquePageviews", Kind::Int),
                ("nb_downloads", "downloads", Kind::Int),
                ("nb_outlinks", "outlinks", Kind::Int),
                ("nb_searches", "siteSearches", Kind::Int),
            ],
        ),
        pick_map(
            &answers[2],
            &[
                ("nb_conversions", "conversions", Kind::Int),
                ("conversion_rate", "conversionRate", Kind::Float),
                ("revenue", "revenue", Kind::Float),
            ],
        ),
    ];
    for part in parts {
        out.extend(part);
    }
    if shop {
        out.extend(pick_map(
            &answers[3],
            &[
                ("nb_conversions", "ecommerceOrders", Kind::Int),
                ("revenue", "ecommerceRevenue", Kind::Float),
                ("avg_order_revenue", "averageOrderValue", Kind::Float),
                ("items", "itemsSold", Kind::Int),
                ("conversion_rate", "ecommerceConversionRate", Kind::Float),
            ],
        ));
    }
    out
}

/// How much each figure changed, as a fraction of the one before (0.25 is
/// 25 % more); `null` where the one before was 0 or missing.
fn change(current: &Map<String, Value>, before: &Map<String, Value>) -> Value {
    let mut out = Map::new();
    for (key, now) in current {
        let then = before.get(key).and_then(Value::as_f64);
        let ratio = match (now.as_f64(), then) {
            (Some(now), Some(then)) if then != 0.0 => {
                Value::from(((now - then) / then * 10_000.0).round() / 10_000.0)
            }
            _ => Value::Null,
        };
        out.insert(key.clone(), ratio);
    }
    Value::Object(out)
}

/// `getReport`'s input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ReportInput {
    site_id: Option<Id>,
    report: String,
    period: Option<Period>,
    date: Option<String>,
    segment: Option<String>,
    limit: Option<u32>,
    offset: Option<u32>,
    sort_by: Option<String>,
    sort_order: Option<SortOrder>,
    search: Option<String>,
    flat: Option<bool>,
    parameters: Option<Map<String, Value>>,
}

/// Which way rows are sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SortOrder {
    Asc,
    Desc,
}

/// Any report, by shortcut or `Module.action`, as rows.
pub(crate) fn get_report(
    client: &mut Client<'_, impl Transport>,
    input: &ReportInput,
) -> Result<ToolResponse, Failure> {
    let (module, action, fixed) = report_of(&input.report)?;
    let when = When::new(input.period, input.date.as_deref())?;
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_LIMIT}")));
    }
    let extra = extra_params(input.parameters.as_ref())?;
    let segment = segment_of(input.segment.as_deref());
    let site = client.site(input.site_id.as_ref())?;
    let mut query = params([
        ("idSite", site.to_string()),
        ("apiModule", module.clone()),
        ("apiAction", action.clone()),
    ]);
    query.extend(when.params());
    if let Some(segment) = &segment {
        query.push(("segment".to_owned(), segment.clone()));
    }
    query.extend(params([
        ("format_metrics", "0".to_owned()),
        ("hideMetricsDoc", "1".to_owned()),
        ("showTimer", "0".to_owned()),
        ("filter_limit", limit.to_string()),
    ]));
    let offset = input.offset.unwrap_or(0);
    if offset > 0 {
        query.push(("filter_offset".to_owned(), offset.to_string()));
    }
    if let Some(column) = input.sort_by.as_deref().map(str::trim) {
        query.push(("filter_sort_column".to_owned(), column.to_owned()));
        let order = input.sort_order.unwrap_or(SortOrder::Desc);
        let order = if order == SortOrder::Asc {
            "asc"
        } else {
            "desc"
        };
        query.push(("filter_sort_order".to_owned(), order.to_owned()));
    }
    if let Some(pattern) = &input.search {
        query.push(("filter_pattern".to_owned(), pattern.clone()));
    }
    if input.flat == Some(true) {
        query.push(("flat".to_owned(), "1".to_owned()));
    }
    query.extend(
        fixed
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned())),
    );
    query.extend(extra);
    let report = client.call("API.getProcessedReport", &query)?;
    let rows = rows(&report["reportData"], &report["reportMetadata"]);
    let metadata = &report["metadata"];
    let mut out = json!({
        "siteId": site,
        "report": format!("{module}.{action}"),
        "name": value::text(&metadata["name"]),
        "period": when.period.as_str(),
        "date": when.date,
        "prettyDate": value::text(&report["prettyDate"]),
    });
    if let Some(dimension) = metadata.get("dimension").filter(|d| d.is_string()) {
        out["dimension"] = dimension.clone();
    }
    if let Some(segment) = segment {
        out["segment"] = Value::String(segment);
    }
    out["columns"] = object_or_empty(&report["columns"]);
    out["metricTypes"] = object_or_empty(&metadata["metricTypes"]);
    out["rowCount"] = Value::from(rows.len());
    if rows.len() == usize::try_from(limit).unwrap_or(usize::MAX) {
        out["nextOffset"] = Value::from(offset + limit);
    }
    out["rows"] = Value::Array(rows);
    out["totals"] = match &report["reportTotal"] {
        Value::Object(totals) if !totals.is_empty() => Value::Object(totals.clone()),
        _ => Value::Null,
    };
    structured(&out)
}

/// The module, action and fixed parameters `report` names.
fn report_of(report: &str) -> Result<(String, String, Fixed), Failure> {
    let report = report.trim();
    if let Some((_, method, fixed)) = SHORTCUTS.iter().find(|(name, ..)| *name == report) {
        let (module, action) = method.split_once('.').unwrap_or_default();
        return Ok((module.to_owned(), action.to_owned(), fixed));
    }
    let word = |part: &str| {
        !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    match report.split_once('.') {
        Some((module, action)) if word(module) && word(action) => {
            Ok((module.to_owned(), action.to_owned(), &[]))
        }
        _ => Err(invalid(format!(
            "report {report:?} is neither Module.action (listReports lists them) nor one of: {}",
            SHORTCUTS
                .iter()
                .map(|(name, ..)| *name)
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// `parameters` as API parameters: names of letters, digits and `_`,
/// values text, numbers or flags, none `getReport` sets itself.
fn extra_params(parameters: Option<&Map<String, Value>>) -> Result<Params, Failure> {
    let mut out = Params::new();
    for (key, given) in parameters.into_iter().flatten() {
        let named = !key.is_empty()
            && key.len() <= 64
            && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !named || RESERVED.contains(&key.as_str()) {
            return Err(invalid(format!(
                "parameters may not set {key:?}: give it as its own field, or a report \
                 parameter such as idGoal, idDimension, idCustomReport or idSubtable"
            )));
        }
        let text = match given {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(flag) => if *flag { "1" } else { "0" }.to_owned(),
            other => {
                return Err(invalid(format!(
                    "parameters.{key} must be text, a number or a flag, not {other}"
                )));
            }
        };
        out.push((key.clone(), text));
    }
    Ok(out)
}

/// A segment definition, or none when blank.
fn segment_of(segment: Option<&str>) -> Option<String> {
    segment
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// `value` when it is an object, else `{}`.
fn object_or_empty(value: &Value) -> Value {
    if value.is_object() {
        value.clone()
    } else {
        json!({})
    }
}

/// A processed report's rows, each with its `segment`, `url` and
/// `idSubtable` when Matomo gives them; a report over several periods tags
/// each row with its `period`.
fn rows(data: &Value, metadata: &Value) -> Vec<Value> {
    match data {
        Value::Array(rows) => table(rows, metadata, None),
        Value::Object(map)
            if !map.is_empty() && map.values().all(|v| v.is_array() || v.is_object()) =>
        {
            let mut out = Vec::new();
            for (period, part) in map {
                match part {
                    Value::Array(rows) => out.extend(table(rows, &metadata[period], Some(period))),
                    single => out.extend(table(
                        std::slice::from_ref(single),
                        &Value::Null,
                        Some(period),
                    )),
                }
            }
            out
        }
        Value::Object(map) if !map.is_empty() => vec![data.clone()],
        _ => Vec::new(),
    }
}

/// The rows of one table, with their metadata.
fn table(rows: &[Value], metadata: &Value, period: Option<&String>) -> Vec<Value> {
    rows.iter()
        .enumerate()
        .map(|(at, row)| {
            let mut out = Map::new();
            if let Some(period) = period {
                out.insert("period".to_owned(), Value::String(period.clone()));
            }
            out.extend(row.as_object().cloned().unwrap_or_default());
            out.extend(pick_map(
                &metadata[at],
                &[
                    ("segment", "segment", Kind::Text),
                    ("url", "url", Kind::Text),
                    ("idsubdatatable", "idSubtable", Kind::Int),
                ],
            ));
            Value::Object(out)
        })
        .collect()
}

/// `listReports`' input.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ListReportsInput {
    site_id: Option<Id>,
    search: Option<String>,
    category: Option<String>,
}

/// The reports a site has: what `getReport` takes, with their metrics and
/// parameters.
pub(crate) fn list_reports(
    client: &mut Client<'_, impl Transport>,
    input: &ListReportsInput,
) -> Result<ToolResponse, Failure> {
    let site = client.site(input.site_id.as_ref())?;
    let reports = client.call(
        "API.getReportMetadata",
        &params([
            ("idSite", site.to_string()),
            ("hideMetricsDoc", "1".to_owned()),
        ]),
    )?;
    let search = input.search.as_deref().map(str::to_lowercase);
    let category = input.category.as_deref().map(str::to_lowercase);
    let mut out = Vec::new();
    for report in value::list(&reports) {
        let module = value::text(&report["module"]);
        let action = value::text(&report["action"]);
        let name = value::text(&report["name"]);
        let in_category = value::text(&report["category"]);
        let method = format!("{module}.{action}");
        let haystack = format!("{name} {method} {in_category}").to_lowercase();
        if search
            .as_ref()
            .is_some_and(|s| !haystack.contains(s.as_str()))
            || category
                .as_ref()
                .is_some_and(|c| !in_category.to_lowercase().contains(c.as_str()))
        {
            continue;
        }
        let mut metrics: Vec<String> = Vec::new();
        for key in ["metrics", "processedMetrics"] {
            if let Value::Object(found) = &report[key] {
                metrics.extend(found.keys().cloned());
            }
        }
        let mut entry = pick(
            &report,
            &[
                ("name", "name", Kind::Text),
                ("category", "category", Kind::Text),
                ("subcategory", "subcategory", Kind::Text),
                ("dimension", "dimension", Kind::Text),
            ],
        );
        entry["report"] = Value::String(method.clone());
        if let Some((shortcut, ..)) = SHORTCUTS
            .iter()
            .find(|(_, target, fixed)| *target == method && fixed.is_empty())
            && report.get("parameters").is_none_or(Value::is_null)
        {
            entry["shortcut"] = Value::String((*shortcut).to_owned());
        }
        entry["metrics"] = json!(metrics);
        if let Some(found) = report.get("parameters").filter(|p| p.is_object()) {
            entry["parameters"] = found.clone();
        }
        out.push(entry);
    }
    structured(&json!({ "siteId": site, "count": out.len(), "reports": out }))
}
