// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

//! Refusals, names, cursors, and the filters and answers the worked
//! examples do not show.

use super::*;

const ADA: &str = "00u1ada0LovelaceQA5d";

/// The query parameter `key` of the `n`th request, decoded.
fn param(transport: &FakeTransport, n: usize, key: &str) -> Option<String> {
    let (_, query) = transport.sent[n].url.split_once('?')?;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
        .map(decode)
}

#[test]
fn refusals_quote_okta_and_say_what_to_do() {
    let causes = json!({
        "errorCode": "E0000001", "errorSummary": "Api validation failed: login.",
        "errorCauses": [
            { "errorSummary": "login: An object with this field already exists" },
            { "errorSummary": "email: Does not match required pattern" },
        ],
    });
    let token = json!({ "errorCode": "E0000011", "errorSummary": "Invalid token provided" });
    let limit = json!({ "errorCode": "E0000047", "errorSummary": "API call exceeded rate limit due to too many requests." });
    for (status, body, said) in [
        (
            400,
            causes.to_string(),
            "Okta answered 400: Api validation failed: login (E0000001): login: An object with \
             this field already exists; email: Does not match required pattern",
        ),
        (
            401,
            token.to_string(),
            "Okta answered 401: Invalid token provided (E0000011). The API token was refused, or \
             https://acme.okta.com is not your Okta org (Okta answers both alike). Tokens expire \
             after 30 days without use, and stop working when the admin who made them is \
             deactivated: make one (https://developer.okta.com/docs/guides/create-an-api-token/main/), \
             then run mesher okta tools auth logout and auth login again",
        ),
        (
            429,
            limit.to_string(),
            "Okta answered 429: API call exceeded rate limit due to too many requests \
             (E0000047). Too many requests for the org's rate limit: wait a minute and retry",
        ),
        (
            404,
            r#"{"errorSummary": "Gone"}"#.into(),
            "Okta answered 404: Gone",
        ),
        (
            502,
            "Bad gateway\n".into(),
            "Okta answered 502: Bad gateway",
        ),
        (503, String::new(), "Okta answered 503"),
    ] {
        let mut transport = FakeTransport::answering([(status, body.as_str())]);
        let got = error_of(call("getAccount", &json!({}), &mut transport));
        assert_eq!(got, said);
    }
}

#[test]
fn a_name_must_match_exactly_one() {
    let group = |id: &str, name: &str| json!({ "id": id, "profile": { "name": name } });
    let body = json!({ "group": "eng", "add": [ADA] });
    for (found, said) in [
        (
            json!([]),
            "no group is named \"eng\": check the name, or give its id",
        ),
        (
            json!([group("g1", "Engineering"), group("g2", "English")]),
            "no group is named exactly \"eng\": give the full name or the id of one of g1 \
             (Engineering), g2 (English)",
        ),
        (
            json!([
                group("g1", "Eng"),
                group("g2", "ENG"),
                group("g3", "Engineering")
            ]),
            "more than one group is named exactly \"eng\": give the full name or the id of one \
             of g1 (Eng), g2 (ENG)",
        ),
    ] {
        let mut transport = answering(&[(200, found)]);
        assert_eq!(
            error_of(call("changeGroupMembers", &body, &mut transport)),
            said
        );
        assert_eq!(transport.sent.len(), 1, "nothing changed");
    }
    let mut transport = answering(&[(200, json!([{ "id": "a1", "label": "Git" }]))]);
    let got = error_of(call("getApp", &json!({ "app": "GitHub" }), &mut transport));
    assert!(
        got.starts_with("no app is named exactly \"GitHub\""),
        "{got}"
    );
}

