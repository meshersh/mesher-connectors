// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! `LinkedIn` Ads through `LinkedIn`'s Marketing (Advertising) API: the ad
//! accounts a member reaches, their campaign groups, campaigns and
//! creatives (read, create, change, pause, resume, archive, delete), ad
//! analytics, targeting facets and audience estimates.
//!
//! Every call names a `LinkedIn-Version` (YYYYMM) and speaks Rest.li 2.0
//! (`X-Restli-Protocol-Version: 2.0.0`): finder parameters such as
//! `search=(status:(values:List(ACTIVE)))` keep their structure unencoded
//! while URNs and other values inside them are percent-encoded
//! ([`restli`]).
//!
//! The host adds the stored token as `Authorization: Bearer` after a
//! request leaves the component, so this code never sees it.

use std::collections::HashMap;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::parse_time;
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, Settings, Transport, encode, finish, refusal,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

mod accounts;
mod analytics;
mod campaigns;
mod create;
mod restli;
mod targeting;
mod update;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// `LinkedIn`'s REST API unless the `base_url` input says otherwise.
pub const DEFAULT_BASE_URL: &str = "https://api.linkedin.com/rest";

/// The Marketing API version unless the `api_version` input says
/// otherwise: the newest, released 2026-11 (each version lives a year).
pub const DEFAULT_API_VERSION: &str = "202611";

/// The name tool errors give the API.
const PROVIDER: &str = "LinkedIn";

/// The connector.
#[derive(Debug)]
pub struct LinkedinAds;

impl Connector for LinkedinAds {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        finish(run(&request, &mut HostTransport, &HostSettings))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(LinkedinAds);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    ListAdAccounts,
    ListCampaigns,
    ListCreatives,
    CreateCampaignGroup,
    CreateCampaign,
    UpdateCampaign,
    SetStatus,
    CreateCreative,
    GetAdAnalytics,
    FindTargeting,
    EstimateAudience,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        Ok(match name {
            "listAdAccounts" => Self::ListAdAccounts,
            "listCampaigns" => Self::ListCampaigns,
            "listCreatives" => Self::ListCreatives,
            "createCampaignGroup" => Self::CreateCampaignGroup,
            "createCampaign" => Self::CreateCampaign,
            "updateCampaign" => Self::UpdateCampaign,
            "setStatus" => Self::SetStatus,
            "createCreative" => Self::CreateCreative,
            "getAdAnalytics" => Self::GetAdAnalytics,
            "findTargeting" => Self::FindTargeting,
            "estimateAudience" => Self::EstimateAudience,
            other => return Err(ConnectorError::NotFound(format!("no tool {other}"))),
        })
    }
}

/// Runs the tool `request` names.
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let api = Api::new(settings)?;
    let mut ctx = Ctx { api, transport };
    match tool {
        Tool::ListAdAccounts => accounts::list_ad_accounts(&mut ctx, &request.json()?),
        Tool::ListCampaigns => campaigns::list_campaigns(&mut ctx, &request.json()?),
        Tool::ListCreatives => campaigns::list_creatives(&mut ctx, &request.json()?),
        Tool::CreateCampaignGroup => create::create_campaign_group(&mut ctx, &request.json()?),
        Tool::CreateCampaign => create::create_campaign(&mut ctx, &request.json()?),
        Tool::UpdateCampaign => update::update_campaign(&mut ctx, &request.json()?),
        Tool::SetStatus => update::set_status(&mut ctx, &request.json()?),
        Tool::CreateCreative => create::create_creative(&mut ctx, &request.json()?),
        Tool::GetAdAnalytics => analytics::get_ad_analytics(&mut ctx, &request.json()?),
        Tool::FindTargeting => targeting::find_targeting(&mut ctx, &request.json()?),
        Tool::EstimateAudience => targeting::estimate_audience(&mut ctx, &request.json()?),
    }
}

/// What a tool works with: where the API is, and how to reach it.
struct Ctx<'a, T: Transport> {
    api: Api,
    transport: &'a mut T,
}

impl<T: Transport> Ctx<'_, T> {
    /// Sends `request`: the answer when it is 2xx, else a tool error that
    /// quotes `LinkedIn`.
    fn send(&mut self, request: Request) -> Result<Response, Failure> {
        match self.attempt(request)? {
            Ok(response) => Ok(response),
            Err(message) => Err(tool_error(message)),
        }
    }

    /// Sends `request`: the answer when it is 2xx, else what `LinkedIn`'s
    /// refusal says.
    fn attempt(&mut self, request: Request) -> Result<Result<Response, String>, Failure> {
        let response = self.transport.send(request)?;
        Ok(if (200..300).contains(&response.status) {
            Ok(response)
        } else {
            Err(refusal(PROVIDER, &response))
        })
    }

    /// Sends `request` and reads its JSON answer.
    fn json(&mut self, request: Request) -> Result<Value, Failure> {
        let response = self.send(request)?;
        serde_json::from_slice(&response.body).map_err(|err| {
            Failure::Connector(ConnectorError::Upstream(format!(
                "{PROVIDER} sent an answer that could not be read: {err}"
            )))
        })
    }

    /// GETs `path` (with its query) and reads the JSON answer.
    fn get(&mut self, path: &str) -> Result<Value, Failure> {
        let request = self.api.request(Method::Get, path);
        self.json(request)
    }

    /// POSTs `body` to `path` to create something: the id `LinkedIn` gives
    /// it in `x-restli-id` (digits, from a URN when it sends one).
    fn create(&mut self, path: &str, body: &Value) -> Result<String, Failure> {
        let response = self.send(self.api.post(path, body))?;
        let id = response
            .header("x-restli-id")
            .map(|id| last_part(&decode(id)))
            .filter(|id| !id.is_empty());
        id.ok_or_else(|| {
            Failure::Connector(ConnectorError::Upstream(format!(
                "{PROVIDER} answered {} without the new id (x-restli-id)",
                response.status
            )))
        })
    }
}

