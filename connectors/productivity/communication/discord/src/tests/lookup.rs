// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Channels named by name, found in a server or across them.

use mesher_connectors_kit::fake::FakeTransport;
use serde_json::json;

use super::{
    API, BETA_CHANNELS, CHANNELS, GUILDS, REFUSED, call, error_of, invalid_of, structured_of,
};
use crate::lookup::{kind_name, link};

#[test]
fn a_channel_by_name_in_a_server_named_by_name() {
    let mut transport = FakeTransport::answering([(200, GUILDS), (200, CHANNELS), (200, "[]")]);
    let body = json!({ "guild": " Acme ", "channel": "#Deploys" });
    let answer = structured_of(&call("readMessages", &body, &mut transport).unwrap());
    assert_eq!(answer["channelId"], "1100000000000000002");
    assert_eq!(
        transport.sent[2].url,
        format!("{API}/channels/1100000000000000002/messages?limit=50")
    );
}

#[test]
fn a_channel_by_name_in_a_server_named_by_id_needs_no_server_list() {
    let mut transport = FakeTransport::answering([(200, BETA_CHANNELS), (200, "[]")]);
    let body = json!({ "guild": "1000000000000000002", "channel": "general" });
    let answer = structured_of(&call("readMessages", &body, &mut transport).unwrap());
    assert_eq!(answer["channelId"], "2100000000000000001");
    assert_eq!(
        transport.sent[0].url,
        format!("{API}/guilds/1000000000000000002/channels")
    );
}

#[test]
fn a_channel_named_without_its_server_is_searched_in_every_server() {
    let mut transport = FakeTransport::answering([
        (200, GUILDS),
        (200, CHANNELS),
        (200, BETA_CHANNELS),
        (200, "[]"),
    ]);
    let body = json!({ "channel": "random" });
    let answer = structured_of(&call("readMessages", &body, &mut transport).unwrap());
    assert_eq!(answer["channelId"], "2100000000000000002");

    let mut transport =
        FakeTransport::answering([(200, GUILDS), (200, CHANNELS), (200, BETA_CHANNELS)]);
    let text = error_of(call(
        "readMessages",
        &json!({ "channel": "general" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "several channels are named #general: 1100000000000000001 in server 1000000000000000001, \
         2100000000000000001 in server 1000000000000000002; give channelId or guild"
    );
}

#[test]
fn a_missing_channel_lists_the_ones_there_are() {
    let mut transport = FakeTransport::answering([(200, BETA_CHANNELS)]);
    let body = json!({ "guild": "1000000000000000002", "channel": "engineering" });
    assert_eq!(
        error_of(call("readMessages", &body, &mut transport)),
        "no channel #engineering the bot can see; channels: General, random"
    );
    // Categories are not channels to read; nameless channels are skipped.
    let mut transport = FakeTransport::answering([(200, CHANNELS)]);
    let body = json!({ "guild": "1000000000000000001", "channel": "Engineering" });
    assert_eq!(
        error_of(call("readMessages", &body, &mut transport)),
        "no channel #engineering the bot can see; channels: ideas, deploys, general, Voice, news"
    );
    let mut transport = FakeTransport::answering([(200, "[]")]);
    assert_eq!(
        error_of(call(
            "readMessages",
            &json!({ "channel": "x" }),
            &mut transport
        )),
        "no channel #x the bot can see; channels: none"
    );
}

#[test]
fn among_many_servers_a_channel_needs_its_server() {
    let guilds: Vec<_> = (0..11)
        .map(|n| json!({ "id": format!("10000000000000000{n:02}"), "name": "S" }))
        .collect();
    let guilds = json!(guilds).to_string();
    let mut transport = FakeTransport::answering([(200, guilds.as_str())]);
    assert_eq!(
        error_of(call(
            "readMessages",
            &json!({ "channel": "general" }),
            &mut transport
        )),
        "the bot is in 11 servers: give guild (its id or name) with channel"
    );
}

#[test]
fn a_channel_is_named_one_way() {
    let mut transport = FakeTransport::default();
    for body in [
        json!({}),
        json!({ "channelId": "1", "channel": "general" }),
        json!({ "guild": "Acme" }),
    ] {
        assert_eq!(
            invalid_of(call("readMessages", &body, &mut transport)),
            "give channelId, or channel (its name) with guild, not both"
        );
    }
    assert_eq!(
        invalid_of(call(
            "readMessages",
            &json!({ "channelId": "general" }),
            &mut transport
        )),
        "channelId must be a Discord id (a snowflake of digits, such as 1234567890123456789), not \"general\""
    );
    assert_eq!(
        invalid_of(call(
            "readMessages",
            &json!({ "channelId": "99999999999999999999" }),
            &mut transport
        )),
        "channelId must be a Discord id (a snowflake of digits, such as 1234567890123456789), not \"99999999999999999999\""
    );
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
}

#[test]
fn every_lookup_reports_the_api_refusing() {
    let error = "Discord answered 403: Missing Permissions (code 50013)";
    for (body, answers) in [
        (json!({ "channel": "general" }), vec![(403, REFUSED)]),
        (
            json!({ "channel": "general" }),
            vec![(200, GUILDS), (403, REFUSED)],
        ),
        (
            json!({ "guild": "Acme", "channel": "general" }),
            vec![(403, REFUSED)],
        ),
        (
            json!({ "guild": "Zeta", "channel": "general" }),
            vec![(200, GUILDS)],
        ),
    ] {
        let mut transport = FakeTransport::answering(answers);
        let text = error_of(call("readMessages", &body, &mut transport));
        assert!(
            text == error || text.starts_with("the bot is in no server"),
            "{text}"
        );
    }
}

#[test]
fn channel_types_and_links_read_as_discord_shows_them() {
    let names: Vec<&str> = [0, 1, 2, 3, 4, 5, 10, 11, 12, 13, 14, 15, 16, 99]
        .into_iter()
        .map(kind_name)
        .collect();
    assert_eq!(
        names,
        [
            "text",
            "dm",
            "voice",
            "group-dm",
            "category",
            "announcement",
            "announcement-thread",
            "public-thread",
            "private-thread",
            "stage",
            "directory",
            "forum",
            "media",
            "other"
        ]
    );
    assert_eq!(
        link(None, "2", Some("3")),
        "https://discord.com/channels/@me/2/3"
    );
    assert_eq!(
        link(Some("1"), "2", None),
        "https://discord.com/channels/1/2"
    );
}
