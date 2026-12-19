// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `listSites`, `listAdUnits`, `listChannels` and `getAdCode`: what an
//! account shows ads on and with, and the code that shows them.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::tools::{ad_client, ad_unit, found, given, invalid, site};
use crate::wire::{
    ad_clients, choices, collect, fetch, is_content, is_resource_name, matching, pick,
    pick_clients, text,
};
use crate::{Api, get, wire};

/// `listSites` input.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SitesInput {
    account: Option<String>,
    /// Only sites in this state.
    state: Option<SiteState>,
    /// Only sites whose domain contains this.
    search: Option<String>,
}

/// A site's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum SiteState {
    RequiresReview,
    GettingReady,
    Ready,
    NeedsAttention,
}

impl SiteState {
    fn api(self) -> &'static str {
        match self {
            Self::RequiresReview => "REQUIRES_REVIEW",
            Self::GettingReady => "GETTING_READY",
            Self::Ready => "READY",
            Self::NeedsAttention => "NEEDS_ATTENTION",
        }
    }
}

/// Lists an account's sites.
pub fn sites(
    api: &Api,
    transport: &mut impl Transport,
    input: &SitesInput,
) -> Result<ToolResponse, Failure> {
    let account = wire::account(api, transport, input.account.as_deref())?;
    let all = collect(transport, &api.url(&format!("{account}/sites")), "sites")?;
    let search = given(input.search.as_ref());
    let sites: Vec<Value> = all
        .iter()
        .filter(|one| {
            input
                .state
                .is_none_or(|state| text(one, "/state") == state.api())
        })
        .filter(|one| found(text(one, "/domain"), search))
        .map(site)
        .collect();
    structured(&json!({ "account": account, "sites": sites }))
}

/// `listAdUnits` input.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AdUnitsInput {
    account: Option<String>,
    /// One ad client (`ca-pub-…`), else every `AdSense` for Content one.
    ad_client: Option<String>,
    /// Only ad units in this state.
    state: Option<AdUnitState>,
    /// Only ad units whose name contains this.
    search: Option<String>,
}

/// An ad unit's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum AdUnitState {
    Active,
    Archived,
}

impl AdUnitState {
    fn api(self) -> &'static str {
        match self {
            Self::Active => "ACTIVE",
            Self::Archived => "ARCHIVED",
        }
    }
}

/// Lists the ad units of an account's content ad clients.
pub fn ad_units(
    api: &Api,
    transport: &mut impl Transport,
    input: &AdUnitsInput,
) -> Result<ToolResponse, Failure> {
    let account = wire::account(api, transport, input.account.as_deref())?;
    let clients = ad_clients(api, transport, &account)?;
    let picked = pick_clients(&clients, input.ad_client.as_deref(), is_content)?;
    let search = given(input.search.as_ref());
    let mut units = Vec::new();
    for client in &picked {
        let name = text(client, "/name");
        for unit in collect(transport, &api.url(&format!("{name}/adunits")), "adUnits")? {
            let keep = input
                .state
                .is_none_or(|state| text(&unit, "/state") == state.api())
                && found(text(&unit, "/displayName"), search);
            if keep {
                units.push(ad_unit(&unit, name));
            }
        }
    }
    structured(&json!({
        "account": account,
        "adClients": clients.iter().map(ad_client).collect::<Vec<_>>(),
        "adUnits": units,
    }))
}

/// `listChannels` input.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ChannelsInput {
    account: Option<String>,
    /// One ad client (`ca-pub-…`), else every one.
    ad_client: Option<String>,
    /// Only channels whose name or pattern contains this.
    search: Option<String>,
    /// Also list the ad units linked to each custom channel.
    #[serde(default)]
    with_ad_units: bool,
}

/// Lists the custom and URL channels of an account's ad clients.
pub fn channels(
    api: &Api,
    transport: &mut impl Transport,
    input: &ChannelsInput,
) -> Result<ToolResponse, Failure> {
    let account = wire::account(api, transport, input.account.as_deref())?;
    let clients = ad_clients(api, transport, &account)?;
    let picked = pick_clients(&clients, input.ad_client.as_deref(), |_| true)?;
    let search = given(input.search.as_ref());
    let mut custom = Vec::new();
    let mut url = Vec::new();
    for client in &picked {
        let name = text(client, "/name");
        let listed = collect(
            transport,
            &api.url(&format!("{name}/customchannels")),
            "customChannels",
        )?;
        for channel in listed
            .iter()
            .filter(|c| found(text(c, "/displayName"), search))
        {
            let mut out = pick(
                channel,
                &[
                    ("customChannel", "/name"),
                    ("displayName", "/displayName"),
                    ("active", "/active"),
                    ("reportingDimensionId", "/reportingDimensionId"),
                ],
            );
            out.insert("adClient".into(), Value::String(name.into()));
            if input.with_ad_units {
                let linked_url = api.url(&format!("{}:listLinkedAdUnits", text(channel, "/name")));
                let linked = collect(transport, &linked_url, "adUnits")?;
                let linked: Vec<Value> = linked.iter().map(|u| ad_unit(u, name)).collect();
                out.insert("adUnits".into(), Value::Array(linked));
            }
            custom.push(Value::Object(out));
        }
        let listed = collect(
            transport,
            &api.url(&format!("{name}/urlchannels")),
            "urlChannels",
        )?;
        for channel in listed
            .iter()
            .filter(|c| found(text(c, "/uriPattern"), search))
        {
            let mut out = pick(
                channel,
                &[
                    ("urlChannel", "/name"),
                    ("uriPattern", "/uriPattern"),
                    ("reportingDimensionId", "/reportingDimensionId"),
                ],
            );
            out.insert("adClient".into(), Value::String(name.into()));
            url.push(Value::Object(out));
        }
    }
    structured(&json!({ "account": account, "customChannels": custom, "urlChannels": url }))
}