#[test]
fn lookups_that_fail_stop_a_tool_that_needs_them() {
    let refusal: Value = serde_json::from_str(REFUSAL).unwrap();
    for (tool, body) in [
        ("saveGroup", json!({ "group": "Sales", "name": "x" })),
        (
            "changeGroupMembers",
            json!({ "group": "Sales", "add": [ADA] }),
        ),
        (
            "changeAppAssignments",
            json!({ "app": "Box", "assignUsers": [ADA] }),
        ),
    ] {
        let mut transport = answering(&[(403, refusal.clone())]);
        assert_eq!(error_of(call(tool, &body, &mut transport)), REFUSED);
        let mut transport = FakeTransport::new([Err(HttpError::Transport("reset".into()))]);
        assert!(call(tool, &body, &mut transport).is_err(), "{tool}");
    }
}

#[test]
fn a_user_who_cannot_be_found_is_a_result_of_the_batch() {
    let missing = json!({ "errorCode": "E0000007", "errorSummary": "Not found" });
    let body =
        json!({ "app": "0oa1salesforceQA0005", "assignUsers": ["dan"], "unassignUsers": ["eve"] });
    let mut transport = answering(&[(404, missing.clone()), (404, missing)]);
    let got = ok("changeAppAssignments", &body, &mut transport);
    assert_eq!(got["changed"], 0);
    assert_eq!(got["failed"], 2);
    let error = "Okta answered 404: Not found (E0000007)";
    assert_eq!(
        got["results"],
        json!([
            { "action": "assign", "user": "dan", "ok": false, "error": error },
            { "action": "unassign", "user": "eve", "ok": false, "error": error },
        ])
    );
    for body in [
        json!({ "app": "0oa1salesforceQA0005", "assignUsers": ["dan"] }),
        json!({ "app": "0oa1salesforceQA0005", "unassignUsers": ["dan"] }),
    ] {
        let mut transport = FakeTransport::new([Err(HttpError::Transport("reset".into()))]);
        assert!(call("changeAppAssignments", &body, &mut transport).is_err());
    }
}

#[test]
fn a_sign_out_needs_no_other_action() {
    let ada = json!({ "id": ADA, "status": "ACTIVE", "profile": { "login": "ada" } });
    let mut transport = answering(&[(200, ada.clone()), (204, json!({})), (200, ada)]);
    let body = json!({ "user": ADA, "action": "signOut" });
    let got = ok("changeUserStatus", &body, &mut transport);
    assert_eq!(got["signedOut"], true);
    assert_eq!(got["status"], "ACTIVE");
    let sent = line_of(&transport, 1);
    assert_eq!(
        sent,
        format!("DELETE /api/v1/users/{ADA}/sessions?oauthTokens=true")
    );
}

#[test]
fn a_refused_change_after_a_sign_out_says_the_user_was_signed_out() {
    let refusal: Value = serde_json::from_str(REFUSAL).unwrap();
    let ada = json!({ "id": ADA, "status": "STAGED", "profile": {} });
    let mut transport = answering(&[(200, ada.clone()), (204, json!({})), (403, refusal.clone())]);
    let body = json!({ "user": ADA, "action": "suspend", "signOut": true });
    assert_eq!(
        error_of(call("changeUserStatus", &body, &mut transport)),
        format!("{REFUSED}. The user was already signed out of Okta, but not changed")
    );
    let mut transport = answering(&[(200, ada), (403, refusal)]);
    let body = json!({ "user": ADA, "action": "suspend" });
    let got = error_of(call("changeUserStatus", &body, &mut transport));
    assert_eq!(got, REFUSED);
}

#[test]
fn every_action_has_its_own_path() {
    for (action, step) in [
        ("activate", "activate?sendEmail=true"),
        ("reactivate", "reactivate?sendEmail=true"),
        ("suspend", "suspend"),
        ("unsuspend", "unsuspend"),
        ("unlock", "unlock"),
        ("deactivate", "deactivate"),
        ("resetPassword", "reset_password?sendEmail=true"),
        ("expirePassword", "expire_password"),
        ("resetFactors", "reset_factors"),
    ] {
        let user = json!({ "id": ADA, "profile": {} });
        let mut transport = answering(&[(200, user.clone()), (200, json!({})), (200, user)]);
        let body = json!({ "user": ADA, "action": action });
        let got = ok("changeUserStatus", &body, &mut transport);
        assert_eq!(got["action"], action);
        assert_eq!(got["link"], Value::Null);
        assert_eq!(
            line_of(&transport, 1),
            format!("POST /api/v1/users/{ADA}/lifecycle/{step}")
        );
    }
}

