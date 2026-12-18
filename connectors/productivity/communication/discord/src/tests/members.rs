// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::FakeTransport;
use mesher_sdk::http::Method;
use serde_json::json;

use super::{API, GUILDS, REFUSED, ROLES, call, error_of, invalid_of, structured_of};

const GUILD: &str = "1000000000000000001";

const MEMBERS: &str = r#"[
    {"user":{"id":"1400000000000000001","username":"ada","global_name":"Ada","bot":false},"nick":"Ada L.",
     "roles":["1200000000000000002","1200000000000000001"],"joined_at":"2025-03-01T12:00:00.000000+00:00",
     "deaf":false,"mute":false,"flags":0},
    {"user":{"id":"1400000000000000003","username":"adabot","bot":true},"roles":[]}]"#;

#[test]
fn finds_members_with_their_roles_by_name() {
    let mut transport = FakeTransport::answering([(200, GUILDS), (200, MEMBERS), (200, ROLES)]);
    let body = json!({ "guild": "Acme", "query": "@ada", "limit": 10 });
    let answer = structured_of(&call("findMembers", &body, &mut transport).unwrap());
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/guilds/{GUILD}/members/search?query=ada&limit=10")
    );
    assert_eq!(transport.sent[2].url, format!("{API}/guilds/{GUILD}/roles"));
    assert_eq!(
        answer,
        json!({
            "guildId": GUILD,
            "members": [
                {
                    "id": "1400000000000000001", "username": "ada", "globalName": "Ada", "nick": "Ada L.", "bot": false,
                    "joinedAt": "2025-03-01T12:00:00.000000+00:00",
                    "roles": [{ "id": "1200000000000000001", "name": "Admin" }, { "id": "1200000000000000002", "name": "Engineering" }]
                },
                { "id": "1400000000000000003", "username": "adabot", "bot": true, "roles": [] }
            ]
        })
    );
}

#[test]
fn finding_members_refuses_bad_input_and_reports_refusals() {
    let mut transport = FakeTransport::default();
    for (body, message) in [
        (
            json!({ "guild": GUILD, "query": "a", "limit": 0 }),
            "limit must be 1 to 1000",
        ),
        (
            json!({ "guild": GUILD, "query": "a", "limit": 1001 }),
            "limit must be 1 to 1000",
        ),
        (
            json!({ "guild": GUILD, "query": " @ " }),
            "query must name the start of a username or nickname",
        ),
    ] {
        assert_eq!(
            invalid_of(call("findMembers", &body, &mut transport)),
            message
        );
    }
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
    let error = "Discord answered 403: Missing Permissions (code 50013)";
    for (guild, answers) in [
        ("Acme", vec![(403, REFUSED)]),
        (GUILD, vec![(403, REFUSED)]),
        (GUILD, vec![(200, MEMBERS), (403, REFUSED)]),
    ] {
        let mut transport = FakeTransport::answering(answers);
        let body = json!({ "guild": guild, "query": "ada" });
        assert_eq!(error_of(call("findMembers", &body, &mut transport)), error);
    }
    let mut transport = FakeTransport::answering([(200, GUILDS)]);
    let body = json!({ "guild": "Nope", "query": "ada" });
    assert!(
        error_of(call("findMembers", &body, &mut transport)).starts_with("the bot is in no server")
    );
}

#[test]
fn adds_and_removes_a_role_by_name_or_id() {
    let mut transport =
        FakeTransport::answering([(200, ROLES), (204, ""), (200, ROLES), (204, "")]);
    let body = json!({ "guild": GUILD, "userId": "1400000000000000001", "role": "engineering", "action": "add" });
    let answer = structured_of(&call("manageRoles", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[1].method, Method::Put);
    assert_eq!(
        transport.sent[1].url,
        format!("{API}/guilds/{GUILD}/members/1400000000000000001/roles/1200000000000000002")
    );
    assert_eq!(
        answer,
        json!({
            "guildId": GUILD, "userId": "1400000000000000001",
            "role": { "id": "1200000000000000002", "name": "Engineering" }, "action": "add"
        })
    );
    let body = json!({ "guild": GUILD, "userId": "1400000000000000001", "role": "1200000000000000001", "action": "remove" });
    let answer = structured_of(&call("manageRoles", &body, &mut transport).unwrap());
    assert_eq!(transport.sent[3].method, Method::Delete);
    assert_eq!(answer["role"]["name"], "Admin");
    assert_eq!(answer["action"], "remove");
}

#[test]
fn an_unknown_or_ambiguous_role_is_a_tool_error() {
    let twins = r#"[{"id":"1","name":"Mod"},{"id":"2","name":"mod"}]"#;
    let mut transport = FakeTransport::answering([(200, ROLES), (200, twins)]);
    let body = json!({ "guild": GUILD, "userId": "1", "role": "@Ops", "action": "add" });
    assert_eq!(
        error_of(call("manageRoles", &body, &mut transport)),
        "no role \"Ops\" in the server; roles: Admin, Engineering, @everyone"
    );
    let body = json!({ "guild": GUILD, "userId": "1", "role": "mod", "action": "add" });
    assert_eq!(
        error_of(call("manageRoles", &body, &mut transport)),
        "several roles are named \"mod\": 1, 2; give the role's id"
    );
}

#[test]
fn managing_roles_refuses_bad_input_and_reports_refusals() {
    let mut transport = FakeTransport::default();
    let body = json!({ "guild": GUILD, "userId": "ada", "role": "Admin", "action": "add" });
    assert!(invalid_of(call("manageRoles", &body, &mut transport)).starts_with("userId must be"));
    let body = json!({ "guild": GUILD, "userId": "1", "role": "Admin", "action": "toggle" });
    assert!(matches!(
        call("manageRoles", &body, &mut transport),
        Err(mesher_sdk::ConnectorError::InvalidInput(_))
    ));
    assert_eq!(transport.sent.len(), 0, "nothing is sent");
    let error = "Discord answered 403: Missing Permissions (code 50013)";
    for (guild, answers) in [
        ("Acme", vec![(403, REFUSED)]),
        (GUILD, vec![(403, REFUSED)]),
        (GUILD, vec![(200, ROLES), (403, REFUSED)]),
    ] {
        let mut transport = FakeTransport::answering(answers);
        let body = json!({ "guild": guild, "userId": "1", "role": "Admin", "action": "add" });
        assert_eq!(error_of(call("manageRoles", &body, &mut transport)), error);
    }
}
