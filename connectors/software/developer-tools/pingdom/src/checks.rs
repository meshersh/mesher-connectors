// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Uptime checks (`/checks`) and transaction checks (`/tms/check`): listing
//! both, opening one, creating, editing, pausing and deleting them. Agents
//! name every setting in camelCase; [`SETTINGS`] says what each is called
//! for either kind of check and which uptime check types take it.

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use mesher_sdk::http::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    Client, Query, api_error, boolean, bounded, int, invalid, iso_of, joined, list, put, required,
    upstream,
};

/// Which of Pingdom's two kinds of check a call is about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    /// An uptime check (`/checks`): HTTP, TCP, ping, DNS, UDP, SMTP, POP3,
    /// IMAP.
    #[default]
    Uptime,
    /// A transaction (TMS) check (`/tms/check`): a scripted or recorded
    /// browser flow.
    Transaction,
}

impl Kind {
    /// The kind's name in answers.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Uptime => "uptime",
            Self::Transaction => "transaction",
        }
    }
}

/// The uptime check types.
const UPTIME_TYPES: [&str; 9] = [
    "http",
    "httpcustom",
    "tcp",
    "ping",
    "dns",
    "udp",
    "smtp",
    "pop3",
    "imap",
];

/// How often an uptime check may run, in minutes.
const UPTIME_INTERVALS: [u32; 5] = [1, 5, 15, 30, 60];

/// How often a transaction check may run, in minutes.
const TRANSACTION_INTERVALS: [u32; 6] = [5, 10, 20, 60, 720, 1440];

/// Where a transaction check may run.
const TRANSACTION_REGIONS: [&str; 4] = ["us-east", "us-west", "eu", "au"];

/// The probe regions an uptime check may be limited to.
const PROBE_REGIONS: [&str; 4] = ["EU", "NA", "APAC", "LATAM"];

/// One setting of a check: its name for agents, for uptime checks and for
/// transaction checks (empty: that kind has none), and the uptime types
/// that take it (empty: every type).
pub(crate) struct Setting {
    pub(crate) name: &'static str,
    pub(crate) uptime: &'static str,
    pub(crate) transaction: &'static str,
    types: &'static [&'static str],
}

/// Every type.
const ANY: &[&str] = &[];

/// A [`Setting`].
pub(crate) const fn setting(
    name: &'static str,
    uptime: &'static str,
    transaction: &'static str,
    types: &'static [&'static str],
) -> Setting {
    Setting {
        name,
        uptime,
        transaction,
        types,
    }
}

/// Every setting a check can have, in the order answers show them.
const SETTINGS: [Setting; 36] = [
    setting("name", "name", "name", ANY),
    setting("host", "host", "", ANY),
    setting("paused", "paused", "active", ANY),
    setting("intervalMinutes", "resolution", "interval", ANY),
    setting("tags", "tags", "tags", ANY),
    setting("addTags", "addtags", "tags", ANY),
    setting("regions", "probe_filters", "", ANY),
    setting("ipv6", "ipv6", "", ANY),
    setting("contactIds", "userids", "contact_ids", ANY),
    setting("teamIds", "teamids", "team_ids", ANY),
    setting("integrationIds", "integrationids", "integration_ids", ANY),
    setting(
        "notifyAfterFailures",
        "sendnotificationwhendown",
        "send_notification_when_down",
        ANY,
    ),
    setting("notifyAgainEvery", "notifyagainevery", "", ANY),
    setting("notifyWhenBackUp", "notifywhenbackup", "", ANY),
    setting("responseTimeThresholdMs", "responsetime_threshold", "", ANY),
    setting("customMessage", "custom_message", "custom_message", ANY),
    setting("url", "url", "", &["http", "httpcustom"]),
    setting(
        "encryption",
        "encryption",
        "",
        &["http", "httpcustom", "smtp"],
    ),
    setting(
        "port",
        "port",
        "",
        &["http", "httpcustom", "tcp", "udp", "smtp", "pop3", "imap"],
    ),
    setting("shouldContain", "shouldcontain", "", &["http"]),
    setting("shouldNotContain", "shouldnotcontain", "", &["http"]),
    setting("postData", "postdata", "", &["http"]),
    setting("requestHeaders", "requestheaders", "", &["http"]),
    setting("username", "username", "", &["http", "smtp"]),
    setting("password", "password", "", &["http", "smtp"]),
    setting(
        "verifyCertificate",
        "verify_certificate",
        "",
        &["http", "httpcustom"],
    ),
    setting(
        "sslDownDaysBefore",
        "ssl_down_days_before",
        "",
        &["http", "httpcustom"],
    ),
    setting("additionalUrls", "additionalurls", "", &["httpcustom"]),
    setting("stringToSend", "stringtosend", "", &["tcp", "udp"]),
    setting(
        "stringToExpect",
        "stringtoexpect",
        "",
        &["tcp", "udp", "smtp", "pop3", "imap"],
    ),
    setting("nameserver", "nameserver", "", &["dns"]),
    setting("expectedIp", "expectedip", "", &["dns"]),
    setting("steps", "", "steps", ANY),
    setting("region", "", "region", ANY),
    setting("severity", "", "severity_level", ANY),
    setting("metadata", "", "metadata", ANY),
];