#[test]
fn user_filters_combine_into_one_search() {
    let body = json!({
        "query": "O\"Neil", "status": ["staged", "provisioned", "active", "recovery",
            "password_expired", "suspended", "deprovisioned"],
        "attributes": { "level": 3, "remote": true }, "search": "created gt \"2026-12-01\" or id pr",
        "cursor": "c 1",
    });
    let mut transport = answering(&[(200, json!([]))]);
    let got = ok("findUsers", &body, &mut transport);
    assert_eq!(got, json!({ "users": [], "nextCursor": null }));
    assert_eq!(
        param(&transport, 0, "search").unwrap(),
        "(profile.firstName sw \"O\\\"Neil\" or profile.lastName sw \"O\\\"Neil\" or \
         profile.displayName sw \"O\\\"Neil\" or profile.email sw \"O\\\"Neil\" or \
         profile.login sw \"O\\\"Neil\") and (status eq \"STAGED\" or status eq \"PROVISIONED\" \
         or status eq \"ACTIVE\" or status eq \"RECOVERY\" or status eq \"PASSWORD_EXPIRED\" or \
         status eq \"SUSPENDED\" or status eq \"DEPROVISIONED\") and profile.level eq 3 and \
         profile.remote eq true and (created gt \"2026-12-01\" or id pr)"
    );
    assert_eq!(param(&transport, 0, "after").unwrap(), "c 1");
    let mut transport = answering(&[(200, json!([])), (200, json!([]))]);
    ok("findUsers", &json!({}), &mut transport);
    assert_eq!(line_of(&transport, 0), "GET /api/v1/users?limit=25");
    ok("findUsers", &json!({ "search": "id pr" }), &mut transport);
    assert_eq!(param(&transport, 1, "search").unwrap(), "id pr");
}

#[test]
fn group_and_app_filters() {
    for (kind, name) in [("app_group", "APP_GROUP"), ("built_in", "BUILT_IN")] {
        let mut transport = answering(&[(200, json!([]))]);
        let body = json!({ "type": kind, "search": "id pr", "cursor": "c" });
        ok("findGroups", &body, &mut transport);
        assert_eq!(
            param(&transport, 0, "search").unwrap(),
            format!("type eq \"{name}\" and (id pr)")
        );
        assert_eq!(param(&transport, 0, "after").unwrap(), "c");
    }
    let mut transport = answering(&[
        (200, json!({ "id": "a" })),
        (200, json!([])),
        (200, json!([{ "id": "u", "scope": "NEW" }])),
    ]);
    let body = json!({ "app": "0oa1salesforceQA0005", "userQuery": "ad", "cursor": "c" });
    let got = ok("getApp", &body, &mut transport);
    assert_eq!(got["users"][0]["assignedBy"], Value::Null);
    assert_eq!(param(&transport, 2, "q").unwrap(), "ad");
    assert_eq!(param(&transport, 2, "after").unwrap(), "c");
}