/// `getAdCode` input.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct AdCodeInput {
    account: Option<String>,
    /// The ad client whose site-wide code to give (`ca-pub-…`).
    ad_client: Option<String>,
    /// The ad unit whose code to give: its resource name, ID or name.
    ad_unit: Option<String>,
    /// Also give the ad blocking recovery tag.
    #[serde(default)]
    ad_blocking_recovery: bool,
}

/// The site-wide code of an ad client, or an ad unit's code, and the ad
/// blocking recovery tag when asked.
pub fn ad_code(
    api: &Api,
    transport: &mut impl Transport,
    input: &AdCodeInput,
) -> Result<ToolResponse, Failure> {
    let account = wire::account(api, transport, input.account.as_deref())?;
    let mut out = Map::new();
    out.insert("account".into(), Value::String(account.clone()));
    if let Some(wanted) = given(input.ad_unit.as_ref()) {
        let unit = find_unit(api, transport, &account, input.ad_client.as_deref(), wanted)?;
        let code = fetch(transport, get(api.url(&format!("{unit}/adcode"))))?;
        out.insert("adUnit".into(), Value::String(unit));
        out.insert(
            "adCode".into(),
            Value::String(text(&code, "/adCode").into()),
        );
    } else {
        let clients = ad_clients(api, transport, &account)?;
        let picked = pick_clients(&clients, input.ad_client.as_deref(), is_content)?;
        let client = match picked.as_slice() {
            [one] => text(one, "/name").to_owned(),
            [] => {
                return Err(invalid(
                    "the account has no AdSense for Content ad client, so no site code",
                ));
            }
            several => {
                return Err(invalid(format!(
                    "pass adClient: {}",
                    choices(several, "/productCode")
                )));
            }
        };
        let code = fetch(transport, get(api.url(&format!("{client}/adcode"))))?;
        out.insert("adClient".into(), Value::String(client));
        out.extend(pick(
            &code,
            &[
                ("adCode", "/adCode"),
                ("ampHead", "/ampHead"),
                ("ampBody", "/ampBody"),
            ],
        ));
    }
    if input.ad_blocking_recovery {
        let tag = fetch(
            transport,
            get(api.url(&format!("{account}/adBlockingRecoveryTag"))),
        )?;
        out.insert(
            "adBlockingRecovery".into(),
            Value::Object(pick(
                &tag,
                &[
                    ("tag", "/tag"),
                    ("errorProtectionCode", "/errorProtectionCode"),
                ],
            )),
        );
    }
    structured(&Value::Object(out))
}

/// The resource name of the ad unit `wanted` names: a resource name as it
/// is, else the one unit of the account's content clients whose ID
/// (`ca-pub-…:123`), resource ID or name matches.
fn find_unit(
    api: &Api,
    transport: &mut impl Transport,
    account: &str,
    client: Option<&str>,
    wanted: &str,
) -> Result<String, Failure> {
    if wanted.starts_with("accounts/") {
        if wanted.contains("/adunits/") && is_resource_name(wanted) {
            return Ok(wanted.to_owned());
        }
        return Err(invalid(format!(
            "adUnit {wanted:?} is not an ad unit's resource name (accounts/pub-…/adclients/ca-pub-…/adunits/…)"
        )));
    }
    let clients = ad_clients(api, transport, account)?;
    let mut units = Vec::new();
    for client in pick_clients(&clients, client, is_content)? {
        let name = text(client, "/name");
        units.extend(collect(
            transport,
            &api.url(&format!("{name}/adunits")),
            "adUnits",
        )?);
    }
    let by_id: Vec<&Value> = units
        .iter()
        .filter(|unit| text(unit, "/reportingDimensionId").eq_ignore_ascii_case(wanted))
        .collect();
    let found = if by_id.is_empty() {
        matching(&units, wanted, "/displayName")
    } else {
        by_id
    };
    match found.as_slice() {
        [one] => Ok(text(one, "/name").to_owned()),
        [] => Err(invalid(format!(
            "no ad unit matches {wanted:?}: listAdUnits lists them"
        ))),
        several => Err(invalid(format!(
            "pass adUnit as its resource name: {} match: {}",
            several.len(),
            choices(several, "/displayName")
        ))),
    }
}