/// The settings each uptime type cannot do without, beyond its name and
/// host.
fn needs(check_type: &str) -> &'static [&'static str] {
    match check_type {
        "httpcustom" => &["url"],
        "tcp" => &["port"],
        "dns" => &["nameserver", "expectedIp"],
        "udp" => &["port", "stringToSend", "stringToExpect"],
        _ => &[],
    }
}

/// `listChecks`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListChecks {
    kind: Option<String>,
    status: Option<Vec<String>>,
    tags: Option<Vec<String>>,
    search: Option<String>,
    limit: Option<u32>,
}

/// The statuses a check can be in.
const STATUSES: [&str; 5] = ["up", "down", "unconfirmed_down", "unknown", "paused"];

/// Both kinds of check (or one), with their status, filtered by status,
/// tag and text, and counted by status.
pub(crate) fn list_checks(
    client: &mut Client<'_, impl Transport>,
    args: &ListChecks,
) -> Result<ToolResponse, Failure> {
    let limit = bounded("limit", args.limit, 100, 1, 1000)?;
    let kind = args.kind.as_deref().unwrap_or("all");
    if !["all", "uptime", "transaction"].contains(&kind) {
        return Err(invalid(format!(
            "kind {kind:?} is not one of all, uptime, transaction"
        )));
    }
    let statuses = args.status.clone().unwrap_or_default();
    if let Some(bad) = statuses.iter().find(|s| !STATUSES.contains(&s.as_str())) {
        return Err(invalid(format!(
            "status {bad:?} is not one of {}",
            STATUSES.join(", ")
        )));
    }
    let tags = args.tags.as_deref().unwrap_or_default();
    let mut all = Vec::new();
    if kind != "transaction" {
        all.extend(uptime_list(client, tags)?.iter().map(uptime_check));
    }
    if kind != "uptime" {
        all.extend(
            transaction_list(client, tags)?
                .iter()
                .map(transaction_check),
        );
    }
    let search = args.search.as_deref().map(str::to_lowercase);
    let mut by_status = Map::new();
    let mut checks = Vec::new();
    let mut count = 0_usize;
    for check in all {
        let status = check
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_owned();
        if !statuses.is_empty() && !statuses.contains(&status) {
            continue;
        }
        if let Some(search) = &search {
            let name = check
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_lowercase();
            let host = check
                .get("host")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_lowercase();
            if !name.contains(search) && !host.contains(search) {
                continue;
            }
        }
        let seen = by_status.get(&status).and_then(Value::as_u64).unwrap_or(0);
        by_status.insert(status, json!(seen + 1));
        count += 1;
        if checks.len() < usize::try_from(limit).unwrap_or(usize::MAX) {
            checks.push(Value::Object(check));
        }
    }
    let mut out = Map::new();
    out.insert("count".into(), json!(count));
    out.insert("byStatus".into(), Value::Object(by_status));
    out.insert("truncated".into(), json!(count > checks.len()));
    out.insert("checks".into(), Value::Array(checks));
    structured(&Value::Object(out))
}

/// The uptime checks, with tags and severity, of `tags` when given.
fn uptime_list(
    client: &mut Client<'_, impl Transport>,
    tags: &[String],
) -> Result<Vec<Value>, Failure> {
    let mut query: Query = vec![
        ("include_tags", "true".to_owned()),
        ("include_severity", "true".to_owned()),
    ];
    if !tags.is_empty() {
        query.push(("tags", tags.join(",")));
    }
    let body = client.get("checks", &query)?;
    Ok(list(&body["checks"]).to_vec())
}

/// The transaction checks (the first 1000), of `tags` when given.
fn transaction_list(
    client: &mut Client<'_, impl Transport>,
    tags: &[String],
) -> Result<Vec<Value>, Failure> {
    let mut query: Query = vec![("limit", "1000".to_owned())];
    if !tags.is_empty() {
        query.push(("tags", tags.join(",")));
    }
    let body = client.get("tms/check", &query)?;
    Ok(list(&body["checks"]).to_vec())
}

