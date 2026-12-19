// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! The sites a key reaches, real-time visitors (Now API) and the historical
//! trends and ecommerce reports (Trends and Ecommerce APIs).
//!
//! GoSquared answers several functions of one API in one request
//! (`now/v3/overview,pages`), each under its own name, with per-function
//! parameters written `pages:limit`. Its campaign dimensions
//! (`campaign_source`…) cannot be combined, so each is a request of its own.

use mesher_connectors_kit::{Failure, Transport, structured};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Client, Query, bounded, compact, invalid, items, query, range, sections};

/// The most points of a report's timeline.
const MAX_POINTS: &str = "0,1000";

/// `listSites`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ListSites {}

/// The sites (projects) the key owns or was given.
pub(crate) fn list_sites(
    client: &mut Client<'_, impl Transport>,
    _args: &ListSites,
) -> Result<mesher_sdk::ToolResponse, Failure> {
    let sites = client.get(
        "account/v1/sites",
        None,
        &query([("presenter", "flat".to_owned())]),
    )?;
    let sites: Vec<Value> = items(&sites).iter().map(site_row).collect();
    structured(&json!({ "count": sites.len(), "sites": sites }))
}

/// One site of `account/v1/sites`, as `listSites` answers it.
fn site_row(site: &Value) -> Value {
    compact(json!({
        "siteToken": site["site_token"],
        "name": site["name"],
        "domain": site["domain"],
        "url": site["url"],
        "timezone": site["timezone"],
        "currency": site["currency"],
        "addedAt": site["date_added"],
    }))
}

/// A part of the real-time dashboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Section {
    Overview,
    Pages,
    Sources,
    Visitors,
    Countries,
    Browsers,
    Platforms,
    Languages,
    Organisations,
    Campaigns,
    Engagement,
    TimeSeries,
}

impl Section {
    /// The Now API's function.
    fn name(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Pages => "pages",
            Self::Sources => "sources",
            Self::Visitors => "visitors",
            Self::Countries => "countries",
            Self::Browsers => "browsers",
            Self::Platforms => "platforms",
            Self::Languages => "languages",
            Self::Organisations => "organisations",
            Self::Campaigns => "campaigns",
            Self::Engagement => "engagement",
            Self::TimeSeries => "timeSeries",
        }
    }

    /// Whether it is a list that `limit` cuts.
    fn listed(self) -> bool {
        !matches!(self, Self::Overview | Self::Engagement | Self::TimeSeries)
    }
}

/// Which visitors `visitors` lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum VisitorsMode {
    All,
    Tagged,
    Returning,
}

impl VisitorsMode {
    /// As the API spells it.
    fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Tagged => "tagged",
            Self::Returning => "returning",
        }
    }
}

/// `getRealtime`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetRealtime {
    site_token: Option<String>,
    sections: Option<Vec<Section>>,
    limit: Option<u32>,
    visitors_mode: Option<VisitorsMode>,
}

/// The sections of the real-time dashboard asked for, in one request.
pub(crate) fn get_realtime(
    client: &mut Client<'_, impl Transport>,
    args: &GetRealtime,
) -> Result<mesher_sdk::ToolResponse, Failure> {
    let (path, params, names) = realtime_request(args)?;
    let site = client.site(args.site_token.as_deref())?;
    let body = client.get(&path, Some(&site), &params)?;
    let mut out = Map::from_iter([("siteToken".to_owned(), Value::String(site))]);
    out.extend(sections(body, &names));
    structured(&compact(Value::Object(out)))
}

/// The path, query and function names of a `getRealtime` request.
///
/// # Errors
///
/// [`Failure::Connector`] for no section, a limit out of range or a
/// visitors mode without the visitors section.
fn realtime_request(args: &GetRealtime) -> Result<(String, Query, Vec<&'static str>), Failure> {
    let given = args.sections.clone().unwrap_or_else(|| {
        vec![
            Section::Overview,
            Section::Pages,
            Section::Sources,
            Section::Visitors,
        ]
    });
    let mut chosen: Vec<Section> = Vec::new();
    for section in given {
        if !chosen.contains(&section) {
            chosen.push(section);
        }
    }
    if chosen.is_empty() {
        return Err(invalid(
            "sections is empty: name at least one, such as overview or pages",
        ));
    }
    let limit = bounded("limit", args.limit, 10, 1, 100)?;
    let mut params = Query::new();
    for section in chosen.iter().filter(|section| section.listed()) {
        params.push((format!("{}:limit", section.name()), format!("0,{limit}")));
    }
    if let Some(mode) = args.visitors_mode {
        if !chosen.contains(&Section::Visitors) {
            return Err(invalid("visitorsMode needs the visitors section"));
        }
        params.push(("visitors:visitorsMode".to_owned(), mode.name().to_owned()));
    }
    let names: Vec<&'static str> = chosen.iter().map(|section| section.name()).collect();
    Ok((format!("now/v3/{}", names.join(",")), params, names))
}

