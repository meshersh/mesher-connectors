// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The `/reports` routes: sales and downloads, revenue, subscriptions, ad
//! revenue, ad spend, payments, estimates, usage and ratings, as one tool
//! whose nested answers become rows.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Client, Query, bounded, countries, invalid, joined, number, push, report_day};

/// The report `getReport` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Report {
    Sales,
    Revenue,
    Subscriptions,
    AdRevenue,
    AdSpend,
    Payments,
    Estimates,
    Usage,
    Ratings,
}

impl Report {
    /// The report's name in the tool.
    fn as_str(self) -> &'static str {
        match self {
            Self::Sales => "sales",
            Self::Revenue => "revenue",
            Self::Subscriptions => "subscriptions",
            Self::AdRevenue => "adRevenue",
            Self::AdSpend => "adSpend",
            Self::Payments => "payments",
            Self::Estimates => "estimates",
            Self::Usage => "usage",
            Self::Ratings => "ratings",
        }
    }

    /// The report's route.
    fn path(self) -> &'static str {
        match self {
            Self::Sales => "reports/sales",
            Self::Revenue => "reports/revenue",
            Self::Subscriptions => "reports/subscriptions",
            Self::AdRevenue => "reports/ads",
            Self::AdSpend => "reports/adspend",
            Self::Payments => "reports/payments",
            Self::Estimates => "reports/estimates",
            Self::Usage => "reports/usage",
            Self::Ratings => "reports/ratings",
        }
    }

    /// What the report can be broken down by.
    fn pivots(self) -> &'static [Pivot] {
        use Pivot::{Country, Date, Device, Network, Product, State, Store, Storefront, Type};
        match self {
            Self::Sales => &[Product, Country, Date, Store, Storefront, Device, State],
            Self::Revenue | Self::Subscriptions | Self::Estimates => {
                &[Product, Country, Date, Store, Storefront]
            }
            Self::AdRevenue | Self::AdSpend => {
                &[Product, Country, Date, Store, Storefront, Network]
            }
            Self::Payments => &[Product, Country, Date, Store, Storefront, Type],
            Self::Usage => &[Network, Product, Country, Date],
            Self::Ratings => &[Product, Country, Date],
        }
    }

    /// How the report's `countries` parameter separates codes.
    fn country_separator(self) -> &'static str {
        match self {
            Self::Usage | Self::Ratings => ",",
            _ => ";",
        }
    }
}

/// A breakdown of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Pivot {
    Product,
    Country,
    Date,
    Store,
    Storefront,
    Network,
    Device,
    State,
    Type,
}

impl Pivot {
    /// Its name, in the tool and in Appfigures' `group_by`.
    fn as_str(self) -> &'static str {
        match self {
            Self::Product => "product",
            Self::Country => "country",
            Self::Date => "date",
            Self::Store => "store",
            Self::Storefront => "storefront",
            Self::Network => "network",
            Self::Device => "device",
            Self::State => "state",
            Self::Type => "type",
        }
    }
}

/// How dates are grouped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Granularity {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Granularity {
    /// Its name, in the tool and in Appfigures.
    fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
        }
    }
}

/// `getReport`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetReportInput {
    report: Report,
    start: Option<String>,
    end: Option<String>,
    group_by: Option<Vec<Pivot>>,
    granularity: Option<Granularity>,
    products: Option<Vec<u64>>,
    countries: Option<Vec<String>>,
    networks: Option<Vec<String>>,
    financial: Option<bool>,
    include_inapps: Option<bool>,
    max_rows: Option<u32>,
}

/// Leaf fields that repeat a row's group (or the whole product), left out
/// of its metrics.
const GROUP_FIELDS: [&str; 10] = [
    "product",
    "product_id",
    "date",
    "iso",
    "country",
    "storefront",
    "store",
    "network",
    "device",
    "state",
];