/// `getCheck`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetCheck {
    check_id: u64,
    kind: Option<Kind>,
}

/// One check with every setting, its alert recipients and its state.
pub(crate) fn get_check(
    client: &mut Client<'_, impl Transport>,
    args: &GetCheck,
) -> Result<ToolResponse, Failure> {
    let kind = args.kind.unwrap_or_default();
    let check = read(client, kind, args.check_id)?;
    answer_check(kind, &check)
}

/// The check `id` of `kind` as Pingdom sends it.
fn read(client: &mut Client<'_, impl Transport>, kind: Kind, id: u64) -> Result<Value, Failure> {
    match kind {
        Kind::Uptime => {
            let body = client.get(
                &format!("checks/{id}"),
                &vec![("include_teams", "true".to_owned())],
            )?;
            Ok(body["check"].clone())
        }
        Kind::Transaction => client.get(&format!("tms/check/{id}"), &Query::new()),
    }
}

/// `{"check": …}` for a check of `kind` as Pingdom sent it.
fn answer_check(kind: Kind, check: &Value) -> Result<ToolResponse, Failure> {
    if !check.is_object() {
        return Err(upstream("a check that is not an object"));
    }
    let check = match kind {
        Kind::Uptime => uptime_check(check),
        Kind::Transaction => transaction_check(check),
    };
    structured(&json!({ "check": check }))
}

/// The input of `createCheck` and `updateCheck`: which check, and every
/// setting agents may give, in camelCase.
#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CheckInput {
    #[serde(skip_serializing)]
    check_id: Option<u64>,
    #[serde(skip_serializing)]
    kind: Option<Kind>,
    #[serde(rename = "type", skip_serializing)]
    check_type: Option<String>,
    name: Option<String>,
    host: Option<String>,
    paused: Option<bool>,
    interval_minutes: Option<u32>,
    tags: Option<Vec<String>>,
    add_tags: Option<Vec<String>>,
    regions: Option<Vec<String>>,
    ipv6: Option<bool>,
    contact_ids: Option<Vec<u64>>,
    team_ids: Option<Vec<u64>>,
    integration_ids: Option<Vec<u64>>,
    notify_after_failures: Option<u32>,
    notify_again_every: Option<u32>,
    notify_when_back_up: Option<bool>,
    response_time_threshold_ms: Option<u32>,
    custom_message: Option<String>,
    url: Option<String>,
    encryption: Option<bool>,
    port: Option<u16>,
    should_contain: Option<String>,
    should_not_contain: Option<String>,
    post_data: Option<String>,
    request_headers: Option<Map<String, Value>>,
    username: Option<String>,
    password: Option<String>,
    verify_certificate: Option<bool>,
    ssl_down_days_before: Option<u32>,
    additional_urls: Option<String>,
    string_to_send: Option<String>,
    string_to_expect: Option<String>,
    nameserver: Option<String>,
    expected_ip: Option<String>,
    steps: Option<Vec<Value>>,
    region: Option<String>,
    severity: Option<String>,
    metadata: Option<Map<String, Value>>,
}

impl CheckInput {
    /// The settings given, by agent name, in [`SETTINGS`] order.
    fn given(&self) -> Map<String, Value> {
        let all = serde_json::to_value(self).unwrap_or_default();
        SETTINGS
            .iter()
            .filter_map(|setting| {
                all.get(setting.name)
                    .filter(|value| !value.is_null())
                    .map(|value| (setting.name.to_owned(), value.clone()))
            })
            .collect()
    }
}

