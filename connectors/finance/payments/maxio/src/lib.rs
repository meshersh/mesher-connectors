// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Maxio Advanced Billing (formerly Chargify) through its API at
//! `https://<subdomain>.chargify.com` (US sites) or
//! `https://<subdomain>.ebilling.maxio.com` (EU sites): subscriptions
//! found, read with their components and next renewal, created, changed
//! (product, price point, component quantities, billing settings, payment
//! profile) and canceled, paused, resumed or reactivated; customers with
//! their subscriptions and payment profiles; invoices; the product
//! catalog with its price points; and metered usage.
//!
//! The host signs every request with HTTP Basic `<API key>:x` (the
//! manifest's `basic` scheme with a fixed password) after it leaves the
//! component, so this code never sees the key. Maxio refuses with
//! `{"errors": ["…"]}`, `{"errors": {"field": ["…"]}}` or `{"error": "…"}`,
//! and with a plain `HTTP Basic: Access denied.` for a refused key and for
//! a subdomain with no site alike.

use std::fmt::Write as _;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use mesher_connectors_kit::time::DAY;
use mesher_connectors_kit::{
    Failure, HostSettings, HostTransport, MAX_ERROR_CHARS, Settings, Transport, cut, encode, finish,
};
use mesher_sdk::http::{Method, Request, Response};
use mesher_sdk::skills::Skills;
use mesher_sdk::{Connector, ConnectorError, ToolRequest, ToolResponse};
use serde::Deserialize;
use serde_json::{Map, Value};

mod billing;
mod customers;
mod subscriptions;

mesher_sdk::manifest!("manifest.json");
mesher_sdk::skills!("skills");

/// Where a US site is unless the `base_url` input says otherwise:
/// `{subdomain}` stands for the `subdomain` input.
pub const DEFAULT_BASE_URL: &str = "https://{subdomain}.chargify.com";

/// Where an EU site is: the `region` input `eu` moves the default here.
pub const EU_BASE_URL: &str = "https://{subdomain}.ebilling.maxio.com";

/// What `{subdomain}` in the base URL stands for.
const SUBDOMAIN_SLOT: &str = "{subdomain}";

/// The domain an EU site's subdomain is under.
const EU_DOMAIN: &str = ".ebilling.maxio.com";

/// The `User-Agent` every request carries.
pub const USER_AGENT: &str = concat!(
    "mesher-maxio/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/meshersh/mesher-connectors)"
);

/// The name tool errors give the API.
const PROVIDER: &str = "Maxio";

/// Where users learn how to make an API key.
const KEY_PAGE: &str = "https://developers.maxio.com/http/getting-started/authentication";

/// The connector.
#[derive(Debug)]
pub struct Maxio;

impl Connector for Maxio {
    fn call_tool(request: ToolRequest) -> Result<ToolResponse, ConnectorError> {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let today = i64::try_from(seconds).unwrap_or_default() / DAY;
        finish(run(&request, &mut HostTransport, &HostSettings, today))
    }

    fn skills() -> &'static Skills {
        &SKILLS
    }
}

mesher_sdk::export_connector!(Maxio);

/// The tools, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    FindSubscriptions,
    GetSubscription,
    CreateSubscription,
    ChangeSubscription,
    SetSubscriptionState,
    FindCustomers,
    GetCustomer,
    SaveCustomer,
    FindInvoices,
    ListCatalog,
    RecordUsage,
}

impl FromStr for Tool {
    type Err = ConnectorError;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "findSubscriptions" => Ok(Self::FindSubscriptions),
            "getSubscription" => Ok(Self::GetSubscription),
            "createSubscription" => Ok(Self::CreateSubscription),
            "changeSubscription" => Ok(Self::ChangeSubscription),
            "setSubscriptionState" => Ok(Self::SetSubscriptionState),
            "findCustomers" => Ok(Self::FindCustomers),
            "getCustomer" => Ok(Self::GetCustomer),
            "saveCustomer" => Ok(Self::SaveCustomer),
            "findInvoices" => Ok(Self::FindInvoices),
            "listCatalog" => Ok(Self::ListCatalog),
            "recordUsage" => Ok(Self::RecordUsage),
            other => Err(ConnectorError::NotFound(format!("no tool {other}"))),
        }
    }
}