/// One report over a period, broken down as asked: each row's `group`
/// names its product, country, date… and `metrics` holds the report's
/// figures for it.
pub(crate) fn get_report(
    client: &mut Client<'_, impl Transport>,
    input: &GetReportInput,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let report = input.report;
    let max_rows = bounded("maxRows", input.max_rows, 1000, 1, 10_000)?;
    let levels = levels(input)?;
    let financial = input.financial == Some(true);
    let mut query = Query::new();
    if !levels.is_empty() {
        let names = levels
            .iter()
            .map(|pivot| pivot.as_str())
            .collect::<Vec<_>>();
        push(&mut query, "group_by", names.join(","));
    }
    let start = input
        .start
        .as_deref()
        .map(|start| report_day("start", start, today))
        .transpose()?;
    let end = input
        .end
        .as_deref()
        .map(|end| report_day("end", end, today))
        .transpose()?;
    if let Some(start) = &start {
        push(&mut query, "start_date", start.clone());
    }
    if let Some(end) = &end {
        push(&mut query, "end_date", end.clone());
    }
    let granularity = if financial {
        Some(Granularity::Monthly)
    } else {
        input.granularity
    };
    if let Some(granularity) = granularity {
        push(&mut query, "granularity", granularity.as_str());
    }
    if let Some(products) = input.products.as_deref().filter(|ids| !ids.is_empty()) {
        push(&mut query, "products", joined(products, ","));
    }
    if let Some(codes) = input.countries.as_deref().filter(|codes| !codes.is_empty()) {
        push(
            &mut query,
            "countries",
            countries(codes, report.country_separator())?,
        );
    }
    if let Some(networks) = &input.networks {
        push(&mut query, "networks", networks.join(","));
    }
    if financial {
        push(&mut query, "dataset", "financial");
    }
    if input.include_inapps == Some(true) {
        push(&mut query, "include_inapps", "true");
    }
    let answer = client.get(report.path(), &query)?;
    let mut rows = Vec::new();
    let mut total = 0;
    flatten(
        &answer,
        &levels,
        &Map::new(),
        &mut rows,
        &mut total,
        max_rows as usize,
    );
    let mut out = json!({
        "report": report.as_str(),
        "groupBy": levels.iter().map(|pivot| pivot.as_str()).collect::<Vec<_>>(),
        "rowCount": total,
        "truncated": total > rows.len(),
        "rows": rows,
    });
    if let Some(start) = start {
        out["start"] = start.into();
    }
    if let Some(end) = end {
        out["end"] = end.into();
    }
    if let Some(granularity) = granularity {
        out["granularity"] = granularity.as_str().into();
    }
    structured(&out)
}

/// The breakdowns `input` asks for, outermost first (usage always by
/// network first), once its options are checked against the report.
///
/// # Errors
///
/// [`Failure::Connector`] for a breakdown or option the report does not
/// take.
fn levels(input: &GetReportInput) -> Result<Vec<Pivot>, Failure> {
    let report = input.report;
    let mut levels = Vec::new();
    for pivot in input.group_by.iter().flatten() {
        if !report.pivots().contains(pivot) {
            let allowed = report
                .pivots()
                .iter()
                .map(|pivot| pivot.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(invalid(format!(
                "the {} report cannot be grouped by {}: use {allowed}",
                report.as_str(),
                pivot.as_str()
            )));
        }
        if levels.contains(pivot) {
            return Err(invalid(format!("groupBy names {} twice", pivot.as_str())));
        }
        levels.push(*pivot);
    }
    if report == Report::Usage && !levels.contains(&Pivot::Network) {
        levels.insert(0, Pivot::Network);
    }
    let financial = input.financial == Some(true);
    if financial && report != Report::Sales {
        return Err(invalid("financial goes with the sales report only"));
    }
    if levels.contains(&Pivot::State) && !financial {
        return Err(invalid("grouping by state needs financial: true"));
    }
    if financial
        && input
            .granularity
            .is_some_and(|given| given != Granularity::Monthly)
    {
        return Err(invalid(
            "financial reports are monthly: leave granularity out or make it monthly",
        ));
    }
    if input.networks.is_some()
        && !matches!(report, Report::AdRevenue | Report::AdSpend | Report::Usage)
    {
        return Err(invalid(
            "networks go with the adRevenue, adSpend and usage reports",
        ));
    }
    if input.include_inapps == Some(true)
        && !matches!(report, Report::Sales | Report::Subscriptions)
    {
        return Err(invalid(
            "includeInapps goes with the sales and subscriptions reports",
        ));
    }
    Ok(levels)
}

/// Walks a report nested by `levels` (one object level per pivot), adding
/// a row for each leaf object under its `group`; keeps at most `max` rows
/// and counts them all in `total`. Anything but an object holds no row.
fn flatten(
    value: &Value,
    levels: &[Pivot],
    group: &Map<String, Value>,
    rows: &mut Vec<Value>,
    total: &mut usize,
    max: usize,
) {
    let Value::Object(map) = value else {
        return;
    };
    if let Some((pivot, rest)) = levels.split_first()
        && map.values().all(Value::is_object)
    {
        for (key, child) in map {
            let mut group = group.clone();
            group.insert(pivot.as_str().to_owned(), key.clone().into());
            flatten(child, rest, &group, rows, total, max);
        }
        return;
    }
    *total += 1;
    if rows.len() < max {
        rows.push(row(map, group));
    }
}

/// A leaf as a row: its group (with the product's name and the country's
/// when the leaf has them) and its figures.
fn row(fields: &Map<String, Value>, group: &Map<String, Value>) -> Value {
    let mut group = group.clone();
    if group.contains_key("product")
        && let Some(name) = fields
            .get("product")
            .and_then(|product| product.get("name"))
    {
        group.insert("productName".to_owned(), name.clone());
    }
    if group.contains_key("country")
        && let Some(name) = fields.get("country").filter(|name| name.is_string())
    {
        group.insert("countryName".to_owned(), name.clone());
    }
    let metrics = fields
        .iter()
        .filter(|(key, _)| !GROUP_FIELDS.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), number(value)))
        .collect::<Map<_, _>>();
    json!({ "group": group, "metrics": metrics })
}