/// A new uptime check (type `http`, `httpcustom`, `tcp`, `ping`, `dns`,
/// `udp`, `smtp`, `pop3` or `imap`) or transaction check (`transaction`),
/// answered as `getCheck` shows it.
pub(crate) fn create_check(
    client: &mut Client<'_, impl Transport>,
    args: &CheckInput,
) -> Result<ToolResponse, Failure> {
    if args.check_id.is_some() || args.kind.is_some() {
        return Err(invalid(
            "createCheck takes type, not checkId or kind: updateCheck changes a check",
        ));
    }
    let Some(check_type) = args.check_type.as_deref().map(str::trim) else {
        return Err(invalid(format!(
            "type is missing: give one of {}, transaction",
            UPTIME_TYPES.join(", ")
        )));
    };
    let mut given = args.given();
    required(
        "name",
        given
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    )?;
    if given.contains_key("addTags") {
        return Err(invalid("addTags is for updateCheck: give tags"));
    }
    if check_type == "transaction" {
        fits(Kind::Transaction, None, &given)?;
        if !given.contains_key("steps") {
            return Err(invalid(
                "steps is missing: a transaction check needs at least a go_to step",
            ));
        }
        let body = transaction_body(&given, Map::new());
        let created = client.call(Method::Post, "tms/check", &Query::new(), Some(&body))?;
        let id = created_id(&created["id"])?;
        let check = read(client, Kind::Transaction, id)?;
        return answer_check(Kind::Transaction, &check);
    }
    if !UPTIME_TYPES.contains(&check_type) {
        return Err(invalid(format!(
            "type {check_type:?} is not one of {}, transaction",
            UPTIME_TYPES.join(", ")
        )));
    }
    split_url(&mut given)?;
    fits(Kind::Uptime, Some(check_type), &given)?;
    for need in ["host"].iter().chain(needs(check_type)) {
        if !given.contains_key(*need) {
            return Err(invalid(format!(
                "{need} is missing: a {check_type} check needs it"
            )));
        }
    }
    let mut body = uptime_body(&given);
    body.insert("type".into(), json!(check_type));
    let created = client.call(
        Method::Post,
        "checks",
        &Query::new(),
        Some(&Value::Object(body)),
    )?;
    let id = created_id(&created["check"]["id"])?;
    let check = read(client, Kind::Uptime, id)?;
    answer_check(Kind::Uptime, &check)
}

/// The id Pingdom gave a new check.
fn created_id(value: &Value) -> Result<u64, Failure> {
    int(value)
        .and_then(|id| u64::try_from(id).ok())
        .ok_or_else(|| upstream("no id for the new check"))
}

/// Changes the settings given of a check, keeping the others, and answers
/// the check as it is now.
pub(crate) fn update_check(
    client: &mut Client<'_, impl Transport>,
    args: &CheckInput,
) -> Result<ToolResponse, Failure> {
    let Some(id) = args.check_id else {
        return Err(invalid("checkId is missing (listChecks lists them)"));
    };
    if args.check_type.is_some() {
        return Err(invalid(
            "a check's type cannot change: create a new check instead",
        ));
    }
    let kind = args.kind.unwrap_or_default();
    let mut given = args.given();
    if given.is_empty() {
        return Err(invalid("nothing to change: give at least one setting"));
    }
    if let Some(name) = given.get("name").and_then(Value::as_str) {
        required("name", name)?;
    }
    if kind == Kind::Transaction {
        fits(kind, None, &given)?;
        let current = read(client, kind, id)?;
        let body = transaction_body(&given, writable(&current));
        let check = client.call(
            Method::Put,
            &format!("tms/check/{id}"),
            &Query::new(),
            Some(&body),
        )?;
        return answer_check(kind, &check);
    }
    split_url(&mut given)?;
    fits(kind, None, &given)?;
    let body = Value::Object(uptime_body(&given));
    client.call(
        Method::Put,
        &format!("checks/{id}"),
        &Query::new(),
        Some(&body),
    )?;
    let check = read(client, kind, id)?;
    answer_check(kind, &check)
}

/// A full `url` (`https://example.com/health`) on an uptime check, split
/// into the host, path, port and encryption Pingdom takes.
fn split_url(given: &mut Map<String, Value>) -> Result<(), Failure> {
    let Some(url) = given
        .get("url")
        .and_then(Value::as_str)
        .map(|url| url.trim().to_owned())
    else {
        return Ok(());
    };
    let url = url.as_str();
    let (secure, rest) = if let Some(rest) = url.strip_prefix("https://") {
        (true, rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        (false, rest)
    } else {
        return Ok(());
    };
    let (authority, path) = rest.find('/').map_or((rest, "/"), |at| rest.split_at(at));
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => {
            let port: u16 = port
                .parse()
                .map_err(|_| invalid(format!("url {url:?} has a port that is not a number")))?;
            (host, Some(port))
        }
        None => (authority, None),
    };
    if host.is_empty() {
        return Err(invalid(format!("url {url:?} names no host")));
    }
    if let Some(named) = given.get("host").and_then(Value::as_str)
        && named.trim() != host
    {
        return Err(invalid(format!(
            "host {named:?} is not the host of url {url:?}: give one of them"
        )));
    }
    given.insert("host".into(), json!(host));
    given.insert("url".into(), json!(path));
    given.entry("encryption").or_insert(json!(secure));
    if let Some(port) = port {
        given.entry("port").or_insert(json!(port));
    }
    Ok(())
}

