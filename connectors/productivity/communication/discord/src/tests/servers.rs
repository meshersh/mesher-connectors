// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{API, BETA_CHANNELS, CHANNELS, GUILDS, REFUSED, ROLES, call, error_of, structured_of};

#[test]
fn lists_every_server_with_its_channels_in_discord_order() {
    let mut transport =
        FakeTransport::answering([(200, GUILDS), (200, CHANNELS), (200, BETA_CHANNELS)]);
    let answer = call("listServers", &json!({}), &mut transport).unwrap();
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/guilds/1000000000000000001/channels")
    );
    assert_eq!(
        structured_of(&answer),
        json!({ "servers": [
            { "id": "1000000000000000001", "name": "Acme", "memberCount": 42, "channels": [
                { "id": "1100000000000000001", "name": "general", "type": "text", "topic": "Anything goes" },
                { "id": "1100000000000000005", "name": "news", "type": "announcement" },
                { "id": "1100000000000000006", "name": "", "type": "text" },
                { "id": "1100000000000000002", "name": "deploys", "type": "text", "category": "Engineering" },
                { "id": "1100000000000000003", "name": "ideas", "type": "forum", "category": "Engineering" }
            ] },
            { "id": "1000000000000000002", "name": "Beta", "channels": [
                { "id": "2100000000000000001", "name": "General", "type": "text" },
                { "id": "2100000000000000002", "name": "random", "type": "text" }
            ] }
        ] })
    );
}

#[test]
fn one_server_by_name_with_voice_channels_and_roles() {
    let mut transport = FakeTransport::answering([(200, GUILDS), (200, CHANNELS), (200, ROLES)]);
    let body = json!({ "guild": "acme", "withRoles": true, "includeVoice": true });
    let answer = structured_of(&call("listServers", &body, &mut transport).unwrap());
    assert_eq!(transport.sent.len(), 3);
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/guilds/1000000000000000001/roles")
    );
    let server = &answer["servers"][0];
    assert_eq!(
        server["channels"][2],
        json!({ "id": "1100000000000000004", "name": "Voice", "type": "voice" })
    );
    assert_eq!(
        server["roles"],
        json!([
            { "id": "1200000000000000001", "name": "Admin", "mentionable": false, "managed": false },
            { "id": "1200000000000000002", "name": "Engineering", "mentionable": true, "managed": false },
            { "id": "1000000000000000001", "name": "@everyone", "mentionable": false, "managed": false }
        ])
    );
}

#[test]
fn many_servers_are_listed_without_channels() {
    let guilds: Vec<_> = (0..11)
        .map(|n| json!({ "id": format!("10000000000000000{n:02}"), "name": format!("S{n}") }))
        .collect();
    let guilds = json!(guilds).to_string();
    let mut transport = FakeTransport::answering([(200, guilds.as_str())]);
    let answer = structured_of(&call("listServers", &json!({}), &mut transport).unwrap());
    assert_eq!(transport.sent.len(), 1);
    assert_eq!(answer["servers"].as_array().unwrap().len(), 11);
    assert_eq!(
        answer["servers"][0],
        json!({ "id": "1000000000000000000", "name": "S0" })
    );
    assert_eq!(
        answer["note"],
        "The bot is in 11 servers: give guild to list one server's channels."
    );
}

#[test]
fn a_full_page_of_servers_is_followed() {
    let page: Vec<_> = (0..200)
        .map(|n| json!({ "id": format!("1{n:018}"), "name": format!("S{n}") }))
        .collect();
    let page = json!(page).to_string();
    let mut transport = FakeTransport::answering([
        (200, page.as_str()),
        (200, r#"[{"id":"2000000000000000000","name":"Last"}]"#),
        (200, "[]"),
    ]);
    let answer =
        structured_of(&call("listServers", &json!({ "guild": "last" }), &mut transport).unwrap());
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/users/@me/guilds?limit=200&after=1000000000000000199&with_counts=true")
    );
    assert_eq!(answer["servers"][0]["name"], "Last");
}

#[test]
fn reading_servers_stops_after_five_pages() {
    let page: Vec<_> = (0..200)
        .map(|n| json!({ "id": format!("1{n:018}"), "name": "S" }))
        .collect();
    let page = json!(page).to_string();
    let mut transport = FakeTransport::answering([(200, page.as_str()); 5]);
    let answer = call("listServers", &json!({ "guild": "nope" }), &mut transport);
    assert_eq!(transport.sent.len(), 5);
    assert!(error_of(answer).contains("and 950 more"));
}

#[test]
fn an_unknown_or_ambiguous_server_is_a_tool_error() {
    let mut transport = FakeTransport::answering([(200, GUILDS)]);
    assert_eq!(
        error_of(call(
            "listServers",
            &json!({ "guild": "Gamma" }),
            &mut transport
        )),
        "the bot is in no server \"Gamma\"; it is in: Acme (1000000000000000001), Beta (1000000000000000002)"
    );
    let twins = r#"[{"id":"1","name":"Acme"},{"id":"2","name":"ACME"}]"#;
    let mut transport = FakeTransport::answering([(200, twins)]);
    assert_eq!(
        error_of(call(
            "listServers",
            &json!({ "guild": "acme" }),
            &mut transport
        )),
        "several servers are named \"acme\": Acme (1), ACME (2); give guild as an id"
    );
    let mut transport = FakeTransport::answering([(200, "[]")]);
    assert_eq!(
        error_of(call(
            "listServers",
            &json!({ "guild": "acme" }),
            &mut transport
        )),
        "the bot is in no server \"acme\"; it is in: none"
    );
}

#[test]
fn every_call_reports_the_api_refusing() {
    let error = "Discord answered 403: Missing Permissions (code 50013)";
    for answers in [
        vec![(403, REFUSED)],
        vec![(200, GUILDS), (403, REFUSED)],
        vec![(200, GUILDS), (200, CHANNELS), (403, REFUSED)],
    ] {
        let mut transport = FakeTransport::answering(answers);
        let body = json!({ "guild": "1000000000000000001", "withRoles": true });
        assert_eq!(error_of(call("listServers", &body, &mut transport)), error);
    }
}