/// A report's breakdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Dimension {
    Pages,
    Paths,
    Sources,
    Countries,
    Browsers,
    Os,
    Languages,
    Organisations,
    Screens,
    Events,
    Products,
    Categories,
    Transactions,
    CampaignSources,
    CampaignMediums,
    CampaignNames,
    CampaignContents,
    CampaignTerms,
}

impl Dimension {
    /// The name the agent gives it, and the API's function.
    fn names(self) -> (&'static str, &'static str) {
        match self {
            Self::Pages => ("pages", "page"),
            Self::Paths => ("paths", "path1"),
            Self::Sources => ("sources", "sources"),
            Self::Countries => ("countries", "country"),
            Self::Browsers => ("browsers", "browser"),
            Self::Os => ("os", "os"),
            Self::Languages => ("languages", "language"),
            Self::Organisations => ("organisations", "organisation"),
            Self::Screens => ("screens", "screenDimensions"),
            Self::Events => ("events", "event"),
            Self::Products => ("products", "product"),
            Self::Categories => ("categories", "category"),
            Self::Transactions => ("transactions", "transaction"),
            Self::CampaignSources => ("campaignSources", "campaign_source"),
            Self::CampaignMediums => ("campaignMediums", "campaign_medium"),
            Self::CampaignNames => ("campaignNames", "campaign_name"),
            Self::CampaignContents => ("campaignContents", "campaign_content"),
            Self::CampaignTerms => ("campaignTerms", "campaign_term"),
        }
    }

    /// Whether GoSquared cannot combine it with other functions.
    fn alone(self) -> bool {
        self.names().1.starts_with("campaign_")
    }
}

/// How a report's timeline is cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Interval {
    Hour,
    Day,
    Month,
}

impl Interval {
    /// As the API spells it.
    fn name(self) -> &'static str {
        match self {
            Self::Hour => "hour",
            Self::Day => "day",
            Self::Month => "month",
        }
    }
}

/// A source type `sources` can be cut to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SourceType {
    Site,
    Social,
    Organic,
    Internal,
}

impl SourceType {
    /// As the API spells it.
    fn name(self) -> &'static str {
        match self {
            Self::Site => "site",
            Self::Social => "social",
            Self::Organic => "organic",
            Self::Internal => "internal",
        }
    }
}

/// Which report: web analytics or the shop's sales.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Trends,
    Ecommerce,
}

impl Kind {
    /// The API's path.
    fn path(self) -> &'static str {
        match self {
            Self::Trends => "trends/v2",
            Self::Ecommerce => "ecommerce/v1",
        }
    }

    /// The breakdowns when none are named.
    fn default_dimensions(self) -> Vec<Dimension> {
        match self {
            Self::Trends => vec![Dimension::Pages, Dimension::Sources],
            Self::Ecommerce => vec![Dimension::Products, Dimension::Categories],
        }
    }

    /// Whether the report has `dimension`.
    fn has(self, dimension: Dimension) -> bool {
        match self {
            Self::Trends => true,
            Self::Ecommerce => matches!(
                dimension,
                Dimension::Products
                    | Dimension::Categories
                    | Dimension::Transactions
                    | Dimension::Sources
                    | Dimension::Countries
                    | Dimension::Browsers
                    | Dimension::Os
                    | Dimension::Languages
            ),
        }
    }
}

/// `getTrends`' and `getEcommerce`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct Report {
    site_token: Option<String>,
    from: Option<String>,
    to: Option<String>,
    interval: Option<Interval>,
    dimensions: Option<Vec<Dimension>>,
    limit: Option<u32>,
    offset: Option<u32>,
    source_type: Option<SourceType>,
}