/// Refuses settings a check of `kind` (and uptime type `check_type`, when
/// known) does not take, and values Pingdom would refuse.
fn fits(kind: Kind, check_type: Option<&str>, given: &Map<String, Value>) -> Result<(), Failure> {
    let mut misfits = Vec::new();
    for setting in SETTINGS.iter().filter(|s| given.contains_key(s.name)) {
        let fits = match kind {
            Kind::Transaction => !setting.transaction.is_empty(),
            Kind::Uptime => {
                !setting.uptime.is_empty()
                    && check_type
                        .is_none_or(|t| setting.types.is_empty() || setting.types.contains(&t))
            }
        };
        if !fits {
            misfits.push(setting.name);
        }
    }
    if !misfits.is_empty() {
        let what = match (kind, check_type) {
            (Kind::Uptime, Some(check_type)) => format!("a {check_type} check"),
            (Kind::Uptime, None) => "an uptime check".to_owned(),
            (Kind::Transaction, _) => "a transaction check".to_owned(),
        };
        return Err(invalid(format!(
            "{what} does not take {}",
            misfits.join(", ")
        )));
    }
    values(kind, given)
}

/// Refuses values Pingdom would refuse.
fn values(kind: Kind, given: &Map<String, Value>) -> Result<(), Failure> {
    if let Some(minutes) = given.get("intervalMinutes").and_then(Value::as_u64) {
        let allowed: &[u32] = match kind {
            Kind::Uptime => &UPTIME_INTERVALS,
            Kind::Transaction => &TRANSACTION_INTERVALS,
        };
        if !allowed.iter().any(|a| u64::from(*a) == minutes) {
            let allowed: Vec<String> = allowed.iter().map(u32::to_string).collect();
            return Err(invalid(format!(
                "intervalMinutes {minutes} is not one of {} for {} checks",
                allowed.join(", "),
                kind.as_str()
            )));
        }
    }
    for field in ["tags", "addTags"] {
        for tag in list(given.get(field).unwrap_or(&Value::Null)) {
            let tag = tag.as_str().unwrap_or_default();
            if tag.trim().is_empty() || tag.chars().count() > 64 {
                return Err(invalid(format!(
                    "{field} {tag:?}: a tag has 1 to 64 characters"
                )));
            }
        }
    }
    for region in list(given.get("regions").unwrap_or(&Value::Null)) {
        let region = region.as_str().unwrap_or_default();
        if !PROBE_REGIONS.contains(&region.to_uppercase().as_str()) {
            return Err(invalid(format!(
                "regions {region:?} is not one of {}",
                PROBE_REGIONS.join(", ")
            )));
        }
    }
    if given.contains_key("shouldContain") && given.contains_key("shouldNotContain") {
        return Err(invalid("give shouldContain or shouldNotContain, not both"));
    }
    if given.contains_key("username") != given.contains_key("password") {
        return Err(invalid("give username and password together"));
    }
    if let Some(headers) = given.get("requestHeaders").and_then(Value::as_object) {
        for (name, value) in headers {
            if name.trim().is_empty() || name.contains(':') || !value.is_string() {
                return Err(invalid(format!(
                    "requestHeaders {name:?}: give each header as \"Name\": \"value\""
                )));
            }
        }
    }
    if let Some(region) = given.get("region").and_then(Value::as_str)
        && !TRANSACTION_REGIONS.contains(&region)
    {
        return Err(invalid(format!(
            "region {region:?} is not one of {}",
            TRANSACTION_REGIONS.join(", ")
        )));
    }
    if let Some(severity) = given.get("severity").and_then(Value::as_str)
        && !["high", "low"].contains(&severity)
    {
        return Err(invalid(format!(
            "severity {severity:?} is not one of high, low"
        )));
    }
    steps(given.get("steps"))
}

/// Refuses transaction steps that are not `{"fn", "args"}` objects.
fn steps(steps: Option<&Value>) -> Result<(), Failure> {
    let Some(steps) = steps else {
        return Ok(());
    };
    if list(steps).is_empty() {
        return Err(invalid("steps is empty: give at least a go_to step"));
    }
    for (at, step) in list(steps).iter().enumerate() {
        let named = step["fn"].as_str().is_some_and(|f| !f.trim().is_empty());
        let args = step.get("args").is_none_or(Value::is_object);
        if !named || !args {
            return Err(invalid(format!(
                "steps[{at}] is not {{\"fn\": \"go_to\", \"args\": {{\"url\": …}}}}: each step \
                 names its fn and gives its args as an object"
            )));
        }
    }
    Ok(())
}

