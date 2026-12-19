// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! A test run now from one probe (`/single`) or a traceroute
//! (`/traceroute`), and the account's check slots, SMS credits and probes
//! (`/credits`, `/probes`).

use mesher_connectors_kit::{Failure, Transport, structured};
use mesher_sdk::ToolResponse;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{Client, Query, invalid, list, put, required};

/// The tests `runTest` can run.
const TEST_TYPES: [&str; 10] = [
    "http",
    "httpcustom",
    "tcp",
    "ping",
    "dns",
    "udp",
    "smtp",
    "pop3",
    "imap",
    "traceroute",
];

/// The probe regions a test may run from.
const REGIONS: [&str; 4] = ["EU", "NA", "APAC", "LATAM"];

/// `runTest`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct RunTest {
    target: String,
    #[serde(rename = "type")]
    test_type: Option<String>,
    probe_id: Option<u64>,
    region: Option<String>,
    port: Option<u16>,
    should_contain: Option<String>,
    should_not_contain: Option<String>,
    string_to_send: Option<String>,
    string_to_expect: Option<String>,
    nameserver: Option<String>,
    expected_ip: Option<String>,
}

/// One test of a URL or host now, from one probe (or a region's), or a
/// traceroute to it.
pub(crate) fn run_test(
    client: &mut Client<'_, impl Transport>,
    args: &RunTest,
) -> Result<ToolResponse, Failure> {
    let target = required("target", &args.target)?;
    let (scheme, rest) = match target.split_once("://") {
        Some((scheme, rest)) => (Some(scheme.to_lowercase()), rest),
        None => (None, target.as_str()),
    };
    let test_type = args
        .test_type
        .clone()
        .unwrap_or_else(|| if scheme.is_some() { "http" } else { "ping" }.to_owned());
    if !TEST_TYPES.contains(&test_type.as_str()) {
        return Err(invalid(format!(
            "type {test_type:?} is not one of {}",
            TEST_TYPES.join(", ")
        )));
    }
    let (authority, path) = rest.find('/').map_or((rest, ""), |at| rest.split_at(at));
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) && !port.is_empty() => {
            (host, port.parse::<u16>().ok())
        }
        _ => (authority, None),
    };
    if host.is_empty() {
        return Err(invalid(format!("target {target:?} names no host")));
    }
    let mut query: Query = vec![("host", host.to_owned())];
    if let Some(probe) = args.probe_id {
        query.push(("probeid", probe.to_string()));
    }
    if test_type == "traceroute" {
        if args.region.is_some() {
            return Err(invalid(
                "a traceroute runs from one probe: give probeId, not region",
            ));
        }
        let body = client.get("traceroute", &query)?;
        let trace = &body["traceroute"];
        let mut out = Map::new();
        out.insert("target".into(), json!(host));
        out.insert("type".into(), json!("traceroute"));
        put(&mut out, "probeId", trace.get("probeid").cloned());
        put(&mut out, "probe", trace.get("probedescription").cloned());
        put(&mut out, "traceroute", trace.get("result").cloned());
        return structured(&Value::Object(out));
    }
    query.push(("type", test_type.clone()));
    if let Some(region) = &args.region {
        let region = region.to_uppercase();
        if !REGIONS.contains(&region.as_str()) {
            return Err(invalid(format!(
                "region {region:?} is not one of {}",
                REGIONS.join(", ")
            )));
        }
        query.push(("probe_filters", format!("region: {region}")));
    }
    if test_type.starts_with("http") {
        query.push(("url", if path.is_empty() { "/" } else { path }.to_owned()));
        query.push((
            "encryption",
            (scheme.as_deref() == Some("https")).to_string(),
        ));
    }
    if let Some(port) = args.port.or(port) {
        query.push(("port", port.to_string()));
    }
    for (key, given) in [
        ("shouldcontain", &args.should_contain),
        ("shouldnotcontain", &args.should_not_contain),
        ("stringtosend", &args.string_to_send),
        ("stringtoexpect", &args.string_to_expect),
        ("nameserver", &args.nameserver),
        ("expectedip", &args.expected_ip),
    ] {
        if let Some(given) = given {
            query.push((key, given.clone()));
        }
    }
    let body = client.get("single", &query)?;
    let result = &body["result"];
    let mut out = Map::new();
    out.insert("target".into(), json!(target));
    out.insert("type".into(), json!(test_type));
    for (key, name) in [
        ("status", "status"),
        ("responsetime", "responseMs"),
        ("statusdesc", "statusDesc"),
        ("statusdesclong", "statusDescLong"),
        ("probeid", "probeId"),
        ("probedesc", "probe"),
    ] {
        put(&mut out, name, result.get(key).cloned());
    }
    structured(&Value::Object(out))
}

/// `getAccount`'s input.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct GetAccount {
    include_inactive_probes: Option<bool>,
}

/// The account's check slots and SMS credits, and Pingdom's probes.
pub(crate) fn get_account(
    client: &mut Client<'_, impl Transport>,
    args: &GetAccount,
) -> Result<ToolResponse, Failure> {
    let credits = client.get("credits", &Query::new())?;
    let mut query = Query::new();
    if !args.include_inactive_probes.unwrap_or(false) {
        query.push(("onlyactive", "true".to_owned()));
    }
    let probes = client.get("probes", &query)?;
    let credits = &credits["credits"];
    let mut slots = Map::new();
    for (key, name) in [
        ("checklimit", "checkLimit"),
        ("availablechecks", "availableChecks"),
        ("useddefault", "usedUptimeChecks"),
        ("usedtransaction", "usedTransactionChecks"),
        ("availablesms", "availableSms"),
        ("availablesmstests", "availableSmsTests"),
        ("autofillsms", "autoFillSms"),
        ("autofillsms_amount", "autoFillSmsAmount"),
        ("autofillsms_when_left", "autoFillSmsWhenLeft"),
        ("max_sms_overage", "maxSmsOverage"),
        ("availablerumsites", "availableRumSites"),
        ("usedrumsites", "usedRumSites"),
    ] {
        put(&mut slots, name, credits.get(key).cloned());
    }
    let probes: Vec<Value> = list(&probes["probes"])
        .iter()
        .map(|probe| {
            let mut out = Map::new();
            for (key, name) in [
                ("id", "id"),
                ("name", "name"),
                ("city", "city"),
                ("country", "country"),
                ("countryiso", "countryIso"),
                ("region", "region"),
                ("active", "active"),
                ("ip", "ip"),
                ("ipv6", "ipv6"),
                ("hostname", "hostname"),
            ] {
                put(&mut out, name, probe.get(key).cloned());
            }
            Value::Object(out)
        })
        .collect();
    structured(&json!({ "credits": slots, "probeCount": probes.len(), "probes": probes }))
}
