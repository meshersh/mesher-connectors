// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Targeting: the facets and their values (`adTargetingFacets`,
//! `adTargetingEntities`), audience counts (`audienceCounts`) and bid
//! suggestions (`adBudgetPricing`), and the targeting criteria campaigns
//! take, as JSON for a campaign and as Rest.li for a query.

use std::fmt::Write as _;

use mesher_connectors_kit::{Failure, Transport, encode, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::accounts::{account_id, account_info};
use crate::{Ctx, Id, Kind, Money, amounts, elements, invalid, locale, put, restli, text_of};

const FACET_PREFIX: &str = "urn:li:adTargetingFacet:";

/// The most values one targeting may name, to keep URLs short.
const MAX_VALUES: usize = 200;

/// Who sees the ads, as the agent writes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Targeting {
    include: Vec<Map<String, Value>>,
    #[serde(default)]
    exclude: Map<String, Value>,
}

/// Facets with their values: an OR of every value.
type Facets = Vec<(String, Vec<String>)>;

/// Targeting with facet URNs, checked: groups that must all match, and
/// facets that exclude.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Criteria {
    include: Vec<Facets>,
    exclude: Facets,
}

impl Targeting {
    /// The criteria, checked; else an error saying what is wrong.
    pub(crate) fn criteria(&self) -> Result<Criteria, Failure> {
        if self.include.is_empty() {
            return Err(invalid("targeting.include needs at least one group"));
        }
        if self.include.iter().any(Map::is_empty) {
            return Err(invalid(
                "targeting.include: a group needs at least one facet",
            ));
        }
        let include = self
            .include
            .iter()
            .map(|group| facets(group, "targeting.include"))
            .collect::<Result<Vec<_>, _>>()?;
        let exclude = facets(&self.exclude, "targeting.exclude")?;
        let count: usize = include
            .iter()
            .chain(std::iter::once(&exclude))
            .flatten()
            .map(|(_, values)| values.len())
            .sum();
        if count > MAX_VALUES {
            return Err(invalid(format!(
                "targeting names {count} values: at most {MAX_VALUES}"
            )));
        }
        Ok(Criteria { include, exclude })
    }
}

/// A facet name or URN as its URN; else an error naming `field`.
fn facet_urn(name: &str, field: &str) -> Result<String, Failure> {
    let name = name.trim();
    let short = name.strip_prefix(FACET_PREFIX).unwrap_or(name);
    if !short.is_empty() && short.bytes().all(|b| b.is_ascii_alphanumeric()) {
        Ok(format!("{FACET_PREFIX}{short}"))
    } else {
        Err(invalid(format!(
            "{field}: {name:?} is not a facet; use a name such as locations or a {FACET_PREFIX}… URN"
        )))
    }
}

/// One group's facets and values, checked.
fn facets(group: &Map<String, Value>, field: &str) -> Result<Facets, Failure> {
    let mut out = Vec::new();
    for (name, values) in group {
        let urn = facet_urn(name, field)?;
        let wrong = || {
            invalid(format!(
                "{field}.{name}: give a list of urn:li:… values, as findTargeting returns them"
            ))
        };
        let list = values
            .as_array()
            .filter(|list| !list.is_empty())
            .ok_or_else(wrong)?;
        let values = list
            .iter()
            .map(|value| {
                value
                    .as_str()
                    .map(str::trim)
                    .filter(|value| value.starts_with("urn:li:"))
                    .map(str::to_owned)
                    .ok_or_else(wrong)
            })
            .collect::<Result<Vec<_>, _>>()?;
        out.push((urn, values));
    }
    Ok(out)
}

impl Criteria {
    /// The criteria with an `interfaceLocales` group for `locale` when none
    /// names one: campaigns need it.
    pub(crate) fn with_interface_locale(mut self, (language, country): &(String, String)) -> Self {
        let facet = format!("{FACET_PREFIX}interfaceLocales");
        let named = self.include.iter().flatten().any(|(urn, _)| *urn == facet);
        if !named {
            self.include.push(vec![(
                facet,
                vec![format!("urn:li:locale:{language}_{country}")],
            )]);
        }
        self
    }

    /// The criteria as a campaign's `targetingCriteria`.
    pub(crate) fn to_json(&self) -> Value {
        let or = |facets: &Facets| -> Value {
            let map: Map<String, Value> = facets
                .iter()
                .map(|(urn, values)| (urn.clone(), json!(values)))
                .collect();
            json!({ "or": map })
        };
        let mut criteria = Map::new();
        criteria.insert(
            "include".into(),
            json!({ "and": self.include.iter().map(or).collect::<Vec<_>>() }),
        );
        if !self.exclude.is_empty() {
            criteria.insert("exclude".into(), or(&self.exclude));
        }
        Value::Object(criteria)
    }