/// Runs the tool `request` names; `today` is the day it is now, in days
/// since 1970-01-01 (UTC).
fn run(
    request: &ToolRequest,
    transport: &mut impl Transport,
    settings: &impl Settings,
    today: i64,
) -> Result<ToolResponse, Failure> {
    let tool: Tool = request.tool.parse()?;
    let mut api = Api {
        base: base(settings)?,
        transport,
    };
    match tool {
        Tool::FindSubscriptions => subscriptions::find(&mut api, &request.json()?, today),
        Tool::GetSubscription => subscriptions::get(&mut api, &request.json()?),
        Tool::CreateSubscription => subscriptions::create(&mut api, &request.json()?),
        Tool::ChangeSubscription => subscriptions::change(&mut api, &request.json()?),
        Tool::SetSubscriptionState => subscriptions::set_state(&mut api, &request.json()?),
        Tool::FindCustomers => customers::find(&mut api, &request.json()?, today),
        Tool::GetCustomer => customers::get(&mut api, &request.json()?),
        Tool::SaveCustomer => customers::save(&mut api, &request.json()?),
        Tool::FindInvoices => billing::find_invoices(&mut api, &request.json()?, today),
        Tool::ListCatalog => billing::list_catalog(&mut api, &request.json()?),
        Tool::RecordUsage => billing::record_usage(&mut api, &request.json()?),
    }
}

/// The site's address: the `base_url` input with `{subdomain}` filled in
/// from the `subdomain` input, on the EU host when the `region` input is
/// `eu` or the subdomain was given as an EU site's host (a changed
/// `base_url` wins over both).
///
/// # Errors
///
/// [`Failure::Connector`] when the region is neither `us` nor `eu`, or the
/// base URL needs a subdomain and none that Maxio could have is set.
fn base(settings: &impl Settings) -> Result<String, Failure> {
    let given = settings.value("subdomain");
    let region = settings
        .value("region")
        .map(|region| region.to_ascii_lowercase());
    let eu = match region.as_deref() {
        None | Some("us") => given
            .as_deref()
            .is_some_and(|value| value.to_ascii_lowercase().contains(EU_DOMAIN)),
        Some("eu") => true,
        Some(other) => {
            return Err(invalid(format!(
                "the region input must be us or eu, not {other:?}: set it in the connector's \
                 settings"
            )));
        }
    };
    let mut base = settings.base_url("base_url", DEFAULT_BASE_URL);
    if eu && base == DEFAULT_BASE_URL {
        EU_BASE_URL.clone_into(&mut base);
    }
    if !base.contains(SUBDOMAIN_SLOT) {
        return Ok(base);
    }
    let subdomain = subdomain(given.as_deref())?;
    Ok(base.replace(SUBDOMAIN_SLOT, &subdomain))
}

/// The site's subdomain, from `acme`, `acme.chargify.com`,
/// `acme.ebilling.maxio.com` or a URL on either, lowercased.
///
/// # Errors
///
/// [`Failure::Connector`] when it is missing or not a host label.
fn subdomain(value: Option<&str>) -> Result<String, Failure> {
    let Some(value) = value else {
        return Err(invalid(
            "the subdomain input is not set: run mesher maxio tools auth login and give your \
             site's subdomain, the acme of acme.chargify.com",
        ));
    };
    let lower = value.to_ascii_lowercase();
    let host = lower
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let host = host.split('/').next().unwrap_or_default();
    let label = [".chargify.com", EU_DOMAIN]
        .iter()
        .find_map(|domain| host.strip_suffix(domain))
        .unwrap_or(host);
    let valid = !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if valid {
        Ok(label.to_owned())
    } else {
        Err(invalid(format!(
            "the subdomain input {value:?} is not a Maxio site subdomain: give the acme of \
             acme.chargify.com (or of acme.ebilling.maxio.com)"
        )))
    }
}

/// A refusal of the tool's input, before anything is sent.
pub(crate) fn invalid(message: impl Into<String>) -> Failure {
    Failure::Connector(ConnectorError::InvalidInput(message.into()))
}

