// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Uptime, pagespeed, SSL and heartbeat checks: list them, open one, create,
//! change, pause and delete them.

use mesher_connectors_kit::time::{DAY, parse_time};
use mesher_connectors_kit::{Failure, Transport};
use mesher_sdk::http::Method;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Client, Form, Id, Query, invalid, object, outcome, save};

/// The four kinds of check, each at its own path with its own ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    /// A website, server or port tested every few seconds to a day.
    Uptime,
    /// A page loaded in a browser, timed and weighed.
    Pagespeed,
    /// A certificate checked for expiry, errors and mixed content.
    Ssl,
    /// A job that must ping its URL within a period.
    Heartbeat,
}

use Kind::{Heartbeat, Pagespeed, Ssl, Uptime};

impl Kind {
    /// Every kind, in the order lists show them.
    const ALL: [Self; 4] = [Uptime, Pagespeed, Ssl, Heartbeat];

    /// The kind's name, which is also its path.
    pub(crate) const fn path(self) -> &'static str {
        match self {
            Uptime => "uptime",
            Pagespeed => "pagespeed",
            Ssl => "ssl",
            Heartbeat => "heartbeat",
        }
    }

    /// Whether checks of this kind have an up or down status and tags.
    const fn has_status(self) -> bool {
        matches!(self, Uptime | Heartbeat)
    }

    /// The seconds between tests this kind takes (a heartbeat check has no
    /// check rate, which [`Fields::rate`] refuses before asking).
    const fn rates(self) -> &'static [u64] {
        match self {
            Uptime => &[0, 30, 60, 300, 900, 1800, 3600, 86400],
            Pagespeed => &[60, 300, 600, 900, 1800, 3600, 86400],
            Ssl | Heartbeat => &[300, 600, 1800, 3600, 86400, 2_073_600],
        }
    }
}

/// One check, as the bulk tools take it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CheckRef {
    kind: Kind,
    id: Id,
}

/// `listChecks`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct ListChecks {
    kinds: Option<Vec<Kind>>,
    status: Option<String>,
    tags: Option<Vec<String>>,
    match_any: Option<bool>,
    search: Option<String>,
}

/// Checks of every kind (or some), with their status, filtered by status,
/// tag and text, and counted by kind and status.
pub(crate) fn list_checks(
    client: &mut Client<'_, impl Transport>,
    args: &ListChecks,
    now: i64,
) -> Result<Map<String, Value>, Failure> {
    let status = match args.status.as_deref().map(str::trim) {
        None => None,
        Some(status @ ("up" | "down")) => Some(status.to_owned()),
        Some(other) => {
            return Err(invalid(format!("status {other:?} is not one of up, down")));
        }
    };
    let tags = trimmed(args.tags.as_deref().unwrap_or_default());
    let narrowed = status.is_some() || !tags.is_empty();
    let kinds = match &args.kinds {
        Some(kinds) if !kinds.is_empty() => kinds.clone(),
        _ if narrowed => vec![Uptime, Heartbeat],
        _ => Kind::ALL.to_vec(),
    };
    if narrowed && let Some(kind) = kinds.iter().find(|kind| !kind.has_status()) {
        return Err(invalid(format!(
            "{} checks have no status or tags: list only uptime and heartbeat checks, or \
             leave status and tags out",
            kind.path()
        )));
    }
    let query = filters(status, &tags, args.match_any);
    let search = args
        .search
        .as_deref()
        .map(|text| text.trim().to_lowercase())
        .filter(|text| !text.is_empty());
    let mut checks = Vec::new();
    let mut by_kind = Map::new();
    let mut truncated = false;
    for kind in kinds {
        let (items, more) = client.pages(kind.path(), &query)?;
        truncated |= more;
        let mut count = 0;
        for item in &items {
            let row = check_row(kind, item, now, false);
            if search.as_deref().is_none_or(|text| matches(&row, text)) {
                checks.push(Value::Object(row));
                count += 1;
            }
        }
        by_kind.insert(kind.path().into(), json!(count));
    }
    let mut out = Map::new();
    out.insert("total".into(), json!(checks.len()));
    out.insert("byKind".into(), Value::Object(by_kind));
    out.insert("byStatus".into(), Value::Object(by_status(&checks)));
    out.insert("checks".into(), Value::Array(checks));
    if truncated {
        out.insert("truncated".into(), json!(true));
    }
    Ok(out)
}