/// The body of an uptime check's POST or PUT, in Pingdom's names.
fn uptime_body(given: &Map<String, Value>) -> Map<String, Value> {
    let mut body = Map::new();
    for setting in &SETTINGS {
        let Some(value) = given.get(setting.name) else {
            continue;
        };
        match setting.name {
            "contactIds" | "teamIds" => {
                let ids: Vec<u64> = list(value).iter().filter_map(Value::as_u64).collect();
                body.insert(setting.uptime.into(), json!(joined(&ids)));
            }
            "regions" => {
                let filters: Vec<String> = list(value)
                    .iter()
                    .map(|r| format!("region: {}", r.as_str().unwrap_or_default().to_uppercase()))
                    .collect();
                body.insert(setting.uptime.into(), json!(filters));
            }
            "requestHeaders" => {
                for (at, (header, text)) in value.as_object().into_iter().flatten().enumerate() {
                    body.insert(
                        format!("requestheader{at}"),
                        json!(format!("{header}:{}", text.as_str().unwrap_or_default())),
                    );
                }
            }
            "username" => {
                let password = given
                    .get("password")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let username = value.as_str().unwrap_or_default();
                body.insert("auth".into(), json!(format!("{username}:{password}")));
            }
            "password" => {}
            _ => {
                body.insert(setting.uptime.into(), value.clone());
            }
        }
    }
    body
}

/// The settings of a transaction check that a PUT writes back, from the
/// check as Pingdom sent it.
fn writable(current: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    for key in [
        "name",
        "active",
        "interval",
        "region",
        "steps",
        "contact_ids",
        "team_ids",
        "integration_ids",
        "send_notification_when_down",
        "severity_level",
        "custom_message",
        "tags",
        "metadata",
    ] {
        put(&mut out, key, current.get(key).cloned());
    }
    out
}

/// The body of a transaction check's POST, or of its PUT over `base` (the
/// check's writable settings as they are).
fn transaction_body(given: &Map<String, Value>, mut base: Map<String, Value>) -> Value {
    for setting in &SETTINGS {
        let Some(value) = given.get(setting.name) else {
            continue;
        };
        match setting.name {
            "paused" => {
                base.insert("active".into(), json!(!value.as_bool().unwrap_or(false)));
            }
            "addTags" => {
                let mut tags = list(base.get("tags").unwrap_or(&Value::Null)).to_vec();
                for tag in list(value) {
                    if !tags.contains(tag) {
                        tags.push(tag.clone());
                    }
                }
                base.insert("tags".into(), Value::Array(tags));
            }
            _ => {
                base.insert(setting.transaction.into(), value.clone());
            }
        }
    }
    Value::Object(base)
}

/// An uptime check as answers show it, from a list entry or a check's
/// details.
pub(crate) fn uptime_check(check: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "id", check.get("id").cloned());
    out.insert("kind".into(), json!(Kind::Uptime.as_str()));
    put(&mut out, "name", check.get("name").cloned());
    let (check_type, details) = match &check["type"] {
        Value::Object(types) => types
            .iter()
            .next()
            .map_or((Value::Null, None), |(t, d)| (json!(t), Some(d))),
        other => (other.clone(), None),
    };
    put(&mut out, "type", Some(check_type));
    put(&mut out, "host", check.get("hostname").cloned());
    put(&mut out, "status", check.get("status").cloned());
    put(
        &mut out,
        "paused",
        check["status"]
            .as_str()
            .map(|status| json!(status == "paused")),
    );
    put(
        &mut out,
        "intervalMinutes",
        check.get("resolution").cloned(),
    );
    if let Some(tags) = check.get("tags").and_then(Value::as_array) {
        let names: Vec<Value> = tags
            .iter()
            .map(|tag| tag.get("name").unwrap_or(tag).clone())
            .collect();
        out.insert("tags".into(), Value::Array(names));
    }
    put(&mut out, "severity", check.get("severity_level").cloned());
    if let Some(filters) = check.get("probe_filters").and_then(Value::as_array) {
        let regions: Vec<Value> = filters
            .iter()
            .filter_map(Value::as_str)
            .filter_map(|filter| filter.split_once(':'))
            .map(|(_, region)| json!(region.trim()))
            .collect();
        out.insert("regions".into(), Value::Array(regions));
    }
    put(&mut out, "ipv6", check.get("ipv6").cloned());
    put(&mut out, "contactIds", check.get("userids").cloned());
    if let Some(teams) = check.get("teams").and_then(Value::as_array) {
        let ids: Vec<Value> = teams.iter().map(|team| team["id"].clone()).collect();
        out.insert("teamIds".into(), Value::Array(ids));
        out.insert("teams".into(), Value::Array(teams.clone()));
    }
    for (key, name) in [
        ("integrationids", "integrationIds"),
        ("sendnotificationwhendown", "notifyAfterFailures"),
        ("notifyagainevery", "notifyAgainEvery"),
        ("notifywhenbackup", "notifyWhenBackUp"),
        ("responsetime_threshold", "responseTimeThresholdMs"),
        ("custom_message", "customMessage"),
    ] {
        put(&mut out, name, check.get(key).cloned());
    }
    if let Some(Value::Object(details)) = details {
        for (key, value) in details {
            if key == "password" {
                continue;
            }
            let name = SETTINGS
                .iter()
                .find(|setting| setting.uptime == key)
                .map_or(key.as_str(), |setting| setting.name);
            put(&mut out, name, Some(value.clone()));
        }
    }
    put(&mut out, "createdAt", check.get("created").and_then(iso_of));
    put(
        &mut out,
        "lastTestAt",
        check.get("lasttesttime").and_then(iso_of),
    );
    put(
        &mut out,
        "lastResponseMs",
        check.get("lastresponsetime").cloned(),
    );
    put(
        &mut out,
        "lastErrorAt",
        check.get("lasterrortime").and_then(iso_of),
    );
    put(
        &mut out,
        "lastDownStart",
        check.get("lastdownstart").and_then(iso_of),
    );
    put(
        &mut out,
        "lastDownEnd",
        check.get("lastdownend").and_then(iso_of),
    );
    out
}