/// A tool error the model can act on, such as a reference that matches
/// nothing.
pub(crate) fn tool_error(message: impl Into<String>) -> Failure {
    Failure::Api(ToolResponse::error(message.into()))
}

/// The site's API and the transport that reaches it.
pub(crate) struct Api<'a> {
    /// The site's address, such as `https://acme.chargify.com`.
    pub(crate) base: String,
    transport: &'a mut dyn Transport,
}

/// A refusal: the status Maxio answered and what the tool error says.
pub(crate) type Refusal = (u16, String);

impl Api<'_> {
    /// A request of `path` (with its query).
    fn request(&self, method: Method, path: &str) -> Request {
        Request::new(method, format!("{}{path}", self.base))
            .header("accept", "application/json")
            .header("user-agent", USER_AGENT)
    }

    /// GETs `path` and decodes the answer.
    ///
    /// # Errors
    ///
    /// - [`Failure::Api`] when Maxio answers outside 2xx, quoting it.
    /// - [`Failure::Connector`] when the request fails or the answer is not
    ///   JSON.
    pub(crate) fn get(&mut self, path: &str) -> Result<Value, Failure> {
        self.try_get(path)?.map_err(|(_, text)| tool_error(text))
    }

    /// GETs `path`, answering a refusal instead of failing.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    pub(crate) fn try_get(&mut self, path: &str) -> Result<Result<Value, Refusal>, Failure> {
        let request = self.request(Method::Get, path);
        self.exchange(request)
    }

    /// Sends `body` as JSON to `path` (no body when it is null) and decodes
    /// the answer.
    ///
    /// # Errors
    ///
    /// As [`Api::get`].
    pub(crate) fn send(
        &mut self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<Value, Failure> {
        self.try_send(method, path, body)?
            .map_err(|(_, text)| tool_error(text))
    }

    /// Sends `body` as JSON to `path` (no body when it is null), answering
    /// a refusal instead of failing.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or the answer is not
    /// JSON.
    ///
    /// # Panics
    ///
    /// Never: the body is a JSON value, which always encodes.
    pub(crate) fn try_send(
        &mut self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> Result<Result<Value, Refusal>, Failure> {
        let mut request = self.request(method, path);
        if !body.is_null() {
            request = request.json(body).expect("a JSON value always encodes");
        }
        self.exchange(request)
    }

    /// Sends `request`: the decoded 2xx answer, or the refusal.
    ///
    /// # Errors
    ///
    /// [`Failure::Connector`] when the request fails or a 2xx answer is not
    /// JSON.
    fn exchange(&mut self, request: Request) -> Result<Result<Value, Refusal>, Failure> {
        let response = self.transport.send(request)?;
        if !(200..300).contains(&response.status) {
            return Ok(Err((response.status, refusal(&response))));
        }
        serde_json::from_slice(&response.body)
            .map(Ok)
            .map_err(|err| {
                Failure::Connector(ConnectorError::Upstream(format!(
                    "{PROVIDER} sent an answer that could not be read: {err}"
                )))
            })
    }

    /// Where `path` (such as `/subscriptions/1`) opens in Maxio's app.
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base)
    }
}

/// What a refusal says: `Maxio answered <status>: <message>`, with a hint
/// for a refused key, a missing record and the concurrency limit.
fn refusal(response: &Response) -> String {
    let body = String::from_utf8_lossy(&response.body);
    let message = serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|value| message_of(&value))
        .unwrap_or_else(|| body.trim().to_owned());
    let mut text = format!("{PROVIDER} answered {}", response.status);
    if !message.is_empty() {
        let _ = write!(text, ": {}", cut(&message, MAX_ERROR_CHARS));
    }
    if text.ends_with('.') {
        text.pop();
    }
    match response.status {
        401 => {
            let _ = write!(
                text,
                ". The API key was refused, or the subdomain has no site (Maxio answers both \
                 alike): check the subdomain (and the region, us or eu, in the connector's \
                 settings), make a key under Config > Integrations > API Keys ({KEY_PAGE}), \
                 then run mesher maxio tools auth logout and auth login again"
            );
        }
        404 if message.is_empty() => text.push_str(": not found. Check the id or reference"),
        429 => text.push_str(
            ". Maxio runs at most 4 calls at a time per site and queued too many: wait a few \
             minutes, then retry with fewer calls at once",
        ),
        _ => {}
    }
    text
}