/// The list filters `StatusCake` applies itself.
fn filters(status: Option<String>, tags: &[String], match_any: Option<bool>) -> Query {
    let mut query = Query::new();
    if let Some(status) = status {
        query.push(("status", status));
    }
    if !tags.is_empty() {
        query.push(("tags", tags.join(",")));
        if match_any == Some(true) {
            query.push(("matchany", "true".into()));
        }
    }
    query
}

/// Whether a check's name or address holds `text` (lowercase).
fn matches(row: &Map<String, Value>, text: &str) -> bool {
    ["name", "websiteUrl"].iter().any(|key| {
        row.get(*key)
            .and_then(Value::as_str)
            .is_some_and(|value| value.to_lowercase().contains(text))
    })
}

/// How many checks are paused, and of the others how many are up and down.
fn by_status(checks: &[Value]) -> Map<String, Value> {
    let mut counts = Map::new();
    for check in checks {
        let key = if check["paused"] == json!(true) {
            "paused"
        } else if let Some(status) = check["status"].as_str() {
            status
        } else {
            continue;
        };
        let count = counts.get(key).and_then(Value::as_u64).unwrap_or_default();
        counts.insert(key.to_owned(), json!(count + 1));
    }
    counts
}

/// A check as the tools show it: its kind, then `StatusCake`'s fields in
/// `camelCase`, with JSON text read as JSON and, for an SSL check, the
/// days its certificate has left. A list leaves out mixed content.
fn check_row(kind: Kind, item: &Value, now: i64, full: bool) -> Map<String, Value> {
    let mut row = Map::new();
    row.insert("kind".into(), json!(kind.path()));
    row.extend(object(item));
    for key in ["customHeader", "postBody"] {
        if let Some(parsed) = row
            .get(key)
            .and_then(Value::as_str)
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
            .filter(Value::is_object)
        {
            row.insert(key.into(), parsed);
        }
    }
    if kind == Ssl {
        if !full {
            row.remove("mixedContent");
        }
        if let Some(until) = row
            .get("validUntil")
            .and_then(Value::as_str)
            .and_then(parse_time)
        {
            row.insert("daysLeft".into(), json!((until - now).div_euclid(DAY)));
        }
    }
    row
}

/// `getCheck`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetCheck {
    kind: Kind,
    check_id: Id,
}

/// One check with every setting.
pub(crate) fn get_check(
    client: &mut Client<'_, impl Transport>,
    args: &GetCheck,
    now: i64,
) -> Result<Map<String, Value>, Failure> {
    let id = args.check_id.digits("checkId")?;
    let answer = client.get(&format!("{}/{id}", args.kind.path()), &Query::new())?;
    Ok(one(
        "check",
        Value::Object(check_row(args.kind, &answer["data"], now, true)),
    ))
}

/// `{key: value}`.
fn one(key: &str, value: Value) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert(key.into(), value);
    out
}

/// `createCheck`'s and `updateCheck`'s input: a check's kind, its id (to
/// change one) and the settings to give it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct CheckInput {
    kind: Kind,
    check_id: Option<Id>,
    name: Option<String>,
    test_type: Option<String>,
    website_url: Option<String>,
    check_rate: Option<u64>,
    period: Option<u64>,
    region: Option<String>,
    regions: Option<Vec<String>>,
    contact_groups: Option<Vec<Id>>,
    tags: Option<Vec<String>>,
    paused: Option<bool>,
    host: Option<String>,
    timeout: Option<u64>,
    confirmation: Option<u64>,
    trigger_rate: Option<u64>,
    find_string: Option<String>,
    do_not_find: Option<bool>,
    include_header: Option<bool>,
    follow_redirects: Option<bool>,
    final_endpoint: Option<String>,
    status_codes: Option<Vec<u16>>,
    custom_header: Option<Map<String, Value>>,
    post_body: Option<Map<String, Value>>,
    post_raw: Option<String>,
    basic_username: Option<String>,
    basic_password: Option<String>,
    user_agent: Option<String>,
    use_jar: Option<bool>,
    enable_ssl_alert: Option<bool>,
    port: Option<u64>,
    dns_server: Option<String>,
    dns_ips: Option<Vec<String>>,
    alert_bigger: Option<u64>,
    alert_slower: Option<u64>,
    alert_smaller: Option<u64>,
    alert_at: Option<Vec<u64>>,
    alert_expiry: Option<bool>,
    alert_broken: Option<bool>,
    alert_mixed: Option<bool>,
    alert_reminder: Option<bool>,
    hostname: Option<String>,
}