/// A transaction check as answers show it, from a list entry or a check's
/// details: `successful` is `up`, `failing` is `down`, and an inactive
/// check is `paused`.
pub(crate) fn transaction_check(check: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    put(&mut out, "id", check.get("id").cloned());
    out.insert("kind".into(), json!(Kind::Transaction.as_str()));
    put(&mut out, "name", check.get("name").cloned());
    put(&mut out, "type", check.get("type").cloned());
    let active = check.get("active").and_then(boolean);
    let status = match (active, check["status"].as_str()) {
        (Some(false), _) => "paused",
        (_, Some("successful")) => "up",
        (_, Some("failing")) => "down",
        _ => "unknown",
    };
    out.insert("status".into(), json!(status));
    put(&mut out, "paused", active.map(|active| json!(!active)));
    put(&mut out, "intervalMinutes", check.get("interval").cloned());
    put(&mut out, "region", check.get("region").cloned());
    if let Some(tags) = check.get("tags").and_then(Value::as_array) {
        let names: Vec<Value> = tags
            .iter()
            .map(|tag| tag.get("name").unwrap_or(tag).clone())
            .collect();
        out.insert("tags".into(), Value::Array(names));
    }
    for (key, name) in [
        ("severity_level", "severity"),
        ("contact_ids", "contactIds"),
        ("team_ids", "teamIds"),
        ("integration_ids", "integrationIds"),
        ("send_notification_when_down", "notifyAfterFailures"),
        ("custom_message", "customMessage"),
    ] {
        put(&mut out, name, check.get(key).cloned());
    }
    put(
        &mut out,
        "steps",
        check
            .get("steps")
            .map(|steps| Value::Array(list(steps).iter().map(masked_step).collect())),
    );
    put(&mut out, "metadata", check.get("metadata").map(masked));
    put(
        &mut out,
        "createdAt",
        check.get("created_at").and_then(iso_of),
    );
    put(
        &mut out,
        "modifiedAt",
        check.get("modified_at").and_then(iso_of),
    );
    put(
        &mut out,
        "lastDownStart",
        check.get("last_downtime_start").and_then(iso_of),
    );
    put(
        &mut out,
        "lastDownEnd",
        check.get("last_downtime_end").and_then(iso_of),
    );
    out
}

/// A transaction step with its secrets hidden: every `password`, and the
/// value a `fill` step types into a password field.
fn masked_step(step: &Value) -> Value {
    let mut step = masked(step);
    let fill = step["fn"]
        .as_str()
        .is_some_and(|f| f == "fill" || f == "wpm_fill");
    let secret = step["args"]["input"]
        .as_str()
        .is_some_and(|input| input.to_lowercase().contains("pass"));
    if fill
        && secret
        && let Some(args) = step.get_mut("args").and_then(Value::as_object_mut)
    {
        args.insert("value".into(), json!("********"));
    }
    step
}

/// `value` with every `password` hidden.
pub(crate) fn masked(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| {
                    let value = if key == "password" && !value.is_null() {
                        json!("********")
                    } else {
                        masked(value)
                    };
                    (key.clone(), value)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(masked).collect()),
        other => other.clone(),
    }
}

/// `pauseChecks`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PauseChecks {
    paused: bool,
    check_ids: Option<Vec<u64>>,
    transaction_check_ids: Option<Vec<u64>>,
    tags: Option<Vec<String>>,
}

