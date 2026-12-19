// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// The base URL the inputs `pairs` give.
fn base_of(pairs: &[(&str, &str)]) -> Result<String, String> {
    base(&FakeSettings::new(pairs.iter().copied())).map_err(|failure| format!("{failure:?}"))
}

#[test]
fn every_way_to_write_an_account_reaches_its_host() {
    for (account, host) in [
        ("myorg-myaccount", "myorg-myaccount.snowflakecomputing.com"),
        (
            "MyOrg_Name-My_Account",
            "myorg-name-my-account.snowflakecomputing.com",
        ),
        ("myorg.myaccount", "myorg-myaccount.snowflakecomputing.com"),
        (
            "xy12345.us-east-1",
            "xy12345.us-east-1.snowflakecomputing.com",
        ),
        (
            "xy12345.us-east-2.aws",
            "xy12345.us-east-2.aws.snowflakecomputing.com",
        ),
        ("xy12345", "xy12345.snowflakecomputing.com"),
        (
            "https://myorg-myaccount.snowflakecomputing.com/console/login?x=1#y",
            "myorg-myaccount.snowflakecomputing.com",
        ),
        (
            "MYORG-MYACCOUNT.snowflakecomputing.com:443",
            "myorg-myaccount.snowflakecomputing.com",
        ),
        (
            "http://acct.snowflakecomputing.cn",
            "acct.snowflakecomputing.cn",
        ),
        (
            "xy12345.eu-west-1.privatelink.snowflakecomputing.com",
            "xy12345.eu-west-1.privatelink.snowflakecomputing.com",
        ),
    ] {
        assert_eq!(
            base_of(&[("account", account)]),
            Ok(format!("https://{host}")),
            "{account}"
        );
    }
}

#[test]
fn a_base_url_input_places_the_account_or_replaces_it() {
    let privatelink = "https://{account}.privatelink.snowflakecomputing.com/";
    assert_eq!(
        base_of(&[("account", "xy12345.us-east-1"), ("base_url", privatelink)]),
        Ok("https://xy12345.us-east-1.privatelink.snowflakecomputing.com".into())
    );
    assert_eq!(
        base_of(&[
            ("account", "acct.snowflakecomputing.cn"),
            ("base_url", privatelink)
        ]),
        Ok("https://acct.privatelink.snowflakecomputing.com".into())
    );
    assert_eq!(
        base_of(&[("base_url", "https://proxy.example.com/")]),
        Ok("https://proxy.example.com".into())
    );
}

#[test]
fn an_account_that_is_not_one_is_refused() {
    let unset = base_of(&[]).unwrap_err();
    assert!(unset.contains("the account input is not set"), "{unset}");
    for account in [
        "https://app.snowflake.com/myorg/myaccount/#/homepage",
        "snowflake.com",
    ] {
        let message = base_of(&[("account", account)]).unwrap_err();
        assert!(
            message.contains("is Snowsight's address"),
            "{account}: {message}"
        );
    }
    for account in [
        "my account",
        "a..b",
        ".acct",
        "acct.snowflakecomputing.net",
        "user@acct",
    ] {
        let message = base_of(&[("account", account)]).unwrap_err();
        assert!(
            message.contains("is not a Snowflake account identifier"),
            "{account}: {message}"
        );
    }
}

#[test]
fn run_query_refuses_what_it_cannot_send() {
    let handle = "01c1a2b3-0000-7d2e-0000-00a1b2c3d4f2";
    for (body, part) in [
        (json!({}), "give sql (a statement"),
        (json!({ "sql": "  " }), "sql is empty"),
        (json!({ "sql": [] }), "sql as a list holds 1 to 50"),
        (json!({ "sql": ["select 1", " ; "] }), "none of them empty"),
        (json!({ "sql": vec!["select 1"; 51] }), "1 to 50"),
        (
            json!({ "sql": ["a", "b"], "bindings": [1] }),
            "bindings go with a single statement",
        ),
        (
            json!({ "sql": "select ?", "bindings": [{ "type": "WHATEVER", "value": "1" }] }),
            "bindings[0].type must be one of FIXED",
        ),
        (
            json!({ "sql": "select 1", "timeoutSeconds": 604_801 }),
            "timeoutSeconds must be from 0",
        ),
        (
            json!({ "sql": "select 1", "maxRows": 0 }),
            "maxRows must be from 1 to 5000",
        ),
        (
            json!({ "sql": "select 1", "waitSeconds": 241 }),
            "waitSeconds must be from 0 to 240",
        ),
        (
            json!({ "sql": "select 1", "database": "a.b" }),
            "database \"a.b\" is one name",
        ),
        (
            json!({ "sql": "select 1", "schema": "\"x" }),
            "schema \"\\\"x\" is not an object name",
        ),
        (
            json!({ "sql": "select 1", "role": "a.b" }),
            "role \"a.b\" is one name",
        ),
        (
            json!({ "sql": "select 1", "offset": 5 }),
            "offset goes with statementHandle",
        ),
        (
            json!({ "statementHandle": handle, "sql": "select 1" }),
            "give statementHandle alone",
        ),
        (
            json!({ "statementHandle": handle, "bindings": [] }),
            "give statementHandle alone",
        ),
        (
            json!({ "statementHandle": handle, "database": "a" }),
            "give statementHandle alone",
        ),
        (
            json!({ "statementHandle": handle, "schema": "a" }),
            "give statementHandle alone",
        ),
        (
            json!({ "statementHandle": handle, "warehouse": "a" }),
            "give statementHandle alone",
        ),
        (
            json!({ "statementHandle": handle, "role": "a" }),
            "give statementHandle alone",
        ),
        (
            json!({ "statementHandle": handle, "timeoutSeconds": 1 }),
            "give statementHandle alone",
        ),
        (
            json!({ "statementHandle": handle, "queryTag": "a" }),
            "give statementHandle alone",
        ),
        (
            json!({ "statementHandle": "../../oauth" }),
            "statementHandle must be a handle",
        ),
        (
            json!({ "statementHandle": "a".repeat(65) }),
            "statementHandle must be a handle",
        ),
    ] {
        refused("runQuery", &body, part);
    }
    refused(
        "cancelQuery",
        &json!({ "statementHandle": "x y" }),
        "statementHandle must be a handle",
    );
}

#[test]
fn a_list_of_statements_loses_its_trailing_semicolons_and_carries_its_context() {
    let mut transport = answering(&[(
        200,
        json!({ "statementHandle": "h", "statementHandles": [], "data": [] }),
    )]);
    let body = json!({
        "sql": ["use schema sales;", "select 1 ;"],
        "database": "\"Mixed\"",
        "schema": "sales",
        "timeoutSeconds": 0,
        "queryTag": " nightly ",
    });
    ok("runQuery", &body, &mut transport);
    assert_eq!(
        transport.body(0),
        json!({
            "statement": "use schema sales;\nselect 1",
            "timeout": 0,
            "database": "Mixed",
            "schema": "SALES",
            "parameters": { "MULTI_STATEMENT_COUNT": "2", "QUERY_TAG": "nightly" },
        })
    );
}
