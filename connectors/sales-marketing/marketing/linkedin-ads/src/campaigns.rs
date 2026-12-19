// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Listing an account's campaign groups and campaigns (their `q=search`
//! finders) and its creatives (`q=criteria`).

use std::fmt::Write as _;

use std::collections::HashMap;

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::accounts::account_id;
use crate::{
    Ctx, Id, Kind, elements, ids_of, iso, last_part, limit, money_out, names, next_page,
    page_token, put, restli, text_of,
};

/// Campaign statuses listed unless the agent picks: all but deleted.
const CAMPAIGN_STATUSES: [&str; 6] = [
    "ACTIVE",
    "PAUSED",
    "ARCHIVED",
    "COMPLETED",
    "CANCELED",
    "DRAFT",
];

/// Campaign group statuses `listCampaigns` lists: all but deleted.
const GROUP_STATUSES: [&str; 5] = ["ACTIVE", "PAUSED", "ARCHIVED", "CANCELED", "DRAFT"];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CampaignsInput {
    account_id: Option<Id>,
    #[serde(default)]
    statuses: Vec<String>,
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    campaign_group_ids: Vec<Id>,
    #[serde(default)]
    campaign_ids: Vec<Id>,
    name: Option<String>,
    test: Option<bool>,
    limit: Option<u32>,
    page_token: Option<String>,
}

/// `listCampaigns`: an account's campaigns, with its campaign groups.
pub(crate) fn list_campaigns(
    ctx: &mut Ctx<impl Transport>,
    input: &CampaignsInput,
) -> Result<ToolResponse, Failure> {
    let groups = ids_of(&input.campaign_group_ids, Kind::Group, "campaignGroupIds")?;
    let campaigns = ids_of(&input.campaign_ids, Kind::Campaign, "campaignIds")?;
    let size = limit(input.limit, 100, 1000)?;
    let account = account_id(ctx, input.account_id.as_ref())?;

    let group_search =
        restli::search(&[("status", owned(&GROUP_STATUSES))], None).unwrap_or_default();
    let answer = ctx.get(&format!(
        "adAccounts/{account}/adCampaignGroups?q=search&search={group_search}&pageSize=1000"
    ))?;
    let group_items = elements(&answer);
    let group_names = names(&group_items);

    let statuses = if input.statuses.is_empty() {
        owned(&CAMPAIGN_STATUSES)
    } else {
        input.statuses.clone()
    };
    let name = input
        .name
        .iter()
        .map(|name| name.trim().to_owned())
        .collect();
    let search = restli::search(
        &[
            ("status", statuses),
            ("type", input.types.clone()),
            ("campaignGroup", urns(Kind::Group, &groups)),
            ("id", urns(Kind::Campaign, &campaigns)),
            ("name", name),
        ],
        input.test,
    )
    .unwrap_or_default();
    let page = page_token(input.page_token.as_deref())
        .map_or_default(|token| format!("&pageToken={token}"));
    let answer = ctx.get(&format!(
        "adAccounts/{account}/adCampaigns?q=search&search={search}&pageSize={size}{page}"
    ))?;
    let campaigns: Vec<Value> = elements(&answer)
        .iter()
        .map(|campaign| campaign_summary(campaign, &group_names))
        .collect();
    let mut out = Map::new();
    out.insert("accountId".into(), account.into());
    out.insert("count".into(), campaigns.len().into());
    out.insert("campaigns".into(), campaigns.into());
    out.insert(
        "campaignGroups".into(),
        group_items
            .iter()
            .map(group_summary)
            .collect::<Vec<_>>()
            .into(),
    );
    put(
        &mut out,
        "nextPageToken",
        next_page(&answer).map(Value::from),
    );
    structured(&Value::Object(out))
}