/// The ids of each kind a call names, with those of checks tagged `tags`.
fn chosen(
    client: &mut Client<'_, impl Transport>,
    uptime: Option<&Vec<u64>>,
    transaction: Option<&Vec<u64>>,
    tags: Option<&Vec<String>>,
) -> Result<(Vec<u64>, Vec<u64>), Failure> {
    let mut uptime = uptime.cloned().unwrap_or_default();
    let mut transaction = transaction.cloned().unwrap_or_default();
    if let Some(tags) = tags.filter(|tags| !tags.is_empty()) {
        for check in uptime_list(client, tags)? {
            push_id(&mut uptime, &check["id"]);
        }
        for check in transaction_list(client, tags)? {
            push_id(&mut transaction, &check["id"]);
        }
        if uptime.is_empty() && transaction.is_empty() {
            return Err(api_error(format!(
                "no check is tagged {} (listChecks shows the tags)",
                tags.join(" or ")
            )));
        }
    }
    if uptime.is_empty() && transaction.is_empty() {
        return Err(invalid(
            "name the checks: checkIds, transactionCheckIds or tags",
        ));
    }
    Ok((uptime, transaction))
}

/// Adds the id in `value` to `ids` unless it is there.
fn push_id(ids: &mut Vec<u64>, value: &Value) {
    if let Some(id) = int(value).and_then(|id| u64::try_from(id).ok())
        && !ids.contains(&id)
    {
        ids.push(id);
    }
}

/// Pauses or resumes checks of both kinds, by id or tag, saying for each
/// whether it worked.
pub(crate) fn pause_checks(
    client: &mut Client<'_, impl Transport>,
    args: &PauseChecks,
) -> Result<ToolResponse, Failure> {
    let (uptime, transaction) = chosen(
        client,
        args.check_ids.as_ref(),
        args.transaction_check_ids.as_ref(),
        args.tags.as_ref(),
    )?;
    let mut results = Vec::new();
    if !uptime.is_empty() {
        let body = json!({ "paused": args.paused, "checkids": joined(&uptime) });
        let outcome = client.attempt(Method::Put, "checks", &Query::new(), Some(&body))?;
        for id in &uptime {
            results.push(outcome_of(
                *id,
                Kind::Uptime,
                &outcome,
                "paused",
                args.paused,
            ));
        }
    }
    for id in transaction {
        let path = format!("tms/check/{id}");
        let outcome = match client.attempt(Method::Get, &path, &Query::new(), None)? {
            Ok(current) => {
                let mut body = writable(&current);
                body.insert("active".into(), json!(!args.paused));
                client
                    .attempt(
                        Method::Put,
                        &path,
                        &Query::new(),
                        Some(&Value::Object(body)),
                    )?
                    .map(|_| Value::Null)
            }
            Err(refusal) => Err(refusal),
        };
        results.push(outcome_of(
            id,
            Kind::Transaction,
            &outcome,
            "paused",
            args.paused,
        ));
    }
    structured(&json!({ "paused": args.paused, "results": results }))
}

/// One check's line in a tool's results: `{id, kind, <done>: value}`, or
/// the refusal as `error`.
fn outcome_of(
    id: u64,
    kind: Kind,
    outcome: &Result<Value, String>,
    done: &str,
    value: bool,
) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), json!(id));
    out.insert("kind".into(), json!(kind.as_str()));
    match outcome {
        Ok(_) => {
            out.insert(done.into(), json!(value));
        }
        Err(refusal) => {
            out.insert("error".into(), json!(refusal));
        }
    }
    Value::Object(out)
}

/// `deleteChecks`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeleteChecks {
    check_ids: Option<Vec<u64>>,
    transaction_check_ids: Option<Vec<u64>>,
}

/// Deletes checks of both kinds with all their data, saying for each
/// whether it worked.
pub(crate) fn delete_checks(
    client: &mut Client<'_, impl Transport>,
    args: &DeleteChecks,
) -> Result<ToolResponse, Failure> {
    let (uptime, transaction) = chosen(
        client,
        args.check_ids.as_ref(),
        args.transaction_check_ids.as_ref(),
        None,
    )?;
    let mut results = Vec::new();
    if !uptime.is_empty() {
        let query: Query = vec![("delcheckids", joined(&uptime))];
        let outcome = client.attempt(Method::Delete, "checks", &query, None)?;
        for id in &uptime {
            results.push(outcome_of(*id, Kind::Uptime, &outcome, "deleted", true));
        }
    }
    for id in transaction {
        let outcome = client.attempt(
            Method::Delete,
            &format!("tms/check/{id}"),
            &Query::new(),
            None,
        )?;
        results.push(outcome_of(id, Kind::Transaction, &outcome, "deleted", true));
    }
    let deleted = results.iter().filter(|r| r.get("error").is_none()).count();
    structured(&json!({ "deleted": deleted, "results": results }))
}
