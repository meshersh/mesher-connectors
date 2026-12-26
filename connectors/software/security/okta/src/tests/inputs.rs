// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! What is refused before anything is sent, and the org's address.

use super::*;

/// A tool, a body it refuses and a part of what it says.
const CASES: &[(&str, &str, &str)] = &[
    ("findUsers", r#"{"limit": 0}"#, "limit must be 1 to 200"),
    ("findUsers", r#"{"limit": 201}"#, "limit must be 1 to 200"),
    ("findUsers", r#"{"query": " "}"#, "query is empty"),
    ("findUsers", r#"{"search": ""}"#, "search is empty"),
    ("findUsers", r#"{"group": ""}"#, "group is empty"),
    (
        "findUsers",
        r#"{"status": ["gone"]}"#,
        "unknown variant `gone`",
    ),
    (
        "findUsers",
        r#"{"group": "Sales", "status": ["active"]}"#,
        "group lists that group's members and takes no other filter",
    ),
    (
        "findUsers",
        r#"{"attributes": {"city eq": "Lisbon"}}"#,
        "attributes.city eq: give a profile attribute's variable name",
    ),
    (
        "findUsers",
        r#"{"attributes": {"": 1}}"#,
        "attributes.: give a profile attribute's variable name",
    ),
    (
        "findUsers",
        r#"{"attributes": {"city": null}}"#,
        "with a text, number or true/false value",
    ),
    ("getUser", r#"{"user": " "}"#, "user is empty"),
    (
        "createUser",
        r#"{"firstName": "A", "lastName": "B", "email": "a.acme.example"}"#,
        "email \"a.acme.example\" is not an email address",
    ),
    (
        "createUser",
        r#"{"firstName": "A", "lastName": "B", "email": "@acme.example"}"#,
        "is not an email address",
    ),
    (
        "createUser",
        r#"{"firstName": "A", "lastName": "B", "email": "a@"}"#,
        "is not an email address",
    ),
    (
        "createUser",
        r#"{"firstName": "", "lastName": "B", "email": "a@acme.example"}"#,
        "firstName is empty",
    ),
    (
        "createUser",
        r#"{"firstName": "A", "lastName": "", "email": "a@acme.example"}"#,
        "lastName is empty",
    ),
    (
        "createUser",
        r#"{"firstName": "A", "lastName": "B", "email": "a@acme.example", "login": ""}"#,
        "login is empty",
    ),
    (
        "createUser",
        r#"{"firstName": "A", "lastName": "B", "email": "a@acme.example", "profile": {"login": "x"}}"#,
        "give login on its own, not in profile",
    ),
    (
        "createUser",
        r#"{"firstName": "A", "lastName": "B", "email": "a@acme.example", "groups": [""]}"#,
        "groups is empty",
    ),
    (
        "updateUser",
        r#"{"user": "", "profile": {"a": 1}}"#,
        "user is empty",
    ),
    (
        "updateUser",
        r#"{"user": "a", "profile": {}}"#,
        "profile is empty",
    ),
    (
        "changeUserStatus",
        r#"{"user": "", "action": "unlock"}"#,
        "user is empty",
    ),
    (
        "changeUserStatus",
        r#"{"user": "a", "action": "suspend", "sendEmail": true}"#,
        "sendEmail goes with activate, reactivate and resetPassword, not with suspend",
    ),
    ("findGroups", r#"{"limit": 500}"#, "limit must be 1 to 200"),
    ("findGroups", r#"{"query": ""}"#, "query is empty"),
    ("findGroups", r#"{"search": ""}"#, "search is empty"),
    ("getGroup", r#"{"group": "a", "limit": 0}"#, "limit must be"),
    ("getGroup", r#"{"group": ""}"#, "group is empty"),
    (
        "saveGroup",
        r#"{"description": "x"}"#,
        "give name to create a group, or group to change one",
    ),
    ("saveGroup", r#"{"name": ""}"#, "name is empty"),
    (
        "saveGroup",
        r#"{"group": "", "name": "x"}"#,
        "group is empty",
    ),
    (
        "saveGroup",
        r#"{"group": "x"}"#,
        "nothing to change: give name or description",
    ),
    (
        "changeGroupMembers",
        r#"{"group": "x"}"#,
        "nothing to change: give add or remove",
    ),
    (
        "changeGroupMembers",
        r#"{"group": "", "add": ["a"]}"#,
        "group is empty",
    ),
    (
        "changeGroupMembers",
        r#"{"group": "00g1contractorsQA05d", "add": [""]}"#,
        "add is empty",
    ),
    ("findApps", r#"{"limit": 0}"#, "limit must be 1 to 200"),
    ("findApps", r#"{"query": ""}"#, "query is empty"),
    ("getApp", r#"{"app": "x", "limit": 0}"#, "limit must be"),
    ("getApp", r#"{"app": ""}"#, "app is empty"),
    (
        "getApp",
        r#"{"app": "x", "userQuery": ""}"#,
        "userQuery is empty",
    ),
    (
        "changeAppAssignments",
        r#"{"app": "x"}"#,
        "nothing to change: give assignUsers, unassignUsers, assignGroups or unassignGroups",
    ),
    (
        "changeAppAssignments",
        r#"{"app": "", "assignUsers": ["a"]}"#,
        "app is empty",
    ),
    (
        "changeAppAssignments",
        r#"{"app": "0oa1salesforceQA0005", "assignUsers": [""]}"#,
        "assignUsers is empty",
    ),
    (
        "changeAppAssignments",
        r#"{"app": "0oa1salesforceQA0005", "unassignUsers": [""]}"#,
        "unassignUsers is empty",
    ),
    (
        "changeAppAssignments",
        r#"{"app": "0oa1salesforceQA0005", "unassignGroups": [""]}"#,
        "unassignGroups is empty",
    ),
    (
        "searchSystemLog",
        r#"{"limit": 0}"#,
        "limit must be 1 to 200",
    ),
    ("searchSystemLog", r#"{"user": ""}"#, "user is empty"),
    (
        "searchSystemLog",
        r#"{"eventTypes": [""]}"#,
        "eventTypes is empty",
    ),
    (
        "searchSystemLog",
        r#"{"eventTypes": ["*"]}"#,
        "eventTypes is empty",
    ),
    ("searchSystemLog", r#"{"ip": ""}"#, "ip is empty"),
    ("searchSystemLog", r#"{"target": ""}"#, "target is empty"),
    ("searchSystemLog", r#"{"filter": ""}"#, "filter is empty"),
    ("searchSystemLog", r#"{"query": ""}"#, "query is empty"),
    (
        "searchSystemLog",
        r#"{"query": "login 01234567890123456789012345678901234567890"}"#,
        "10 words of at most 40 characters",
    ),
    (
        "searchSystemLog",
        r#"{"query": "a b c d e f g h i j k"}"#,
        "at most 10 words",
    ),
    (
        "searchSystemLog",
        r#"{"since": "last week"}"#,
        "since \"last week\" is not a time",
    ),
    (
        "searchSystemLog",
        r#"{"until": "xd"}"#,
        "until \"xd\" is not a time",
    ),
    (
        "searchSystemLog",
        r#"{"since": "1h", "until": "2h"}"#,
        "until is not after since",
    ),
    (
        "searchSystemLog",
        r#"{"cursor": "abc"}"#,
        "cursor: give the nextCursor",
    ),
    (
        "searchSystemLog",
        r#"{"cursor": "1:2"}"#,
        "cursor: give the nextCursor",
    ),
    (
        "searchSystemLog",
        r#"{"cursor": "x:2:c"}"#,
        "cursor: give the nextCursor",
    ),
    (
        "listPolicies",
        r#"{"type": "password", "limit": 21}"#,
        "limit must be 1 to 20",
    ),
    (
        "listPolicies",
        r#"{"type": "password", "query": ""}"#,
        "query is empty",
    ),
];

#[test]
fn bad_input_is_refused_before_anything_is_sent() {
    for (tool, body, part) in CASES {
        let body: Value = serde_json::from_str(body).unwrap();
        let mut transport = FakeTransport::default();
        let message = invalid_of(call(tool, &body, &mut transport));
        assert!(message.contains(part), "{tool} {body}: {message}");
        assert_eq!(transport.sent.len(), 0, "{tool} sent nothing");
    }
    let many = json!({ "group": "x", "add": vec!["a"; 51] });
    let message = invalid_of(call(
        "changeGroupMembers",
        &many,
        &mut FakeTransport::default(),
    ));
    assert_eq!(
        message,
        "51 changes are too many for one call: give at most 50"
    );
}

#[test]
fn the_org_input_is_a_name_an_address_or_an_admin_url() {
    for (org, address) in [
        ("acme", "https://acme.okta.com"),
        (" Acme.okta.com ", "https://acme.okta.com"),
        (
            "https://acme-admin.okta.com/admin/dashboard",
            "https://acme.okta.com",
        ),
        ("dev-123456.okta.com", "https://dev-123456.okta.com"),
        (
            "http://acme.oktapreview.com",
            "https://acme.oktapreview.com",
        ),
        ("acme.okta-emea.com", "https://acme.okta-emea.com"),
        ("acme-admin.okta-gov.com", "https://acme.okta-gov.com"),
        ("acme.okta.mil", "https://acme.okta.mil"),
    ] {
        let settings = FakeSettings::new([("org", org)]);
        assert_eq!(base(&settings).unwrap(), address, "{org}");
    }
    let settings = FakeSettings::new([("base_url", "https://sso.acme.example/")]);
    assert_eq!(base(&settings).unwrap(), "https://sso.acme.example");
    let settings = FakeSettings::new([("org", "acme"), ("base_url", "https://{org}.okta.mil")]);
    assert_eq!(base(&settings).unwrap(), "https://acme.okta.mil");
}

#[test]
fn an_org_okta_could_not_have_is_refused() {
    let long = "a".repeat(64);
    for org in [
        "https://",
        "okta.com",
        "login.acme.example",
        "-acme",
        "acme-",
        "ac_me",
        long.as_str(),
    ] {
        let settings = FakeSettings::new([("org", org)]);
        let mut transport = FakeTransport::default();
        let message = invalid_of(call_with(
            "getAccount",
            &json!({}),
            &mut transport,
            &settings,
        ));
        assert!(message.contains("is not an Okta org"), "{org}: {message}");
    }
    let none = FakeSettings::default();
    let message = invalid_of(call_with(
        "getAccount",
        &json!({}),
        &mut FakeTransport::default(),
        &none,
    ));
    assert!(message.contains("the org input is not set"), "{message}");
}