/// Where `LinkedIn`'s REST API is and which version every call names.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Api {
    base: String,
    version: String,
}

impl Api {
    fn new(settings: &impl Settings) -> Result<Self, Failure> {
        let version = settings
            .value("api_version")
            .unwrap_or_else(|| DEFAULT_API_VERSION.to_owned());
        if version.len() != 6 || !is_number(&version) {
            return Err(invalid(format!(
                "api_version {version}: use a LinkedIn-Version such as {DEFAULT_API_VERSION} (YYYYMM)"
            )));
        }
        Ok(Self {
            base: settings.base_url("base_url", DEFAULT_BASE_URL),
            version,
        })
    }

    /// A request to `path` (with its query) carrying the version and
    /// protocol headers every call needs.
    fn request(&self, method: Method, path: &str) -> Request {
        Request::new(method, format!("{}/{path}", self.base))
            .header("linkedin-version", &self.version)
            .header("x-restli-protocol-version", "2.0.0")
            .header("accept", "application/json")
    }

    /// A POST of `body` as JSON to `path`.
    ///
    /// # Panics
    ///
    /// Never: a [`Value`] always encodes as JSON.
    fn post(&self, path: &str, body: &Value) -> Request {
        self.request(Method::Post, path)
            .json(body)
            .expect("a JSON value always encodes")
    }

    /// A partial update of `path`: `patch` is the Rest.li patch, such as
    /// `{"$set": {"status": "PAUSED"}}`.
    fn patch(&self, path: &str, changes: &Value) -> Request {
        self.post(path, &serde_json::json!({ "patch": changes }))
            .header("x-restli-method", "PARTIAL_UPDATE")
    }
}

/// What `LinkedIn` objects are, by the URN kind of their id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Account,
    Group,
    Campaign,
    Creative,
}

impl Kind {
    fn urn_kind(self) -> &'static str {
        match self {
            Self::Account => "sponsoredAccount",
            Self::Group => "sponsoredCampaignGroup",
            Self::Campaign => "sponsoredCampaign",
            Self::Creative => "sponsoredCreative",
        }
    }

    /// The URN of the object with id `id`.
    fn urn(self, id: &str) -> String {
        format!("urn:li:{}:{id}", self.urn_kind())
    }
}

/// An id as the agent gives it: digits (a string or a number) or a URN.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Id {
    Number(u64),
    Text(String),
}

impl Id {
    /// The id's digits, when it is `kind`'s; else an error naming `field`.
    fn of(&self, kind: Kind, field: &str) -> Result<String, Failure> {
        let text = match self {
            Self::Number(number) => number.to_string(),
            Self::Text(text) => text.trim().to_owned(),
        };
        let prefix = format!("urn:li:{}:", kind.urn_kind());
        let digits = text.strip_prefix(&prefix).unwrap_or(&text);
        if is_number(digits) && digits.len() <= 20 {
            Ok(digits.to_owned())
        } else {
            Err(invalid(format!(
                "{field} {text:?}: use the digits LinkedIn gives it, or its {prefix}… URN"
            )))
        }
    }
}

/// Every id of `ids`, as `kind`'s digits.
fn ids_of(ids: &[Id], kind: Kind, field: &str) -> Result<Vec<String>, Failure> {
    ids.iter().map(|id| id.of(kind, field)).collect()
}

/// An amount of money as the agent gives it.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Money {
    Number(f64),
    Text(String),
}

impl Money {
    /// The amount as `LinkedIn`'s decimal string, such as `"49.9"`; else an
    /// error naming `field`.
    fn amount(&self, field: &str) -> Result<String, Failure> {
        let text = match self {
            Self::Number(number) => number.to_string(),
            Self::Text(text) => text.trim().to_owned(),
        };
        let decimal = !text.is_empty()
            && text.bytes().all(|b| b.is_ascii_digit() || b == b'.')
            && text.bytes().filter(|b| *b == b'.').count() <= 1
            && text.bytes().any(|b| b.is_ascii_digit());
        if decimal {
            Ok(text)
        } else {
            Err(invalid(format!(
                "{field} {text:?}: use an amount in the account's currency, such as 50 or \"49.90\""
            )))
        }
    }
}