fn owned(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

/// The URNs of `ids`.
fn urns(kind: Kind, ids: &[String]) -> Vec<String> {
    ids.iter().map(|id| kind.urn(id)).collect()
}

/// A run schedule's `start` and `end` as ISO date-times.
fn schedule_out(out: &mut Map<String, Value>, item: &Value) {
    for key in ["start", "end"] {
        put(
            out,
            key,
            item["runSchedule"][key].as_i64().map(|ms| iso(ms).into()),
        );
    }
}

/// A campaign as `listCampaigns` shows it.
fn campaign_summary(campaign: &Value, groups: &HashMap<String, String>) -> Value {
    let mut out = Map::new();
    out.insert(
        "id".into(),
        text_of(&campaign["id"]).unwrap_or_default().into(),
    );
    put(&mut out, "name", campaign.get("name").cloned());
    put(&mut out, "status", campaign.get("status").cloned());
    put(&mut out, "type", campaign.get("type").cloned());
    let group = campaign["campaignGroup"].as_str().map(last_part);
    put(
        &mut out,
        "campaignGroupName",
        group
            .as_ref()
            .and_then(|id| groups.get(id))
            .cloned()
            .map(Value::from),
    );
    put(&mut out, "campaignGroupId", group.map(Value::from));
    for key in ["objectiveType", "costType", "optimizationTargetType"] {
        put(&mut out, key, campaign.get(key).cloned());
    }
    put(&mut out, "dailyBudget", money_out(&campaign["dailyBudget"]));
    put(&mut out, "totalBudget", money_out(&campaign["totalBudget"]));
    put(&mut out, "bid", money_out(&campaign["unitCost"]));
    schedule_out(&mut out, campaign);
    for key in ["servingStatuses", "format", "test"] {
        put(&mut out, key, campaign.get(key).cloned());
    }
    let locale = &campaign["locale"];
    if let (Some(language), Some(country)) =
        (locale["language"].as_str(), locale["country"].as_str())
    {
        out.insert("locale".into(), format!("{language}_{country}").into());
    }
    Value::Object(out)
}

/// A campaign group as `listCampaigns` shows it.
fn group_summary(group: &Value) -> Value {
    let mut out = Map::new();
    out.insert(
        "id".into(),
        text_of(&group["id"]).unwrap_or_default().into(),
    );
    put(&mut out, "name", group.get("name").cloned());
    put(&mut out, "status", group.get("status").cloned());
    put(&mut out, "totalBudget", money_out(&group["totalBudget"]));
    schedule_out(&mut out, group);
    for key in ["servingStatuses", "objectiveType", "test"] {
        put(&mut out, key, group.get(key).cloned());
    }
    Value::Object(out)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CreativesInput {
    account_id: Option<Id>,
    #[serde(default)]
    campaign_ids: Vec<Id>,
    #[serde(default)]
    creative_ids: Vec<Id>,
    #[serde(default)]
    statuses: Vec<String>,
    limit: Option<u32>,
    page_token: Option<String>,
}

/// `listCreatives`: an account's creatives.
pub(crate) fn list_creatives(
    ctx: &mut Ctx<impl Transport>,
    input: &CreativesInput,
) -> Result<ToolResponse, Failure> {
    let campaigns = ids_of(&input.campaign_ids, Kind::Campaign, "campaignIds")?;
    let creatives = ids_of(&input.creative_ids, Kind::Creative, "creativeIds")?;
    let size = limit(input.limit, 100, 100)?;
    let account = account_id(ctx, input.account_id.as_ref())?;
    let mut path = format!("adAccounts/{account}/creatives?q=criteria&pageSize={size}");
    for (key, values) in [
        ("campaigns", urns(Kind::Campaign, &campaigns)),
        ("creatives", urns(Kind::Creative, &creatives)),
        ("intendedStatuses", input.statuses.clone()),
    ] {
        if !values.is_empty() {
            let _ = write!(path, "&{key}={}", restli::list(&values));
        }
    }
    if let Some(token) = page_token(input.page_token.as_deref()) {
        let _ = write!(path, "&pageToken={token}");
    }
    let request = ctx
        .api
        .request(Method::Get, &path)
        .header("x-restli-method", "FINDER");
    let answer = ctx.json(request)?;
    let creatives: Vec<Value> = elements(&answer).iter().map(creative_summary).collect();
    let mut out = Map::new();
    out.insert("accountId".into(), account.into());
    out.insert("count".into(), creatives.len().into());
    out.insert("creatives".into(), creatives.into());
    put(
        &mut out,
        "nextPageToken",
        next_page(&answer).map(Value::from),
    );
    structured(&Value::Object(out))
}

/// A creative as `listCreatives` shows it.
fn creative_summary(creative: &Value) -> Value {
    let urn = text_of(&creative["id"]).unwrap_or_default();
    let mut out = Map::new();
    out.insert("id".into(), last_part(&urn).into());
    out.insert("urn".into(), urn.into());
    put(&mut out, "name", creative.get("name").cloned());
    put(
        &mut out,
        "campaignId",
        creative["campaign"]
            .as_str()
            .map(|urn| last_part(urn).into()),
    );
    put(&mut out, "status", creative.get("intendedStatus").cloned());
    put(&mut out, "isServing", creative.get("isServing").cloned());
    put(
        &mut out,
        "review",
        creative["review"].get("status").cloned(),
    );
    put(
        &mut out,
        "rejectionReasons",
        creative["review"].get("rejectionReasons").cloned(),
    );
    put(
        &mut out,
        "servingHoldReasons",
        creative.get("servingHoldReasons").cloned(),
    );
    put(&mut out, "content", creative.get("content").cloned());
    for key in ["createdAt", "lastModifiedAt"] {
        put(
            &mut out,
            key,
            creative[key].as_i64().map(|ms| iso(ms).into()),
        );
    }
    Value::Object(out)
}