/// Makes a check and answers it as `getCheck` does (with a heartbeat
/// check's ping URL).
pub(crate) fn create_check(
    client: &mut Client<'_, impl Transport>,
    args: &CheckInput,
    now: i64,
) -> Result<Map<String, Value>, Failure> {
    if args.check_id.is_some() {
        return Err(invalid(
            "createCheck makes a new check: leave checkId out, or call updateCheck",
        ));
    }
    let missing = missing(args);
    if !missing.is_empty() {
        return Err(invalid(format!(
            "a new {} check needs {}",
            args.kind.path(),
            missing.join(", ")
        )));
    }
    let form = form(args, true)?;
    let kind = args.kind;
    save(client, kind.path(), None, &form, "check", &|data| {
        Value::Object(check_row(kind, data, now, true))
    })
}

/// Changes the settings given (the rest stay) and answers the check.
pub(crate) fn update_check(
    client: &mut Client<'_, impl Transport>,
    args: &CheckInput,
    now: i64,
) -> Result<Map<String, Value>, Failure> {
    let Some(id) = &args.check_id else {
        return Err(invalid(
            "updateCheck needs checkId (listChecks gives it); createCheck makes a new check",
        ));
    };
    let id = id.digits("checkId")?;
    let form = form(args, false)?;
    let kind = args.kind;
    save(client, kind.path(), Some(&id), &form, "check", &|data| {
        Value::Object(check_row(kind, data, now, true))
    })
}

/// Whether `text` holds more than blanks.
fn given(text: Option<&String>) -> bool {
    text.is_some_and(|text| !text.trim().is_empty())
}

/// The settings a new check of its kind cannot do without that `args`
/// leaves out.
fn missing(args: &CheckInput) -> Vec<&'static str> {
    let needs = match args.kind {
        Uptime => vec![
            ("name", given(args.name.as_ref())),
            ("websiteUrl", given(args.website_url.as_ref())),
        ],
        Pagespeed => vec![
            ("name", given(args.name.as_ref())),
            ("websiteUrl", given(args.website_url.as_ref())),
            ("region", given(args.region.as_ref())),
        ],
        Ssl => vec![("websiteUrl", given(args.website_url.as_ref()))],
        Heartbeat => vec![("name", given(args.name.as_ref()))],
    };
    needs
        .into_iter()
        .filter(|(_, given)| !given)
        .map(|(field, _)| field)
        .collect()
}

/// Which kinds take a setting.
const UPTIME: &[Kind] = &[Uptime];
const PAGESPEED: &[Kind] = &[Pagespeed];
const SSL: &[Kind] = &[Ssl];
const NAMED: &[Kind] = &[Uptime, Pagespeed, Heartbeat];
const TESTED: &[Kind] = &[Uptime, Pagespeed, Ssl];
const TAGGED: &[Kind] = &[Uptime, Heartbeat];
const HOSTED: &[Kind] = &[Uptime, Heartbeat];
const BROWSED: &[Kind] = &[Uptime, Ssl];
const ALL: &[Kind] = &Kind::ALL;

/// The uptime check types.
const TEST_TYPES: [&str; 7] = ["DNS", "HEAD", "HTTP", "PING", "SMTP", "SSH", "TCP"];

/// The regions a pagespeed check runs in.
const PAGESPEED_REGIONS: [&str; 11] = [
    "AU", "CA", "DE", "FR", "IN", "JP", "NL", "SG", "UK", "US", "USW",
];

/// The form a create (with the defaults of a new check) or an update
/// sends.
///
/// # Errors
///
/// [`Failure::Connector`] listing every setting the kind does not take or
/// that is out of range.
fn form(args: &CheckInput, creating: bool) -> Result<Form, Failure> {
    let mut fields = Fields {
        kind: args.kind,
        form: Form::default(),
        problems: Vec::new(),
    };
    basics(&mut fields, args, creating);
    uptime_settings(&mut fields, args);
    other_settings(&mut fields, args, creating);
    if fields.problems.is_empty() {
        Ok(fields.form)
    } else {
        Err(invalid(fields.problems.join("; ")))
    }
}