/// The amounts given among `fields`, checked: `(field, amount)` pairs.
fn amounts(
    fields: &[(&'static str, Option<&Money>)],
) -> Result<Vec<(&'static str, String)>, Failure> {
    fields
        .iter()
        .filter_map(|(field, money)| {
            money.map(|money| money.amount(field).map(|amount| (*field, amount)))
        })
        .collect()
}

/// `{amount, currencyCode}`, as `LinkedIn` takes money.
fn money(amount: &str, currency: &str) -> Value {
    serde_json::json!({ "amount": amount, "currencyCode": currency })
}

/// A moment as the agent gives it: Unix seconds, or ISO 8601.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum Time {
    Seconds(i64),
    Text(String),
}

impl Time {
    /// The moment in Unix milliseconds, as `LinkedIn`'s schedules take it;
    /// else an error naming `field`.
    fn millis(&self, field: &str) -> Result<i64, Failure> {
        let seconds = match self {
            Self::Seconds(seconds) => Some(*seconds),
            Self::Text(text) => parse_time(text.trim()),
        };
        seconds
            .filter(|seconds| *seconds >= 0)
            .map(|seconds| seconds * 1000)
            .ok_or_else(|| {
                invalid(format!(
                    "{field}: use an ISO 8601 date or date-time, such as 2027-01-05 or 2027-01-05T09:00:00+01:00, or Unix seconds"
                ))
            })
    }
}

/// Now, in Unix milliseconds.
fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

/// A run schedule from `start` (default now) and `end`, checked in order.
fn schedule(start: Option<&Time>, end: Option<&Time>) -> Result<Value, Failure> {
    let start = match start {
        Some(start) => start.millis("start")?,
        None => now_millis(),
    };
    let mut schedule = Map::new();
    schedule.insert("start".into(), start.into());
    if let Some(end) = end {
        let end = end.millis("end")?;
        if end <= start {
            return Err(invalid("end must be after start"));
        }
        schedule.insert("end".into(), end.into());
    }
    Ok(Value::Object(schedule))
}

/// Unix milliseconds as an ISO 8601 UTC date-time.
fn iso(millis: i64) -> String {
    let seconds = millis.div_euclid(1000);
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    let (year, month, day) = civil(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The year, month and day of a day count since 1970-01-01.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// A field that may be left out, given, or given as `null`.
#[expect(clippy::option_option, reason = "left out, null and a value differ")]
fn nullable<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer).map(Some)
}

/// A locale such as `en_US` (or `en-US`): its language and country.
fn locale(value: Option<&str>) -> Result<(String, String), Failure> {
    let text = value.map_or("en_US", str::trim);
    let parts = text.split_once(['_', '-']);
    match parts {
        Some((language, country))
            if language.len() == 2
                && country.len() == 2
                && language.bytes().all(|b| b.is_ascii_alphabetic())
                && country.bytes().all(|b| b.is_ascii_alphabetic()) =>
        {
            Ok((language.to_ascii_lowercase(), country.to_ascii_uppercase()))
        }
        _ => Err(invalid(format!(
            "locale {text:?}: use a language and country such as en_US or de_DE"
        ))),
    }
}

/// `limit`, else `default`, when it is 1 to `max`; else an error.
fn limit(value: Option<u32>, default: u32, max: u32) -> Result<u32, Failure> {
    let value = value.unwrap_or(default);
    if (1..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(format!("limit must be 1 to {max}")))
    }
}

/// A page token to pass back, encoded for the query.
fn page_token(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(encode)
}

/// The `elements` of a `LinkedIn` answer.
fn elements(answer: &Value) -> Vec<Value> {
    answer["elements"].as_array().cloned().unwrap_or_default()
}

/// The token of the next page of a search, when there is one.
fn next_page(answer: &Value) -> Option<String> {
    answer["metadata"]["nextPageToken"]
        .as_str()
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
}

/// What follows the last `:` of `text`: the id of a URN.
fn last_part(text: &str) -> String {
    text.rsplit(':').next().unwrap_or_default().to_owned()
}

/// `text` with its `%XX` escapes decoded (`LinkedIn` may send an id URN
/// encoded).
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| text.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(byte) = escaped {
            out.push(byte);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `value` as a string: a JSON string as it is, a number in digits.
fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// `LinkedIn`'s `{amount, currencyCode}` as `{amount, currency}`.
fn money_out(value: &Value) -> Option<Value> {
    let amount = text_of(&value["amount"])?;
    Some(serde_json::json!({
        "amount": amount,
        "currency": value["currencyCode"].as_str().unwrap_or_default(),
    }))
}

/// Adds `key` to `map` when `value` is there.
fn put(map: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value.filter(|value| !value.is_null()) {
        map.insert(key.into(), value);
    }
}

/// Names by id, as a list of objects gives them.
fn names(items: &[Value]) -> HashMap<String, String> {
    items
        .iter()
        .filter_map(|item| {
            let id = text_of(&item["id"])?;
            let name = item["name"].as_str()?;
            Some((last_part(&id), name.to_owned()))
        })
        .collect()
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
}

/// Input the API would refuse, refused before anything is sent.
fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A tool error the model can act on.
fn tool_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

#[cfg(test)]
mod tests;
