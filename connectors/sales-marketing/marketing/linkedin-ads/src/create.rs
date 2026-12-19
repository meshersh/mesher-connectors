// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Creating campaign groups, campaigns and creatives: `POST
//! adAccounts/{id}/adCampaignGroups`, `…/adCampaigns`, `…/creatives`, each
//! answering 201 with the new id in `x-restli-id`.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::accounts::{account_id, account_info};
use crate::targeting::{Targeting, enum_value};
use crate::{Ctx, Id, Kind, Money, Time, amounts, invalid, locale, money, put, schedule};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GroupInput {
    account_id: Option<Id>,
    name: String,
    status: Option<String>,
    start: Option<Time>,
    end: Option<Time>,
    total_budget: Option<Money>,
    objective_type: Option<String>,
}

/// A name that is not blank and fits `LinkedIn`'s 200 bytes.
fn name(value: &str, field: &str) -> Result<String, Failure> {
    let name = value.trim();
    if name.is_empty() || name.len() > 200 {
        return Err(invalid(format!("{field} must be 1 to 200 bytes")));
    }
    Ok(name.to_owned())
}

/// `status` when it is one of `allowed`, else `default`.
fn status(value: Option<&str>, allowed: &[&str], default: &str) -> Result<String, Failure> {
    match value {
        None => Ok(default.to_owned()),
        Some(status) if allowed.contains(&status) => Ok(status.to_owned()),
        Some(status) => Err(invalid(format!(
            "status {status:?}: use {}",
            allowed.join(" or ")
        ))),
    }
}