/// The message in a Maxio error body: each `errors` entry (a list of
/// texts, or texts by field as `field: text`), or the `error` text.
fn message_of(value: &Value) -> Option<String> {
    let entries: Vec<String> = match value.get("errors") {
        Some(Value::Array(items)) => items.iter().map(text_of).collect(),
        Some(Value::Object(fields)) => fields
            .iter()
            .map(|(field, texts)| {
                let joined = match texts {
                    Value::Array(items) => items.iter().map(text_of).collect::<Vec<_>>().join(", "),
                    other => text_of(other),
                };
                format!("{field}: {joined}")
            })
            .collect(),
        _ => value
            .get("error")
            .map(text_of)
            .into_iter()
            .collect::<Vec<_>>(),
    };
    let text = entries
        .iter()
        .map(|entry| entry.trim().trim_end_matches('.'))
        .filter(|entry| !entry.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    (!text.is_empty()).then_some(text)
}

/// A JSON value as text: a string as it is, anything else as JSON.
fn text_of(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

/// The items of a JSON list, none for anything else.
pub(crate) fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The objects under `key` in each item of a list Maxio wraps
/// (`[{"subscription": {…}}, …]`).
pub(crate) fn unwrap(items: &Value, key: &str) -> Vec<Value> {
    list(items).iter().map(|item| item[key].clone()).collect()
}

/// `fields` of `object` copied under their camelCase names
/// (`balance_in_cents` as `balanceInCents`).
pub(crate) fn pick(object: &Value, fields: &[&str]) -> Map<String, Value> {
    fields
        .iter()
        .map(|field| (camel(field), object[*field].clone()))
        .collect()
}

/// `fields` of `object` as an object, or null when `object` is none.
pub(crate) fn pick_or_null(object: &Value, fields: &[&str]) -> Value {
    if object.is_object() {
        Value::Object(pick(object, fields))
    } else {
        Value::Null
    }
}

/// `name` in camelCase (`address_2` as `address2`).
pub(crate) fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut upper = false;
    for ch in name.chars() {
        if ch == '_' {
            upper = true;
        } else if upper {
            out.push(ch.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    out
}

/// A number, or text (a handle, or digits), as agents name a product, a
/// price point or a component.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub(crate) enum Ref {
    Id(u64),
    Text(String),
}

impl Ref {
    /// The id, when given as a number or as digits, else the handle as
    /// given, trimmed.
    pub(crate) fn resolve(&self) -> Result<u64, String> {
        match self {
            Self::Id(id) => Ok(*id),
            Self::Text(text) => text.trim().parse().map_err(|_| text.trim().to_owned()),
        }
    }

    /// Sets `<field>_id` or `<field>_handle` in `body`.
    pub(crate) fn put(&self, body: &mut Map<String, Value>, field: &str) {
        match self.resolve() {
            Ok(id) => body.insert(format!("{field}_id"), Value::from(id)),
            Err(handle) => body.insert(format!("{field}_handle"), Value::from(handle)),
        };
    }

    /// The value of a field that takes an id or a handle (`price_point_id`).
    pub(crate) fn value(&self) -> Value {
        match self.resolve() {
            Ok(id) => Value::from(id),
            Err(handle) => Value::from(handle),
        }
    }

    /// A component as `component_id` takes it: its id, or its handle as
    /// `handle:<handle>`.
    pub(crate) fn component(&self) -> Value {
        match self.resolve() {
            Ok(id) => Value::from(id),
            Err(handle) => Value::from(format!("handle:{}", bare(&handle))),
        }
    }

    /// A component as a path segment takes it: its id, or `handle:` and
    /// its handle, encoded.
    pub(crate) fn component_path(&self) -> String {
        match self.resolve() {
            Ok(id) => id.to_string(),
            Err(handle) => format!("handle:{}", encode(bare(&handle))),
        }
    }
}

/// A component handle without the `handle:` prefix agents may copy.
fn bare(handle: &str) -> &str {
    handle.strip_prefix("handle:").unwrap_or(handle)
}

/// Which record a tool works on: its id, or the reference your app gave it.
#[derive(Debug)]
pub(crate) enum Which {
    Id(u64),
    Reference(String),
}

/// The record `id` or `reference` names.
///
/// # Errors
///
/// [`Failure::Connector`] when neither or both are given.
pub(crate) fn which(
    kind: &str,
    id: Option<u64>,
    reference: Option<&str>,
) -> Result<Which, Failure> {
    let reference = reference.map(str::trim).filter(|text| !text.is_empty());
    match (id, reference) {
        (Some(id), None) => Ok(Which::Id(id)),
        (None, Some(reference)) => Ok(Which::Reference(reference.to_owned())),
        _ => Err(invalid(format!(
            "give the {kind}'s id or its reference (one of them)"
        ))),
    }
}

/// The record a lookup by reference finds (`/<kind>s/lookup.json`), under
/// `kind`.
///
/// # Errors
///
/// A tool error when no record has the reference; else as [`Api::get`].
pub(crate) fn lookup(api: &mut Api<'_>, kind: &str, reference: &str) -> Result<Value, Failure> {
    let path = format!("/{kind}s/lookup.json?reference={}", encode(reference));
    match api.try_get(&path)? {
        Ok(found) => Ok(found[kind].clone()),
        Err((404, _)) => Err(tool_error(format!(
            "no {kind} has the reference {reference:?}: check it, or find the {kind} by search"
        ))),
        Err((_, text)) => Err(tool_error(text)),
    }
}

/// The page size and page number, checked: `limit` from 1 to 200
/// (`default` when left out), `page` from 1.
///
/// # Errors
///
/// [`Failure::Connector`] when either is out of range.
pub(crate) fn paging(limit: Option<u64>, page: Option<u64>) -> Result<(u64, u64), Failure> {
    let limit = limit.unwrap_or(20);
    if !(1..=200).contains(&limit) {
        return Err(invalid("limit must be 1 to 200"));
    }
    let page = page.unwrap_or(1);
    if page == 0 {
        return Err(invalid("page counts from 1"));
    }
    Ok((limit, page))
}

/// The page after `page` when it came full (Maxio gives no total), else
/// null.
pub(crate) fn next_page(count: usize, limit: u64, page: u64) -> Value {
    if u64::try_from(count).unwrap_or_default() >= limit {
        Value::from(page.saturating_add(1))
    } else {
        Value::Null
    }
}

/// A date as filters take it (`2026-12-01`, `today`, `yesterday`,
/// `7daysAgo`), as `YYYY-MM-DD`.
///
/// # Errors
///
/// [`Failure::Connector`] naming `field` when `value` is none of them.
pub(crate) fn day(field: &str, value: &str, today: i64) -> Result<String, Failure> {
    mesher_connectors_kit::time::relative_day(value, today)
        .map(mesher_connectors_kit::time::format_day)
        .ok_or_else(|| {
            invalid(format!(
                "{field} {value:?} is not a date: give 2026-12-01, today, yesterday or 7daysAgo"
            ))
        })
}

/// A query string built from parts, each left out when `None`.
#[derive(Debug, Default)]
pub(crate) struct Query(String);

impl Query {
    /// A part whose value is encoded.
    pub(crate) fn text(self, key: &str, value: Option<&str>) -> Self {
        self.raw(key, value.map(encode))
    }

    /// A part whose value goes as it is (digits, fixed words).
    pub(crate) fn raw(mut self, key: &str, value: Option<String>) -> Self {
        if let Some(value) = value {
            let separator = if self.0.is_empty() { '?' } else { '&' };
            let _ = write!(self.0, "{separator}{key}={value}");
        }
        self
    }

    /// `path` followed by the query.
    pub(crate) fn on(self, path: &str) -> String {
        format!("{path}{}", self.0)
    }
}

/// The text of a refusal after some writes were done: the plain refusal
/// when nothing was, else the refusal and what not to repeat.
pub(crate) fn after(done: &[&str], text: &str) -> String {
    if done.is_empty() {
        text.to_owned()
    } else {
        format!(
            "{text}. Already done, do not repeat it: {}",
            done.join(", ")
        )
    }
}

#[cfg(test)]
mod tests;
