// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `createSearchCampaign`: a whole search campaign in one atomic mutate,
//! created paused: its budget, the campaign, its locations and languages,
//! an ad group, keywords and a responsive search ad.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{MatchType, date, id, invalid, keyword_text, last_id, micros};
use crate::Api;
use crate::wire::{self, MutateOptions};

/// How the campaign bids.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Bidding {
    #[default]
    MaximizeClicks,
    MaximizeConversions,
    ManualCpc,
}

/// A keyword of the new ad group.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Keyword {
    text: String,
    match_type: MatchType,
}

/// The responsive search ad.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Ad {
    final_url: String,
    headlines: Vec<String>,
    descriptions: Vec<String>,
    path1: Option<String>,
    path2: Option<String>,
}

/// `createSearchCampaign`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CreateSearchCampaign {
    customer_id: Option<String>,
    login_customer_id: Option<String>,
    name: String,
    daily_budget: f64,
    contains_eu_political_advertising: bool,
    #[serde(default)]
    bidding: Bidding,
    max_cpc: Option<f64>,
    target_cpa: Option<f64>,
    #[serde(default)]
    search_partners: bool,
    #[serde(default)]
    locations: Vec<String>,
    #[serde(default)]
    languages: Vec<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    ad_group_name: Option<String>,
    keywords: Vec<Keyword>,
    ad: Ad,
    #[serde(default)]
    validate_only: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    customer_id: String,
    validate_only: bool,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    campaign_resource_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    budget_resource_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ad_group_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ad_group_resource_name: Option<String>,
    keyword_resource_names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ad_resource_name: Option<String>,
    operations: usize,
}

/// One line of text of at most `max` characters, or an error naming
/// `field`.
fn line(text: &str, max: usize, field: &str) -> Result<String, Failure> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > max || text.contains(['\n', '\r']) {
        return Err(invalid(format!(
            "{field} {text:?}: give one line of 1 to {max} characters"
        )));
    }
    Ok(text.to_owned())
}

/// Every line of `texts`, `min` to `max` of them, each of at most `chars`
/// characters.
fn lines(
    texts: &[String],
    (min, max): (usize, usize),
    chars: usize,
    field: &str,
) -> Result<Vec<Value>, Failure> {
    if !(min..=max).contains(&texts.len()) {
        return Err(invalid(format!("give {min} to {max} {field}")));
    }
    texts
        .iter()
        .map(|text| Ok(json!({ "text": line(text, chars, field)? })))
        .collect()
}

/// The campaign's bidding scheme, as a campaign field and its value, and
/// the ad group's bid in micros when it bids by hand.
fn bidding(input: &CreateSearchCampaign) -> Result<(&'static str, Value, Option<i64>), Failure> {
    let max_cpc = input
        .max_cpc
        .map(|amount| micros(amount, "maxCpc"))
        .transpose()?;
    let target_cpa = input
        .target_cpa
        .map(|amount| micros(amount, "targetCpa"))
        .transpose()?;
    match input.bidding {
        _ if target_cpa.is_some() && input.bidding != Bidding::MaximizeConversions => {
            Err(invalid("targetCpa goes with bidding MAXIMIZE_CONVERSIONS"))
        }
        Bidding::MaximizeClicks => Ok((
            "targetSpend",
            max_cpc.map_or_else(|| json!({}), |cap| json!({ "cpcBidCeilingMicros": cap })),
            None,
        )),
        Bidding::MaximizeConversions if max_cpc.is_some() => Err(invalid(
            "maxCpc goes with MAXIMIZE_CLICKS (a cap) or MANUAL_CPC (the bid)",
        )),
        Bidding::MaximizeConversions => Ok((
            "maximizeConversions",
            target_cpa.map_or_else(|| json!({}), |cpa| json!({ "targetCpaMicros": cpa })),
            None,
        )),
        Bidding::ManualCpc if max_cpc.is_none() => Err(invalid(
            "bidding MANUAL_CPC needs maxCpc, the ad group's bid",
        )),
        Bidding::ManualCpc => Ok(("manualCpc", json!({}), max_cpc)),
    }
}

