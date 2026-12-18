// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `keywordIdeas`: Keyword Planner ideas from seed keywords, a page or a
//! site, with search volumes, competition and top-of-page bids in the
//! account's currency.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{count, id, invalid, number, units};
use crate::Api;
use crate::wire::{self, SearchSettings};

/// The ideas a call returns unless it says.
const DEFAULT_LIMIT: u32 = 50;

/// The most ideas a call may return.
const MAX_LIMIT: u32 = 1000;

/// A network the ideas' metrics are for.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Network {
    #[default]
    GoogleSearch,
    GoogleSearchAndPartners,
}

/// `keywordIdeas`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct KeywordIdeas {
    customer_id: Option<String>,
    login_customer_id: Option<String>,
    #[serde(default)]
    keywords: Vec<String>,
    url: Option<String>,
    site: Option<String>,
    language: Option<String>,
    #[serde(default)]
    geo_targets: Vec<String>,
    #[serde(default)]
    network: Network,
    limit: Option<u32>,
    #[serde(default)]
    include_adult_keywords: bool,
}

/// One idea.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Idea {
    text: String,
    avg_monthly_searches: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    competition: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    competition_index: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    low_top_of_page_bid: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    high_top_of_page_bid: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    average_cpc: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    customer_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    currency_code: Option<String>,
    ideas: Vec<Idea>,
    #[serde(skip_serializing_if = "Option::is_none")]
    total_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct IdeaPage {
    #[serde(default)]
    results: Vec<Value>,
    total_size: Option<String>,
}

/// `raw` as the resource name `kind/<id>`: takes the id or the name.
fn constant(raw: &str, kind: &str, field: &str) -> Result<String, Failure> {
    let bare = raw
        .trim()
        .strip_prefix(kind)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(raw.trim());
    Ok(format!("{kind}/{}", id(bare, field)?))
}

/// The seed of `input`: a site, keywords and a URL, keywords or a URL.
fn seed(input: &KeywordIdeas, keywords: &[&str]) -> Result<Value, Failure> {
    let url = input
        .url
        .as_deref()
        .map(str::trim)
        .filter(|url| !url.is_empty());
    let site = input
        .site
        .as_deref()
        .map(str::trim)
        .filter(|site| !site.is_empty());
    let seed = match (keywords.is_empty(), url, site) {
        (true, None, Some(site)) => json!({ "siteSeed": { "site": site } }),
        (_, _, Some(_)) => return Err(invalid("site takes no keywords or url")),
        (false, Some(url), None) => {
            json!({ "keywordAndUrlSeed": { "keywords": keywords, "url": url } })
        }
        (false, None, None) => json!({ "keywordSeed": { "keywords": keywords } }),
        (true, Some(url), None) => json!({ "urlSeed": { "url": url } }),
        (true, None, None) => return Err(invalid("give keywords, a url or a site to start from")),
    };
    Ok(seed)
}

/// Keyword ideas for `input`'s seeds, with the account's currency.
pub fn keyword_ideas(
    api: &Api,
    transport: &mut impl Transport,
    input: &KeywordIdeas,
) -> Result<ToolResponse, Failure> {
    let keywords: Vec<&str> = input
        .keywords
        .iter()
        .map(|keyword| keyword.trim())
        .filter(|keyword| !keyword.is_empty())
        .collect();
    if keywords.len() > 20 {
        return Err(invalid("at most 20 keywords"));
    }
    let mut body = seed(input, &keywords)?;
    if input.geo_targets.len() > 10 {
        return Err(invalid("at most 10 geoTargets"));
    }
    let limit = input.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid(format!("limit must be 1 to {MAX_LIMIT}")));
    }
    if let Some(language) = &input.language {
        body["language"] = json!(constant(language, "languageConstants", "language")?);
    }
    let geos = input
        .geo_targets
        .iter()
        .map(|geo| constant(geo, "geoTargetConstants", "geoTargets"))
        .collect::<Result<Vec<_>, _>>()?;
    if !geos.is_empty() {
        body["geoTargetConstants"] = json!(geos);
    }
    body["keywordPlanNetwork"] = json!(match input.network {
        Network::GoogleSearch => "GOOGLE_SEARCH",
        Network::GoogleSearchAndPartners => "GOOGLE_SEARCH_AND_PARTNERS",
    });
    body["pageSize"] = json!(limit);
    if input.include_adult_keywords {
        body["includeAdultKeywords"] = json!(true);
    }
    let account = api.account(
        input.customer_id.as_deref(),
        input.login_customer_id.as_deref(),
    )?;
    let currency = wire::search(
        api,
        transport,
        &account,
        "SELECT customer.currency_code FROM customer",
        1,
        SearchSettings::default(),
    )?;
    let page: IdeaPage = wire::fetch(
        transport,
        api.post(&account, ":generateKeywordIdeas", &body),
    )?;
    let ideas = page.results.iter().take(limit as usize).map(idea).collect();
    structured(&Answer {
        customer_id: account.id,
        currency_code: currency
            .rows
            .first()
            .and_then(|row| row.pointer("/customer/currencyCode")?.as_str())
            .map(str::to_owned),
        ideas,
        total_size: page.total_size.and_then(|total| total.parse().ok()),
    })
}

/// The idea a result describes; money in currency units.
fn idea(result: &Value) -> Idea {
    let metrics = result.get("keywordIdeaMetrics");
    let get = |key: &str| metrics.and_then(|metrics| metrics.get(key));
    let money = |key: &str| get(key).map(|micros| units(number(Some(micros))));
    Idea {
        text: result
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        avg_monthly_searches: count(get("avgMonthlySearches")),
        competition: get("competition")
            .and_then(Value::as_str)
            .map(str::to_owned),
        competition_index: get("competitionIndex").map(|index| count(Some(index))),
        low_top_of_page_bid: money("lowTopOfPageBidMicros"),
        high_top_of_page_bid: money("highTopOfPageBidMicros"),
        average_cpc: money("averageCpcMicros"),
    }
}