/// `createCampaignGroup`.
pub(crate) fn create_campaign_group(
    ctx: &mut Ctx<impl Transport>,
    input: &GroupInput,
) -> Result<ToolResponse, Failure> {
    let name = name(&input.name, "name")?;
    let status = status(input.status.as_deref(), &["DRAFT", "ACTIVE"], "DRAFT")?;
    let run = schedule(input.start.as_ref(), input.end.as_ref())?;
    enum_value(input.objective_type.as_deref(), "objectiveType")?;
    if input.total_budget.is_some() && input.end.is_none() {
        return Err(invalid("totalBudget needs an end"));
    }
    let budget = amounts(&[("totalBudget", input.total_budget.as_ref())])?;
    let account = account_id(ctx, input.account_id.as_ref())?;
    let mut body = Map::new();
    body.insert("account".into(), Kind::Account.urn(&account).into());
    body.insert("name".into(), name.clone().into());
    body.insert("status".into(), status.clone().into());
    body.insert("runSchedule".into(), run);
    if let Some((field, amount)) = budget.first() {
        let currency = account_info(ctx, &account)?.currency;
        body.insert((*field).into(), money(amount, &currency));
    }
    put(
        &mut body,
        "objectiveType",
        input.objective_type.clone().map(Value::from),
    );
    let id = ctx.create(
        &format!("adAccounts/{account}/adCampaignGroups"),
        &Value::Object(body),
    )?;
    structured(&json!({
        "id": id,
        "urn": Kind::Group.urn(&id),
        "accountId": account,
        "name": name,
        "status": status,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CampaignInput {
    account_id: Option<Id>,
    campaign_group_id: Id,
    name: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    objective_type: Option<String>,
    cost_type: Option<String>,
    optimization_target_type: Option<String>,
    daily_budget: Option<Money>,
    total_budget: Option<Money>,
    bid: Option<Money>,
    start: Option<Time>,
    end: Option<Time>,
    targeting: Targeting,
    locale: Option<String>,
    status: Option<String>,
    associated_entity: Option<String>,
    #[serde(default)]
    audience_expansion: bool,
    #[serde(default)]
    offsite_delivery: bool,
    #[serde(default)]
    political: bool,
}

/// `createCampaign`: reads the account's currency (and the organization
/// it advertises for), then creates the campaign.
pub(crate) fn create_campaign(
    ctx: &mut Ctx<impl Transport>,
    input: &CampaignInput,
) -> Result<ToolResponse, Failure> {
    let group = input.campaign_group_id.of(Kind::Group, "campaignGroupId")?;
    let name = name(&input.name, "name")?;
    let status = status(
        input.status.as_deref(),
        &["DRAFT", "ACTIVE", "PAUSED"],
        "DRAFT",
    )?;
    let kind = enum_value(input.kind.as_deref(), "type")?.unwrap_or("SPONSORED_UPDATES");
    let cost_type = enum_value(input.cost_type.as_deref(), "costType")?.unwrap_or("CPM");
    enum_value(input.objective_type.as_deref(), "objectiveType")?;
    enum_value(
        input.optimization_target_type.as_deref(),
        "optimizationTargetType",
    )?;
    let locale = locale(input.locale.as_deref())?;
    let targeting = input.targeting.criteria()?.with_interface_locale(&locale);
    let run = schedule(input.start.as_ref(), input.end.as_ref())?;
    if input.daily_budget.is_none() && input.total_budget.is_none() {
        return Err(invalid("give dailyBudget, totalBudget or both"));
    }
    let zero = Money::Text("0".into());
    let budgets = amounts(&[
        ("dailyBudget", input.daily_budget.as_ref()),
        ("totalBudget", input.total_budget.as_ref()),
        ("unitCost", Some(input.bid.as_ref().unwrap_or(&zero))),
    ])?;
    let account = account_id(ctx, input.account_id.as_ref())?;
    let info = account_info(ctx, &account)?;
    let mut body = Map::new();
    body.insert("account".into(), Kind::Account.urn(&account).into());
    body.insert("campaignGroup".into(), Kind::Group.urn(&group).into());
    body.insert("name".into(), name.clone().into());
    body.insert("type".into(), kind.into());
    body.insert("costType".into(), cost_type.into());
    for (field, amount) in &budgets {
        body.insert((*field).into(), money(amount, &info.currency));
    }
    body.insert(
        "locale".into(),
        json!({ "country": locale.1, "language": locale.0 }),
    );
    body.insert("runSchedule".into(), run);
    body.insert("targetingCriteria".into(), targeting.to_json());
    body.insert("status".into(), status.clone().into());
    body.insert(
        "audienceExpansionEnabled".into(),
        input.audience_expansion.into(),
    );
    body.insert(
        "offsiteDeliveryEnabled".into(),
        input.offsite_delivery.into(),
    );
    let political = if input.political {
        "POLITICAL"
    } else {
        "NOT_POLITICAL"
    };
    body.insert("politicalIntent".into(), political.into());
    put(
        &mut body,
        "objectiveType",
        input.objective_type.clone().map(Value::from),
    );
    put(
        &mut body,
        "optimizationTargetType",
        input.optimization_target_type.clone().map(Value::from),
    );
    let entity = input
        .associated_entity
        .as_deref()
        .map(str::trim)
        .map(str::to_owned)
        .or(info.reference);
    put(&mut body, "associatedEntity", entity.map(Value::from));
    let id = ctx.create(
        &format!("adAccounts/{account}/adCampaigns"),
        &Value::Object(body),
    )?;
    structured(&json!({
        "id": id,
        "urn": Kind::Campaign.urn(&id),
        "accountId": account,
        "name": name,
        "status": status,
        "currency": info.currency,
    }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct TextAd {
    headline: String,
    description: String,
    landing_page: String,
    image: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CreativeInput {
    account_id: Option<Id>,
    campaign_id: Id,
    post_urn: Option<String>,
    text_ad: Option<TextAd>,
    name: Option<String>,
    status: Option<String>,
}

/// What a creative shows: a sponsored post or a text ad, checked.
fn content(input: &CreativeInput) -> Result<Value, Failure> {
    match (&input.post_urn, &input.text_ad) {
        (Some(post), None) => {
            let post = post.trim();
            if post.starts_with("urn:li:share:") || post.starts_with("urn:li:ugcPost:") {
                Ok(json!({ "reference": post }))
            } else {
                Err(invalid(format!(
                    "postUrn {post:?}: use the post's urn:li:share:… or urn:li:ugcPost:… URN"
                )))
            }
        }
        (None, Some(ad)) => {
            let headline = ad.headline.trim();
            let description = ad.description.trim();
            let page = ad.landing_page.trim();
            if headline.is_empty() || headline.chars().count() > 25 {
                return Err(invalid("textAd.headline must be 1 to 25 characters"));
            }
            if description.is_empty() || description.chars().count() > 75 {
                return Err(invalid("textAd.description must be 1 to 75 characters"));
            }
            if !page.starts_with("https://") && !page.starts_with("http://") {
                return Err(invalid("textAd.landingPage must be an http(s) URL"));
            }
            let mut text_ad = Map::new();
            text_ad.insert("headline".into(), headline.into());
            text_ad.insert("description".into(), description.into());
            text_ad.insert("landingPage".into(), page.into());
            put(
                &mut text_ad,
                "image",
                ad.image.as_deref().map(|image| image.trim().into()),
            );
            Ok(json!({ "textAd": text_ad }))
        }
        _ => Err(invalid("give either postUrn or textAd")),
    }
}

/// `createCreative`.
pub(crate) fn create_creative(
    ctx: &mut Ctx<impl Transport>,
    input: &CreativeInput,
) -> Result<ToolResponse, Failure> {
    let campaign = input.campaign_id.of(Kind::Campaign, "campaignId")?;
    let content = content(input)?;
    let status = status(
        input.status.as_deref(),
        &["ACTIVE", "DRAFT", "PAUSED"],
        "ACTIVE",
    )?;
    let account = account_id(ctx, input.account_id.as_ref())?;
    let mut body = Map::new();
    body.insert("campaign".into(), Kind::Campaign.urn(&campaign).into());
    body.insert("intendedStatus".into(), status.clone().into());
    body.insert("content".into(), content);
    put(
        &mut body,
        "name",
        input
            .name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(Value::from),
    );
    let id = ctx.create(
        &format!("adAccounts/{account}/creatives"),
        &Value::Object(body),
    )?;
    structured(&json!({
        "id": id,
        "urn": Kind::Creative.urn(&id),
        "accountId": account,
        "campaignId": campaign,
        "status": status,
    }))
}