/// The first and last days `input` gives, checked.
fn dates(input: &CreateSearchCampaign) -> Result<(Option<String>, Option<String>), Failure> {
    let start = input
        .start_date
        .as_deref()
        .map(|start| date(start, "startDate"))
        .transpose()?;
    let end = input
        .end_date
        .as_deref()
        .map(|end| date(end, "endDate"))
        .transpose()?;
    if let (Some(start), Some(end)) = (&start, &end)
        && start > end
    {
        return Err(invalid("startDate is after endDate"));
    }
    Ok((start, end))
}

/// The responsive search ad `ad` describes, checked.
fn responsive_ad(ad: &Ad) -> Result<Value, Failure> {
    let headlines = lines(&ad.headlines, (3, 15), 30, "headlines")?;
    let descriptions = lines(&ad.descriptions, (2, 4), 90, "descriptions")?;
    let final_url = ad.final_url.trim();
    if !(final_url.starts_with("https://") || final_url.starts_with("http://")) {
        return Err(invalid("ad.finalUrl must be an http(s) URL"));
    }
    let mut rsa = json!({ "headlines": headlines, "descriptions": descriptions });
    if let Some(path1) = &ad.path1 {
        rsa["path1"] = json!(line(path1, 15, "path1")?);
    }
    if let Some(path2) = &ad.path2 {
        if ad.path1.is_none() {
            return Err(invalid("path2 needs path1"));
        }
        rsa["path2"] = json!(line(path2, 15, "path2")?);
    }
    Ok(json!({ "finalUrls": [final_url], "responsiveSearchAd": rsa }))
}

/// The location and language criteria of `campaign`.
fn targeting(input: &CreateSearchCampaign, campaign: &str) -> Result<Vec<Value>, Failure> {
    let locations = input.locations.iter().map(|location| {
        let geo = id(
            location.trim_start_matches("geoTargetConstants/"),
            "locations",
        )?;
        Ok(json!({ "campaignCriterionOperation": { "create": {
            "campaign": campaign,
            "location": { "geoTargetConstant": format!("geoTargetConstants/{geo}") }
        } } }))
    });
    let languages = input.languages.iter().map(|language| {
        let code = id(
            language.trim_start_matches("languageConstants/"),
            "languages",
        )?;
        Ok(json!({ "campaignCriterionOperation": { "create": {
            "campaign": campaign,
            "language": { "languageConstant": format!("languageConstants/{code}") }
        } } }))
    });
    locations.chain(languages).collect()
}

/// How the new campaign bids and when it runs, checked.
struct Plan {
    scheme: &'static str,
    scheme_value: Value,
    start: Option<String>,
    end: Option<String>,
}

/// The new campaign: paused, on Google Search, with `input`'s bidding,
/// network and dates.
fn campaign_body(
    input: &CreateSearchCampaign,
    name: &str,
    campaign: &str,
    budget: &str,
    plan: Plan,
) -> Value {
    let mut new_campaign = json!({
        "resourceName": campaign,
        "name": name,
        "status": "PAUSED",
        "advertisingChannelType": "SEARCH",
        "campaignBudget": budget,
        "networkSettings": {
            "targetGoogleSearch": true,
            "targetSearchNetwork": input.search_partners,
            "targetContentNetwork": false,
            "targetPartnerSearchNetwork": false
        },
        "containsEuPoliticalAdvertising": if input.contains_eu_political_advertising {
            "CONTAINS_EU_POLITICAL_ADVERTISING"
        } else {
            "DOES_NOT_CONTAIN_EU_POLITICAL_ADVERTISING"
        },
    });
    new_campaign[plan.scheme] = plan.scheme_value;
    if let Some(start) = plan.start {
        new_campaign["startDateTime"] = json!(format!("{start} 00:00:00"));
    }
    if let Some(end) = plan.end {
        new_campaign["endDateTime"] = json!(format!("{end} 23:59:59"));
    }
    new_campaign
}