/// What a check is: its name, type, address, how often it runs, where,
/// who hears of it and its tags.
fn basics(fields: &mut Fields, args: &CheckInput, creating: bool) {
    let kind = args.kind;
    let default = |default: Option<u64>| if creating { default } else { None };
    fields.text("name", "name", NAMED, args.name.as_ref());
    if !creating && args.test_type.is_some() {
        fields
            .problems
            .push("testType cannot change: make a new check of the other type".into());
    } else {
        let test_type = args
            .test_type
            .clone()
            .or_else(|| (creating && kind == Uptime).then(|| "HTTP".into()));
        fields.choice(
            "testType",
            "test_type",
            UPTIME,
            test_type.as_ref(),
            &TEST_TYPES,
        );
    }
    fields.text(
        "websiteUrl",
        "website_url",
        TESTED,
        args.website_url.as_ref(),
    );
    if kind == Ssl
        && args
            .website_url
            .as_ref()
            .is_some_and(|url| !url.trim().starts_with("https://"))
    {
        fields
            .problems
            .push("websiteUrl of an SSL check must begin with https://".into());
    }
    let rate = args.check_rate.or_else(|| {
        default(match kind {
            Uptime => Some(300),
            Pagespeed => Some(1800),
            Ssl => Some(86400),
            Heartbeat => None,
        })
    });
    fields.rate(rate);
    let period = args
        .period
        .or_else(|| default((kind == Heartbeat).then_some(1800)));
    fields.number("period", "period", &[Heartbeat], period, 30, 172_800);
    fields.choice(
        "region",
        "region",
        PAGESPEED,
        args.region.as_ref(),
        &PAGESPEED_REGIONS,
    );
    fields.texts("regions", "regions", UPTIME, args.regions.as_ref());
    fields.ids(
        "contactGroups",
        "contact_groups",
        ALL,
        args.contact_groups.as_ref(),
    );
    fields.texts("tags", "tags", TAGGED, args.tags.as_ref());
    fields.flag("paused", "paused", ALL, args.paused);
    fields.text("host", "host", HOSTED, args.host.as_ref());
}

/// How an uptime check tests and decides it is down.
fn uptime_settings(fields: &mut Fields, args: &CheckInput) {
    fields.number("timeout", "timeout", UPTIME, args.timeout, 5, 75);
    fields.number(
        "confirmation",
        "confirmation",
        UPTIME,
        args.confirmation,
        0,
        3,
    );
    fields.number(
        "triggerRate",
        "trigger_rate",
        UPTIME,
        args.trigger_rate,
        0,
        60,
    );
    fields.text(
        "findString",
        "find_string",
        UPTIME,
        args.find_string.as_ref(),
    );
    fields.flag("doNotFind", "do_not_find", UPTIME, args.do_not_find);
    fields.flag(
        "includeHeader",
        "include_header",
        UPTIME,
        args.include_header,
    );
    fields.flag(
        "followRedirects",
        "follow_redirects",
        BROWSED,
        args.follow_redirects,
    );
    fields.text(
        "finalEndpoint",
        "final_endpoint",
        UPTIME,
        args.final_endpoint.as_ref(),
    );
    let codes = args.status_codes.as_ref().map(|codes| {
        codes
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(",")
    });
    fields.text("statusCodes", "status_codes_csv", UPTIME, codes.as_ref());
    let header = args
        .custom_header
        .as_ref()
        .map(|map| Value::Object(map.clone()).to_string());
    fields.text("customHeader", "custom_header", UPTIME, header.as_ref());
    let body = args
        .post_body
        .as_ref()
        .map(|map| Value::Object(map.clone()).to_string());
    fields.text("postBody", "post_body", UPTIME, body.as_ref());
    fields.text("postRaw", "post_raw", UPTIME, args.post_raw.as_ref());
    fields.text(
        "basicUsername",
        "basic_username",
        UPTIME,
        args.basic_username.as_ref(),
    );
    fields.text(
        "basicPassword",
        "basic_password",
        UPTIME,
        args.basic_password.as_ref(),
    );
    fields.text("userAgent", "user_agent", BROWSED, args.user_agent.as_ref());
    fields.flag("useJar", "use_jar", UPTIME, args.use_jar);
    fields.flag(
        "enableSslAlert",
        "enable_ssl_alert",
        UPTIME,
        args.enable_ssl_alert,
    );
    fields.number("port", "port", UPTIME, args.port, 1, 65535);
    fields.text("dnsServer", "dns_server", UPTIME, args.dns_server.as_ref());
    fields.texts("dnsIps", "dns_ips", UPTIME, args.dns_ips.as_ref());
}