/// The requests of a report: the combined one's path and query, then each
/// dimension asked for with the path and query of the request that holds
/// it (`None` for the combined one).
struct Plan {
    path: String,
    params: Query,
    names: Vec<&'static str>,
    dimensions: Vec<(Dimension, Option<(String, Query)>)>,
}

/// A period's timeline and breakdowns, from the trends or the ecommerce
/// report.
pub(crate) fn get_report(
    client: &mut Client<'_, impl Transport>,
    args: &Report,
    kind: Kind,
    today: i64,
) -> Result<mesher_sdk::ToolResponse, Failure> {
    let plan = plan(args, kind, today)?;
    let site = client.site(args.site_token.as_deref())?;
    let body = client.get(&plan.path, Some(&site), &plan.params)?;
    let mut combined = sections(body, &plan.names);
    let aggregate = combined.remove("aggregate").unwrap_or_default();
    let mut dimensions = Map::new();
    for (dimension, alone) in plan.dimensions {
        let (key, function) = dimension.names();
        let answer = match alone {
            Some((path, params)) => client.get(&path, Some(&site), &params)?,
            None => combined.remove(function).unwrap_or_default(),
        };
        dimensions.insert(key.to_owned(), breakdown(answer));
    }
    let mut out = Map::from_iter([("siteToken".to_owned(), Value::String(site))]);
    for key in ["range", "interval"] {
        out.insert(key.to_owned(), aggregate[key].clone());
    }
    out.insert("timeline".to_owned(), Value::Array(items(&aggregate)));
    out.insert("dimensions".to_owned(), Value::Object(dimensions));
    structured(&compact(Value::Object(out)))
}

/// The requests a report makes.
///
/// # Errors
///
/// [`Failure::Connector`] for a dimension the report lacks, a limit out of
/// range, a date that is none, or a source type without sources.
fn plan(args: &Report, kind: Kind, today: i64) -> Result<Plan, Failure> {
    let given = args
        .dimensions
        .clone()
        .unwrap_or_else(|| kind.default_dimensions());
    let mut chosen: Vec<Dimension> = Vec::new();
    for dimension in given {
        if !kind.has(dimension) {
            return Err(invalid(format!(
                "{} is not an ecommerce dimension: use products, categories, transactions, \
                 sources, countries, browsers, os or languages (getTrends has the rest)",
                dimension.names().0
            )));
        }
        if !chosen.contains(&dimension) {
            chosen.push(dimension);
        }
    }
    if args.source_type.is_some() && !chosen.contains(&Dimension::Sources) {
        return Err(invalid("sourceType needs the sources dimension"));
    }
    let limit = bounded("limit", args.limit, 10, 1, 500)?;
    let offset = args.offset.unwrap_or(0);
    let cut = format!("{offset},{limit}");
    let dates = range(args.from.as_deref(), args.to.as_deref(), today)?;
    let interval = args.interval.unwrap_or(Interval::Day);
    let mut params = dates.clone();
    params.push(("aggregate:interval".to_owned(), interval.name().to_owned()));
    params.push(("aggregate:limit".to_owned(), MAX_POINTS.to_owned()));
    let mut names = vec!["aggregate"];
    let mut dimensions = Vec::new();
    for dimension in chosen {
        let function = dimension.names().1;
        if dimension.alone() {
            let mut alone = dates.clone();
            alone.push(("limit".to_owned(), cut.clone()));
            let path = format!("{}/{function}", kind.path());
            dimensions.push((dimension, Some((path, alone))));
        } else {
            names.push(function);
            params.push((format!("{function}:limit"), cut.clone()));
            dimensions.push((dimension, None));
        }
    }
    if let Some(source_type) = args.source_type {
        params.push((
            "sources:sourceType".to_owned(),
            source_type.name().to_owned(),
        ));
    }
    Ok(Plan {
        path: format!("{}/{}", kind.path(), names.join(",")),
        params,
        names,
        dimensions,
    })
}

/// A breakdown as a report answers it: its `rows` (GoSquared's `list`) and
/// `cardinality`, or the figures by type that `sources` gives.
fn breakdown(answer: Value) -> Value {
    let Value::Object(mut map) = compact(answer) else {
        return json!({ "rows": [] });
    };
    for key in ["range", "interval", "dimension"] {
        map.remove(key);
    }
    if let Some(list) = map.remove("list") {
        map.insert("rows".to_owned(), list);
    }
    Value::Object(map)
}
