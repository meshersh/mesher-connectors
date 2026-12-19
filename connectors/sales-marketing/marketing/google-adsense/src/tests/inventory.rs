// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{ACCOUNT, API, CLIENT, answer_of, call, clients, invalid_of, refused, units};

/// The account by its publisher ID, so no lookup is sent.
const PUB: &str = "pub-1234567890123456";

#[test]
fn sites_are_filtered_by_state_and_domain() {
    let sites = json!({ "sites": [
        { "name": format!("{ACCOUNT}/sites/a"), "domain": "blog.example.com", "state": "READY", "autoAdsEnabled": true, "reportingDimensionId": "ca-pub-1:blog" },
        { "name": format!("{ACCOUNT}/sites/b"), "domain": "shop.example.com", "state": "NEEDS_ATTENTION" },
        { "name": format!("{ACCOUNT}/sites/c"), "domain": "other.org", "state": "READY" }
    ] })
    .to_string();
    let ask = |body| {
        let (out, _) = answer_of("listSites", &body, std::slice::from_ref(&sites));
        out["sites"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["domain"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(ask(json!({ "account": PUB })).len(), 3);
    assert_eq!(
        ask(json!({ "account": PUB, "state": "READY", "search": "EXAMPLE" })),
        ["blog.example.com"]
    );
    assert_eq!(
        ask(json!({ "account": PUB, "state": "NEEDS_ATTENTION" })),
        ["shop.example.com"]
    );
    for state in ["REQUIRES_REVIEW", "GETTING_READY"] {
        assert_eq!(ask(json!({ "account": PUB, "state": state })).len(), 0);
    }
    let (out, _) = answer_of(
        "listSites",
        &json!({ "account": PUB }),
        std::slice::from_ref(&sites),
    );
    assert_eq!(
        out["sites"][0],
        json!({ "site": format!("{ACCOUNT}/sites/a"), "domain": "blog.example.com", "state": "READY", "autoAdsEnabled": true, "reportingDimensionId": "ca-pub-1:blog" })
    );
    assert!(refused("listSites", &json!({ "state": "GONE" })).contains("GONE"));
}

#[test]
fn ad_units_come_from_the_content_clients() {
    let unit_list = units(&[("1", "Sidebar", "ACTIVE"), ("2", "Footer", "ARCHIVED")]);
    let (out, transport) = answer_of(
        "listAdUnits",
        &json!({ "account": PUB }),
        &[clients(), unit_list.clone()],
    );
    assert_eq!(transport.sent[0].url, format!("{API}/{ACCOUNT}/adclients"));
    assert_eq!(transport.sent[1].url, format!("{API}/{CLIENT}/adunits"));
    assert_eq!(
        out["adClients"][0],
        json!({ "adClient": CLIENT, "id": "ca-pub-1234567890123456", "productCode": "AFC", "state": "READY" })
    );
    assert_eq!(out["adClients"][1]["productCode"], "AFS");
    assert_eq!(
        out["adUnits"][0],
        json!({
            "adUnit": format!("{CLIENT}/adunits/1"),
            "displayName": "Sidebar",
            "state": "ACTIVE",
            "type": "DISPLAY",
            "size": "300x250",
            "reportingDimensionId": "ca-pub-1234567890123456:1",
            "adClient": CLIENT
        })
    );
    for (body, names) in [
        (
            json!({ "account": PUB, "state": "ARCHIVED" }),
            vec!["Footer"],
        ),
        (
            json!({ "account": PUB, "state": "ACTIVE" }),
            vec!["Sidebar"],
        ),
        (json!({ "account": PUB, "search": "foot" }), vec!["Footer"]),
    ] {
        let (out, _) = answer_of("listAdUnits", &body, &[clients(), unit_list.clone()]);
        let got: Vec<&str> = out["adUnits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["displayName"].as_str().unwrap())
            .collect();
        assert_eq!(got, names, "{body}");
    }
    let (_, transport) = answer_of(
        "listAdUnits",
        &json!({ "account": PUB, "adClient": "partner-pub-1234567890123456" }),
        &[clients(), "{}".into()],
    );
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/{ACCOUNT}/adclients/partner-pub-1234567890123456/adunits")
    );
    let mut transport = FakeTransport::answering([(200, clients().as_str())]);
    let message = invalid_of(call(
        "listAdUnits",
        &json!({ "account": PUB, "adClient": "ca-nope" }),
        &mut transport,
    ));
    assert!(
        message.starts_with("no ad client matches \"ca-nope\": the account has"),
        "{message}"
    );
}

#[test]
fn channels_are_listed_with_their_ad_units() {
    let custom = json!({ "customChannels": [
        { "name": format!("{CLIENT}/customchannels/9"), "displayName": "Home", "active": true, "reportingDimensionId": "ca-pub-1:9" },
        { "name": format!("{CLIENT}/customchannels/8"), "displayName": "Articles" }
    ] })
    .to_string();
    let url = json!({ "urlChannels": [
        { "name": format!("{CLIENT}/urlchannels/5"), "uriPattern": "example.com/home", "reportingDimensionId": "ca-pub-1:5" },
        { "name": format!("{CLIENT}/urlchannels/6"), "uriPattern": "example.com/blog" }
    ] })
    .to_string();
    let empty = String::from("{}");
    let (out, transport) = answer_of(
        "listChannels",
        &json!({ "account": PUB, "search": "home", "withAdUnits": true }),
        &[
            clients(),
            custom.clone(),
            units(&[("1", "Sidebar", "ACTIVE")]),
            url.clone(),
            empty.clone(),
            empty.clone(),
        ],
    );
    let sent: Vec<&str> = transport.sent.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(sent[1], format!("{API}/{CLIENT}/customchannels"));
    assert_eq!(
        sent[2],
        format!("{API}/{CLIENT}/customchannels/9:listLinkedAdUnits")
    );
    assert_eq!(sent[3], format!("{API}/{CLIENT}/urlchannels"));
    assert_eq!(sent.len(), 6, "both ad clients are listed");
    assert_eq!(
        out["customChannels"],
        json!([{
            "customChannel": format!("{CLIENT}/customchannels/9"),
            "displayName": "Home",
            "active": true,
            "reportingDimensionId": "ca-pub-1:9",
            "adClient": CLIENT,
            "adUnits": [{
                "adUnit": format!("{CLIENT}/adunits/1"),
                "displayName": "Sidebar",
                "state": "ACTIVE",
                "type": "DISPLAY",
                "size": "300x250",
                "reportingDimensionId": "ca-pub-1234567890123456:1",
                "adClient": CLIENT
            }]
        }])
    );
    assert_eq!(
        out["urlChannels"],
        json!([{ "urlChannel": format!("{CLIENT}/urlchannels/5"), "uriPattern": "example.com/home", "reportingDimensionId": "ca-pub-1:5", "adClient": CLIENT }])
    );
    let (out, transport) = answer_of(
        "listChannels",
        &json!({ "account": PUB, "adClient": CLIENT }),
        &[clients(), custom, url],
    );
    assert_eq!(transport.sent.len(), 3);
    assert_eq!(out["customChannels"].as_array().unwrap().len(), 2);
    assert!(out["customChannels"][1].get("adUnits").is_none());
}

#[test]
fn site_code_comes_from_the_content_client() {
    let code = json!({ "adCode": "<script>", "ampHead": "<amp-head>", "ampBody": "<amp-body>" })
        .to_string();
    let tag = json!({ "tag": "<script tag>", "errorProtectionCode": "<script ep>" }).to_string();
    let (out, transport) = answer_of(
        "getAdCode",
        &json!({ "account": PUB, "adBlockingRecovery": true }),
        &[clients(), code.clone(), tag],
    );
    assert_eq!(transport.sent[1].url, format!("{API}/{CLIENT}/adcode"));
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/{ACCOUNT}/adBlockingRecoveryTag")
    );
    assert_eq!(
        out,
        json!({
            "account": ACCOUNT,
            "adClient": CLIENT,
            "adCode": "<script>",
            "ampHead": "<amp-head>",
            "ampBody": "<amp-body>",
            "adBlockingRecovery": { "tag": "<script tag>", "errorProtectionCode": "<script ep>" }
        })
    );
    let only_search = json!({ "adClients": [{ "name": "x", "productCode": "AFS" }] }).to_string();
    let mut transport = FakeTransport::answering([(200, only_search.as_str())]);
    let message = invalid_of(call(
        "getAdCode",
        &json!({ "account": PUB }),
        &mut transport,
    ));
    assert!(
        message.contains("no AdSense for Content ad client"),
        "{message}"
    );
    let two = json!({ "adClients": [
        { "name": "a", "productCode": "AFC" },
        { "name": "b", "productCode": "AFC" }
    ] })
    .to_string();
    let mut transport = FakeTransport::answering([(200, two.as_str())]);
    let message = invalid_of(call(
        "getAdCode",
        &json!({ "account": PUB }),
        &mut transport,
    ));
    assert_eq!(message, "pass adClient: a (AFC), b (AFC)");
}

#[test]
fn ad_unit_code_is_found_by_resource_name_id_or_name() {
    let code = json!({ "adCode": "<ins>" }).to_string();
    let name = format!("{CLIENT}/adunits/7");
    let (out, transport) = answer_of(
        "getAdCode",
        &json!({ "account": PUB, "adUnit": name }),
        std::slice::from_ref(&code),
    );
    assert_eq!(transport.sent[0].url, format!("{API}/{name}/adcode"));
    assert_eq!(
        out,
        json!({ "account": ACCOUNT, "adUnit": name, "adCode": "<ins>" })
    );
    let list = units(&[
        ("1", "Sidebar", "ACTIVE"),
        ("2", "Sidebar wide", "ACTIVE"),
        ("3", "Top", "ACTIVE"),
    ]);
    for (wanted, id) in [
        ("ca-pub-1234567890123456:2", "2"),
        ("sidebar", "1"),
        ("3", "3"),
        ("wide", "2"),
    ] {
        let (out, _) = answer_of(
            "getAdCode",
            &json!({ "account": PUB, "adUnit": wanted }),
            &[clients(), list.clone(), code.clone()],
        );
        assert_eq!(out["adUnit"], format!("{CLIENT}/adunits/{id}"), "{wanted}");
    }
    let ask = |unit: &str| {
        let mut transport = FakeTransport::answering(
            [(200, clients()), (200, list.clone())]
                .iter()
                .map(|(s, b)| (*s, b.as_str())),
        );
        invalid_of(call(
            "getAdCode",
            &json!({ "account": PUB, "adUnit": unit }),
            &mut transport,
        ))
    };
    assert_eq!(
        ask("nope"),
        "no ad unit matches \"nope\": listAdUnits lists them"
    );
    assert!(ask("side").starts_with("pass adUnit as its resource name: 2 match:"));
    for bad in [
        format!("{ACCOUNT}/sites/x"),
        format!("{CLIENT}/adunits/../x"),
        format!("{CLIENT}/adunits/a?b"),
    ] {
        let message = refused("getAdCode", &json!({ "account": PUB, "adUnit": bad }));
        assert!(
            message.contains("is not an ad unit's resource name"),
            "{message}"
        );
    }
}

#[test]
fn an_ad_client_that_matches_none_is_refused_everywhere() {
    for (tool, body) in [
        (
            "listChannels",
            json!({ "account": PUB, "adClient": "ca-nope" }),
        ),
        (
            "getAdCode",
            json!({ "account": PUB, "adClient": "ca-nope" }),
        ),
        (
            "getAdCode",
            json!({ "account": PUB, "adClient": "ca-nope", "adUnit": "Sidebar" }),
        ),
    ] {
        let mut transport = FakeTransport::answering([(200, clients().as_str())]);
        let message = invalid_of(call(tool, &body, &mut transport));
        assert!(
            message.starts_with("no ad client matches"),
            "{tool}: {message}"
        );
    }
}