    /// The criteria as a Rest.li `targetingCriteria` query value.
    pub(crate) fn to_restli(&self) -> String {
        let or = |facets: &Facets| -> String {
            let items: Vec<String> = facets
                .iter()
                .map(|(urn, values)| format!("{}:{}", encode(urn), restli::list(values)))
                .collect();
            format!("(or:({}))", items.join(","))
        };
        let groups: Vec<String> = self.include.iter().map(or).collect();
        let mut text = format!("(include:(and:List({}))", groups.join(","));
        if !self.exclude.is_empty() {
            let _ = write!(text, ",exclude:{}", or(&self.exclude));
        }
        text.push(')');
        text
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FindInput {
    facet: Option<String>,
    query: Option<String>,
    locale: Option<String>,
}

/// `findTargeting`: the facets, or one facet's values.
pub(crate) fn find_targeting(
    ctx: &mut Ctx<impl Transport>,
    input: &FindInput,
) -> Result<ToolResponse, Failure> {
    let (language, country) = locale(input.locale.as_deref())?;
    let Some(facet) = input.facet.as_deref() else {
        let answer = ctx.get("adTargetingFacets")?;
        let facets: Vec<Value> = elements(&answer)
            .iter()
            .map(|facet| {
                let urn = facet
                    .get("adTargetingFacetUrn")
                    .or_else(|| facet.get("$URN"))
                    .cloned();
                let mut out = Map::new();
                put(&mut out, "name", facet.get("facetName").cloned());
                put(&mut out, "urn", urn);
                put(
                    &mut out,
                    "finders",
                    facet.get("availableEntityFinders").cloned(),
                );
                put(&mut out, "entityTypes", facet.get("entityTypes").cloned());
                Value::Object(out)
            })
            .collect();
        return structured(&json!({ "count": facets.len(), "facets": facets }));
    };
    let urn = facet_urn(facet, "facet")?;
    let query = input
        .query
        .as_deref()
        .map(str::trim)
        .filter(|query| !query.is_empty());
    let finder = match query {
        Some(query) => format!("q=typeahead&query={}", encode(query)),
        None => "q=adTargetingFacet".to_owned(),
    };
    let path = format!(
        "adTargetingEntities?{finder}&queryVersion=QUERY_USES_URNS&facet={}&locale=(language:{language},country:{country})",
        encode(&urn)
    );
    let answer = ctx.get(&path)?;
    let values: Vec<Value> = elements(&answer)
        .iter()
        .map(|entity| {
            let mut out = Map::new();
            put(&mut out, "urn", entity.get("urn").cloned());
            put(&mut out, "name", entity.get("name").cloned());
            Value::Object(out)
        })
        .collect();
    structured(&json!({ "facet": urn, "count": values.len(), "values": values }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct EstimateInput {
    targeting: Targeting,
    account_id: Option<Id>,
    campaign_type: Option<String>,
    bid_type: Option<String>,
    daily_budget: Option<Money>,
    objective_type: Option<String>,
    optimization_target_type: Option<String>,
    #[serde(default)]
    audience_expansion: bool,
}

/// `estimateAudience`: the audience size, and bid suggestions for a
/// campaign type.
pub(crate) fn estimate_audience(
    ctx: &mut Ctx<impl Transport>,
    input: &EstimateInput,
) -> Result<ToolResponse, Failure> {
    let criteria = input.targeting.criteria()?.to_restli();
    for (field, value) in [
        ("campaignType", &input.campaign_type),
        ("bidType", &input.bid_type),
        ("objectiveType", &input.objective_type),
        ("optimizationTargetType", &input.optimization_target_type),
    ] {
        enum_value(value.as_deref(), field)?;
    }
    let budget = amounts(&[("dailyBudget", input.daily_budget.as_ref())])?;
    let answer = ctx.get(&format!(
        "audienceCounts?q=targetingCriteriaV2&targetingCriteria={criteria}"
    ))?;
    let count = elements(&answer).into_iter().next().unwrap_or_default();
    let total = count["total"].as_i64().unwrap_or(0);
    let mut out = Map::new();
    out.insert("total".into(), total.into());
    out.insert(
        "active".into(),
        count["active"].as_i64().unwrap_or(0).into(),
    );
    out.insert("runnable".into(), (total >= 300).into());
    let Some(campaign_type) = &input.campaign_type else {
        return structured(&Value::Object(out));
    };
    let account = account_id(ctx, input.account_id.as_ref())?;
    let currency = account_info(ctx, &account)?.currency;
    let mut path = format!(
        "adBudgetPricing?q=criteriaV2&account={}&campaignType={campaign_type}&bidType={}&matchType={}&currency={currency}&targetingCriteria={criteria}",
        encode(&Kind::Account.urn(&account)),
        input.bid_type.as_deref().unwrap_or("CPM"),
        if input.audience_expansion {
            "AUDIENCE_EXPANDED"
        } else {
            "EXACT"
        },
    );
    if let Some((_, amount)) = budget.first() {
        let _ = write!(
            path,
            "&dailyBudget=(amount:{amount},currencyCode:{currency})"
        );
    }
    for (key, value) in [
        ("objectiveType", &input.objective_type),
        ("optimizationTargetType", &input.optimization_target_type),
    ] {
        if let Some(value) = value {
            let _ = write!(path, "&{key}={value}");
        }
    }
    let answer = ctx.get(&path)?;
    let pricing = elements(&answer).into_iter().next().unwrap_or_default();
    out.insert("currency".into(), currency.into());
    for (key, parts) in [
        ("suggestedBid", &["min", "default", "max"][..]),
        ("bidLimits", &["min", "max"][..]),
        ("dailyBudgetLimits", &["min", "default", "max"][..]),
    ] {
        let mut limits = Map::new();
        for part in parts {
            put(
                &mut limits,
                part,
                text_of(&pricing[key][part]["amount"]).map(Value::from),
            );
        }
        if !limits.is_empty() {
            out.insert(key.into(), Value::Object(limits));
        }
    }
    structured(&Value::Object(out))
}

/// An enum value (capitals and `_`) to put in a query as it is; else an
/// error naming `field`.
pub(crate) fn enum_value<'a>(
    value: Option<&'a str>,
    field: &str,
) -> Result<Option<&'a str>, Failure> {
    match value {
        Some(text)
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_uppercase() || b == b'_') =>
        {
            Err(invalid(format!(
                "{field} {text:?}: use one of LinkedIn's values, such as SPONSORED_UPDATES"
            )))
        }
        other => Ok(other),
    }
}