#[test]
fn log_filters_and_times() {
    for (outcome, name) in [
        ("success", "SUCCESS"),
        ("allow", "ALLOW"),
        ("deny", "DENY"),
        ("challenge", "CHALLENGE"),
        ("skipped", "SKIPPED"),
        ("unknown", "UNKNOWN"),
    ] {
        let mut transport = answering(&[(200, json!([]))]);
        let body = json!({ "outcome": outcome, "user": ADA, "ip": "203.0.113.7",
            "filter": "severity eq \"WARN\"", "query": "vpn", "since": "90m" });
        ok("searchSystemLog", &body, &mut transport);
        assert_eq!(
            param(&transport, 0, "filter").unwrap(),
            format!(
                "(actor.id eq \"{ADA}\" or target.id eq \"{ADA}\") and outcome.result eq \
                 \"{name}\" and client.ipAddress eq \"203.0.113.7\" and (severity eq \"WARN\")"
            )
        );
        assert_eq!(param(&transport, 0, "q").unwrap(), "vpn");
        let since = param(&transport, 0, "since").unwrap();
        assert_eq!(since, "2026-12-26T07:30:00.000Z");
    }
    let mut transport = answering(&[(200, json!([]))]);
    let body = json!({ "filter": "severity eq \"WARN\"" });
    let got = ok("searchSystemLog", &body, &mut transport);
    assert_eq!(got["since"], "2026-12-19T09:00:00.000Z");
    let filter = param(&transport, 0, "filter").unwrap();
    assert_eq!(filter, "severity eq \"WARN\"");
}

#[test]
fn a_log_cursor_keeps_the_first_call_s_times() {
    let page = |next: &str| {
        let mut page = response(200, "[]");
        let own = format!("<{BASE}/api/v1/logs?limit=1>; rel=\"self\"");
        let next = format!("{own}, <{BASE}/api/v1/logs?after={next}&limit=1>; rel=\"next\"");
        page.headers.push(("link".into(), next));
        Ok(page)
    };
    let mut transport = FakeTransport::new([page("17%3A1"), page("17%3A2")]);
    let got = ok("searchSystemLog", &json!({ "since": "1h" }), &mut transport);
    assert_eq!(got["nextCursor"], format!("{}::17:1", NOW - 3600));
    let body = json!({ "since": "5m", "cursor": got["nextCursor"] });
    let got = ok("searchSystemLog", &body, &mut transport);
    assert_eq!(got["nextCursor"], format!("{}::17:2", NOW - 3600));
    let since = param(&transport, 1, "since").unwrap();
    assert_eq!(since, "2026-12-26T08:00:00.000Z");
    assert_eq!(param(&transport, 1, "after").unwrap(), "17:1");
    assert_eq!(param(&transport, 1, "until"), None);
}

#[test]
fn every_policy_type_has_okta_s_name() {
    for (kind, name) in [
        ("access_policy", "ACCESS_POLICY"),
        ("mfa_enroll", "MFA_ENROLL"),
        ("profile_enrollment", "PROFILE_ENROLLMENT"),
        ("idp_discovery", "IDP_DISCOVERY"),
        ("post_auth_session", "POST_AUTH_SESSION"),
        ("entity_risk", "ENTITY_RISK"),
    ] {
        let mut transport = answering(&[(200, json!([]))]);
        ok("listPolicies", &json!({ "type": kind }), &mut transport);
        assert_eq!(param(&transport, 0, "type").unwrap(), name);
    }
}

#[test]
fn cursors_are_read_from_the_next_link_only() {
    let next = |link: &str| {
        let mut page = response(200, "[]");
        page.headers.push(("date".into(), "x".into()));
        page.headers.push(("link".into(), link.into()));
        next_cursor(&page)
    };
    assert_eq!(next("<https://a/x?after=1>; rel=\"self\""), None);
    assert_eq!(next("<https://a/x>; rel=\"next\""), None);
    assert_eq!(next("https://a/x?after=1; rel=\"next\""), None);
    assert_eq!(next("<https://a/x?limit=1>; rel=\"next\""), None);
    let cursor = next("<https://a/x?limit=1&after=a%2Bb%zz%4>; rel=\"next\"");
    assert_eq!(cursor.as_deref(), Some("a+b%zz%4"));
}

#[test]
fn odd_users_are_shown_as_far_as_they_go() {
    assert_eq!(users::name(&json!({ "displayName": "Ada L." })), "Ada L.");
    let mut transport = answering(&[(200, json!({ "id": ADA }))]);
    let body = json!({ "user": "me", "include": [] });
    let got = ok("getUser", &body, &mut transport);
    assert_eq!(got["profile"], Value::Null);
    assert_eq!(got["name"], "");
}