/// A pagespeed check's size and speed alerts, and an SSL check's alerts.
fn other_settings(fields: &mut Fields, args: &CheckInput, creating: bool) {
    let most = u64::MAX;
    fields.number(
        "alertBigger",
        "alert_bigger",
        PAGESPEED,
        args.alert_bigger,
        0,
        most,
    );
    fields.number(
        "alertSlower",
        "alert_slower",
        PAGESPEED,
        args.alert_slower,
        0,
        most,
    );
    fields.number(
        "alertSmaller",
        "alert_smaller",
        PAGESPEED,
        args.alert_smaller,
        0,
        most,
    );
    let alert_at = args
        .alert_at
        .clone()
        .or_else(|| (creating && args.kind == Ssl).then(|| vec![1, 7, 30]));
    fields.alert_at(alert_at.as_deref());
    fields.flag("alertExpiry", "alert_expiry", SSL, args.alert_expiry);
    fields.flag("alertBroken", "alert_broken", SSL, args.alert_broken);
    fields.flag("alertMixed", "alert_mixed", SSL, args.alert_mixed);
    fields.flag("alertReminder", "alert_reminder", SSL, args.alert_reminder);
    fields.text("hostname", "hostname", SSL, args.hostname.as_ref());
}

/// A form being filled from a check's settings, with what is wrong.
struct Fields {
    kind: Kind,
    form: Form,
    problems: Vec<String>,
}

impl Fields {
    /// Whether checks of this kind take `field`, noting it when not.
    fn takes(&mut self, field: &str, kinds: &[Kind]) -> bool {
        if kinds.contains(&self.kind) {
            true
        } else {
            self.problems.push(format!(
                "{field} is not a setting of {} checks",
                self.kind.path()
            ));
            false
        }
    }

    /// Text, trimmed.
    fn text(&mut self, field: &str, key: &str, kinds: &[Kind], value: Option<&String>) {
        if let Some(value) = value
            && self.takes(field, kinds)
        {
            self.form.text(key, value.trim());
        }
    }

    /// `true` or `false`.
    fn flag(&mut self, field: &str, key: &str, kinds: &[Kind], value: Option<bool>) {
        if let Some(value) = value
            && self.takes(field, kinds)
        {
            self.form.text(key, value.to_string());
        }
    }

    /// A whole number in `min..=max`.
    fn number(
        &mut self,
        field: &str,
        key: &str,
        kinds: &[Kind],
        value: Option<u64>,
        min: u64,
        max: u64,
    ) {
        if let Some(value) = value
            && self.takes(field, kinds)
        {
            if (min..=max).contains(&value) {
                self.form.text(key, value.to_string());
            } else {
                self.problems
                    .push(format!("{field} must be from {min} to {max}, not {value}"));
            }
        }
    }

    /// The seconds between tests, one of those the kind takes.
    fn rate(&mut self, value: Option<u64>) {
        if let Some(value) = value
            && self.takes("checkRate", TESTED)
        {
            let rates = self.kind.rates();
            if rates.contains(&value) {
                self.form.text("check_rate", value.to_string());
            } else {
                let rates = rates.iter().map(u64::to_string).collect::<Vec<_>>();
                self.problems.push(format!(
                    "checkRate of a {} check must be one of {}, not {value}",
                    self.kind.path(),
                    rates.join(", ")
                ));
            }
        }
    }

    /// One of `choices`, in capitals.
    fn choice(
        &mut self,
        field: &str,
        key: &str,
        kinds: &[Kind],
        value: Option<&String>,
        choices: &[&str],
    ) {
        if let Some(value) = value
            && self.takes(field, kinds)
        {
            let value = value.trim().to_uppercase();
            if choices.contains(&value.as_str()) {
                self.form.text(key, value);
            } else {
                self.problems.push(format!(
                    "{field} {value:?} is not one of {}",
                    choices.join(", ")
                ));
            }
        }
    }

    /// A list (an empty one clears it).
    fn texts(&mut self, field: &str, key: &str, kinds: &[Kind], value: Option<&Vec<String>>) {
        if let Some(value) = value
            && self.takes(field, kinds)
        {
            self.form.list(key, &trimmed(value));
        }
    }

    /// A list of ids (an empty one clears it).
    fn ids(&mut self, field: &str, key: &str, kinds: &[Kind], value: Option<&Vec<Id>>) {
        if let Some(value) = value
            && self.takes(field, kinds)
        {
            let mut ids = Vec::new();
            for id in value {
                match id.digits(field) {
                    Ok(id) => ids.push(id),
                    Err(_) => self
                        .problems
                        .push(format!("{field} holds {id:?}, not an id")),
                }
            }
            self.form.list(key, &ids);
        }
    }