/// Builds and sends the campaign `input` describes, paused.
pub fn create_search_campaign(
    api: &Api,
    transport: &mut impl Transport,
    input: &CreateSearchCampaign,
) -> Result<ToolResponse, Failure> {
    let name = line(&input.name, 255, "name")?;
    let budget_micros = micros(input.daily_budget, "dailyBudget")?;
    let (scheme, scheme_value, group_bid) = bidding(input)?;
    let (start, end) = dates(input)?;
    let plan = Plan {
        scheme,
        scheme_value,
        start,
        end,
    };
    if input.keywords.is_empty() {
        return Err(invalid("give at least one keyword"));
    }
    let keywords = input
        .keywords
        .iter()
        .map(|keyword| {
            Ok(json!({ "text": keyword_text(&keyword.text)?, "matchType": keyword.match_type.as_str() }))
        })
        .collect::<Result<Vec<Value>, Failure>>()?;
    let ad = responsive_ad(&input.ad)?;
    let group_name = match &input.ad_group_name {
        Some(group) => line(group, 255, "adGroupName")?,
        None => format!("{name} ad group"),
    };
    let account = api.account(
        input.customer_id.as_deref(),
        input.login_customer_id.as_deref(),
    )?;
    let customer = &account.id;
    let budget = format!("customers/{customer}/campaignBudgets/-1");
    let campaign = format!("customers/{customer}/campaigns/-2");
    let group = format!("customers/{customer}/adGroups/-3");
    let new_campaign = campaign_body(input, &name, &campaign, &budget, plan);
    let mut new_group = json!({
        "resourceName": group, "name": group_name, "campaign": campaign,
        "status": "ENABLED", "type": "SEARCH_STANDARD"
    });
    if let Some(bid) = group_bid {
        new_group["cpcBidMicros"] = json!(bid);
    }
    let mut operations = vec![
        json!({ "campaignBudgetOperation": { "create": {
            "resourceName": budget,
            "name": format!("{name} budget"),
            "amountMicros": budget_micros,
            "deliveryMethod": "STANDARD",
            "explicitlyShared": false
        } } }),
        json!({ "campaignOperation": { "create": new_campaign } }),
    ];
    operations.extend(targeting(input, &campaign)?);
    let group_at = operations.len();
    operations.push(json!({ "adGroupOperation": { "create": new_group } }));
    operations.extend(keywords.into_iter().map(|keyword| {
        json!({ "adGroupCriterionOperation": { "create": {
            "adGroup": group, "status": "ENABLED", "keyword": keyword
        } } })
    }));
    operations.push(json!({ "adGroupAdOperation": { "create": {
        "adGroup": group, "status": "ENABLED", "ad": ad
    } } }));
    let options = MutateOptions {
        validate_only: input.validate_only,
        ..MutateOptions::default()
    };
    let mutated = wire::mutate(api, transport, &account, &operations, options)?;
    let campaign_name = mutated.resource_name(1);
    let group_name = mutated.resource_name(group_at);
    let keyword_names = (group_at + 1..operations.len() - 1)
        .filter_map(|n| mutated.resource_name(n))
        .collect();
    structured(&Answer {
        customer_id: account.id,
        validate_only: input.validate_only,
        status: "PAUSED",
        campaign_id: campaign_name.as_deref().map(last_id),
        campaign_resource_name: campaign_name,
        budget_resource_name: mutated.resource_name(0),
        ad_group_id: group_name.as_deref().map(last_id),
        ad_group_resource_name: group_name,
        keyword_resource_names: keyword_names,
        ad_resource_name: mutated.resource_name(operations.len() - 1),
        operations: operations.len(),
    })
}