    /// The three days before expiry an SSL check alerts.
    fn alert_at(&mut self, value: Option<&[u64]>) {
        if let Some(value) = value
            && self.takes("alertAt", SSL)
        {
            if value.len() == 3 {
                let days = value.iter().map(u64::to_string).collect::<Vec<_>>();
                self.form.list("alert_at", &days);
            } else {
                self.problems.push(format!(
                    "alertAt must hold exactly 3 days, not {}",
                    value.len()
                ));
            }
        }
    }
}

/// `items` trimmed, without blanks.
pub(crate) fn trimmed(items: &[String]) -> Vec<String> {
    items
        .iter()
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

/// `pauseChecks`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PauseChecks {
    paused: Option<bool>,
    checks: Option<Vec<CheckRef>>,
    tags: Option<Vec<String>>,
    match_any: Option<bool>,
}

/// Pauses (or resumes) the checks given and those with the tags given,
/// reporting each.
pub(crate) fn pause_checks(
    client: &mut Client<'_, impl Transport>,
    args: &PauseChecks,
) -> Result<Map<String, Value>, Failure> {
    let paused = args.paused.unwrap_or(true);
    let mut targets = refs(args.checks.as_deref().unwrap_or_default())?;
    let tags = trimmed(args.tags.as_deref().unwrap_or_default());
    if targets.is_empty() && tags.is_empty() {
        return Err(invalid(
            "give checks ({kind, id}) or tags to say which checks to pause or resume",
        ));
    }
    if !tags.is_empty() {
        let query = filters(None, &tags, args.match_any);
        for kind in [Uptime, Heartbeat] {
            let (items, _) = client.pages(kind.path(), &query)?;
            for item in &items {
                let mut target = Map::new();
                target.insert("kind".into(), json!(kind.path()));
                target.insert("id".into(), item["id"].clone());
                target.insert("name".into(), item["name"].clone());
                targets.push(target);
            }
        }
    }
    let mut form = Form::default();
    form.text("paused", paused.to_string());
    let mut results = Vec::new();
    for target in targets {
        let path = format!(
            "{}/{}",
            target["kind"].as_str().unwrap_or_default(),
            id_text(&target["id"])
        );
        let result = client.attempt(Method::Put, &path, Some(&form))?;
        results.push(outcome(target, result));
    }
    let mut out = Map::new();
    out.insert("paused".into(), json!(paused));
    out.insert(
        "changed".into(),
        json!(
            results
                .iter()
                .filter(|result| result["done"] == json!(true))
                .count()
        ),
    );
    out.insert("results".into(), Value::Array(results));
    Ok(out)
}

/// An id in an answer (text or a number) as text.
fn id_text(id: &Value) -> String {
    id.as_str().map_or_else(|| id.to_string(), str::to_owned)
}

/// `{kind, id}` items for each check given.
///
/// # Errors
///
/// [`Failure::Connector`] when an id is not one.
fn refs(checks: &[CheckRef]) -> Result<Vec<Map<String, Value>>, Failure> {
    checks
        .iter()
        .map(|check| {
            let id = check.id.digits("checks[].id")?;
            let mut target = Map::new();
            target.insert("kind".into(), json!(check.kind.path()));
            target.insert("id".into(), json!(id));
            Ok(target)
        })
        .collect()
}

/// `deleteChecks`' input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct DeleteChecks {
    checks: Vec<CheckRef>,
}

/// Deletes the checks given, reporting each.
pub(crate) fn delete_checks(
    client: &mut Client<'_, impl Transport>,
    args: &DeleteChecks,
) -> Result<Map<String, Value>, Failure> {
    let targets = refs(&args.checks)?;
    if targets.is_empty() {
        return Err(invalid(
            "checks is empty: give the checks to delete as {kind, id}",
        ));
    }
    let mut results = Vec::new();
    for target in targets {
        let path = format!(
            "{}/{}",
            target["kind"].as_str().unwrap_or_default(),
            id_text(&target["id"])
        );
        let result = client.attempt(Method::Delete, &path, None)?;
        results.push(outcome(target, result));
    }
    Ok(deleted(results))
}

/// The answer of a bulk delete: how many went, and each result.
pub(crate) fn deleted(results: Vec<Value>) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert(
        "deleted".into(),
        json!(
            results
                .iter()
                .filter(|result| result["done"] == json!(true))
                .count()
        ),
    );
    out.insert("results".into(), Value::Array(results));
    out
}
