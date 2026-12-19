// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// Input the reading tools refuse before sending, and what they say.
fn reading_refusals() -> Vec<(&'static str, Value, &'static str)> {
    vec![
        ("listQueries", json!({ "page": 0 }), "page must be from 1"),
        (
            "listQueries",
            json!({ "pageSize": 251 }),
            "pageSize must be from 1 to 250",
        ),
        (
            "listQueries",
            json!({ "mine": true, "archived": true }),
            "cannot go together",
        ),
        (
            "getQuery",
            json!({ "queryId": "twelve" }),
            "queryId must be a number",
        ),
        ("getQuery", json!({ "queryId": 0 }), "not \"0\""),
        ("getQuery", json!({ "queryId": -3 }), "not \"-3\""),
        (
            "listDashboards",
            json!({ "page": 0 }),
            "page must be from 1",
        ),
        (
            "listDashboards",
            json!({ "pageSize": 0 }),
            "pageSize must be from 1",
        ),
        (
            "getDashboard",
            json!({ "dashboard": 3, "rows": 201 }),
            "rows must be from 0 to 200",
        ),
        (
            "getDashboard",
            json!({ "dashboard": 3, "waitSeconds": 241 }),
            "waitSeconds",
        ),
        (
            "getDashboard",
            json!({ "dashboard": "sales overview" }),
            "is not a dashboard",
        ),
        (
            "getDashboard",
            json!({ "dashboard": "" }),
            "is not a dashboard",
        ),
        (
            "listDataSources",
            json!({ "maxTables": 0 }),
            "maxTables must be from 1 to 1000",
        ),
        (
            "listDataSources",
            json!({ "waitSeconds": 300 }),
            "waitSeconds",
        ),
        (
            "listDataSources",
            json!({ "dataSourceId": "pg" }),
            "dataSourceId must be a number",
        ),
        (
            "listAlerts",
            json!({ "queryId": "x" }),
            "queryId must be a number",
        ),
        (
            "listAlerts",
            json!({ "state": "firing" }),
            "unknown variant",
        ),
    ]
}

/// Input `runQuery` refuses before sending, and what it says.
fn run_refusals() -> Vec<(&'static str, Value, &'static str)> {
    vec![
        (
            "runQuery",
            json!({ "queryId": 12, "maxRows": 0 }),
            "maxRows must be from 1 to 1000",
        ),
        (
            "runQuery",
            json!({ "queryId": 12, "waitSeconds": 241 }),
            "waitSeconds must be from 0",
        ),
        (
            "runQuery",
            json!({ "queryId": 12, "maxAge": -2 }),
            "maxAge must be -1",
        ),
        (
            "runQuery",
            json!({ "jobId": "abc", "queryId": 12 }),
            "give jobId alone",
        ),
        (
            "runQuery",
            json!({ "jobId": "abc", "dataSourceId": 1 }),
            "give jobId alone",
        ),
        (
            "runQuery",
            json!({ "jobId": "abc", "sql": "select 1" }),
            "give jobId alone",
        ),
        (
            "runQuery",
            json!({ "jobId": "abc", "parameters": {} }),
            "give jobId alone",
        ),
        (
            "runQuery",
            json!({ "jobId": "abc", "maxAge": 0 }),
            "give jobId alone",
        ),
        (
            "runQuery",
            json!({ "queryId": 12, "dataSourceId": 1 }),
            "dataSourceId goes with sql",
        ),
        (
            "runQuery",
            json!({ "queryId": "q12" }),
            "queryId must be a number",
        ),
        (
            "runQuery",
            json!({ "sql": "select 1" }),
            "sql needs dataSourceId",
        ),
        (
            "runQuery",
            json!({ "sql": "select 1", "dataSourceId": "x" }),
            "dataSourceId must be",
        ),
        (
            "runQuery",
            json!({ "sql": "select 1", "queryId": 12 }),
            "not both",
        ),
        (
            "runQuery",
            json!({ "sql": "  ", "jobId": " " }),
            "give queryId",
        ),
    ]
}

/// Input `saveQuery` refuses before sending, and what it says.
fn query_refusals() -> Vec<(&'static str, Value, &'static str)> {
    vec![
        (
            "saveQuery",
            json!({ "archive": true }),
            "archive needs queryId",
        ),
        (
            "saveQuery",
            json!({ "queryId": 12, "archive": true, "name": "x" }),
            "archive goes alone",
        ),
        (
            "saveQuery",
            json!({ "queryId": 12, "archive": true, "parameters": [] }),
            "archive goes alone",
        ),
        (
            "saveQuery",
            json!({ "queryId": 12, "archive": true, "publish": true }),
            "archive goes alone",
        ),
        (
            "saveQuery",
            json!({ "queryId": "x", "archive": true }),
            "queryId must be a number",
        ),
        (
            "saveQuery",
            json!({ "name": "x", "sql": "select 1" }),
            "a new query needs name",
        ),
        ("saveQuery", json!({ "queryId": 12 }), "nothing to change"),
        (
            "saveQuery",
            json!({ "queryId": "x", "name": "y" }),
            "queryId must be a number",
        ),
        ("saveQuery", json!({ "name": " " }), "name is empty"),
        ("saveQuery", json!({ "sql": "" }), "sql is empty"),
        (
            "saveQuery",
            json!({ "dataSourceId": "pg" }),
            "dataSourceId must be a number",
        ),
    ]
}

/// Schedules `saveQuery` refuses before sending.
fn schedule_refusals() -> Vec<(&'static str, Value, &'static str)> {
    let every = |schedule: Value| json!({ "queryId": 12, "schedule": schedule });
    vec![
        (
            "saveQuery",
            every(json!({ "every": 30 })),
            "a minute or more",
        ),
        (
            "saveQuery",
            every(json!({ "every": "2x" })),
            "not an interval",
        ),
        (
            "saveQuery",
            every(json!({ "every": "h" })),
            "not an interval",
        ),
        (
            "saveQuery",
            every(json!({ "every": "99999999999999999w" })),
            "not an interval",
        ),
        (
            "saveQuery",
            every(json!({ "every": "1h", "at": "07:30" })),
            "whole days",
        ),
        (
            "saveQuery",
            every(json!({ "every": "1d", "at": "7:30" })),
            "is not a time",
        ),
        (
            "saveQuery",
            every(json!({ "every": "1d", "at": "24:00" })),
            "is not a time",
        ),
        (
            "saveQuery",
            every(json!({ "every": "1d", "at": "07-30" })),
            "is not a time",
        ),
        (
            "saveQuery",
            every(json!({ "every": "1d", "at": "07:60" })),
            "is not a time",
        ),
        (
            "saveQuery",
            every(json!({ "every": "1d", "weekday": "Monday" })),
            "whole weeks",
        ),
        (
            "saveQuery",
            every(json!({ "every": "1w", "weekday": "Funday" })),
            "is not a day",
        ),
        (
            "saveQuery",
            every(json!({ "every": 3600, "until": "30/06/2027" })),
            "is not a date",
        ),
        (
            "saveQuery",
            every(json!({ "every": 3600, "until": "2027-6-30" })),
            "is not a date",
        ),
        (
            "saveQuery",
            every(json!({ "every": 3600, "until": "2027-06-3x" })),
            "is not a date",
        ),
    ]
}

/// Parameter definitions `saveQuery` refuses before sending.
fn parameter_refusals() -> Vec<(&'static str, Value, &'static str)> {
    let parameter = |parameter: Value| json!({ "queryId": 12, "parameters": [parameter] });
    vec![
        (
            "saveQuery",
            parameter(json!({ "name": " " })),
            "parameters[].name is empty",
        ),
        (
            "saveQuery",
            parameter(json!({ "name": "a", "type": "color" })),
            "has type \"color\"",
        ),
        (
            "saveQuery",
            parameter(json!({ "name": "a", "type": "enum" })),
            "is an enum",
        ),
        (
            "saveQuery",
            parameter(json!({ "name": "a", "type": "enum", "options": [] })),
            "is an enum",
        ),
        (
            "saveQuery",
            parameter(json!({ "name": "a", "type": "query" })),
            "a query's values",
        ),
        (
            "saveQuery",
            parameter(json!({ "name": "a", "type": "query", "queryId": "x" })),
            "queryId must",
        ),
        (
            "saveQuery",
            parameter(json!({ "name": "a", "options": ["x"] })),
            "options go with type enum",
        ),
        (
            "saveQuery",
            json!({ "queryId": 12, "parameters": [{ "name": "a" }, { "name": "a" }] }),
            "given twice",
        ),
    ]
}

/// Input `saveDashboard` refuses before sending, and what it says.
fn other_refusals() -> Vec<(&'static str, Value, &'static str)> {
    let widget = |widget: Value| json!({ "dashboard": 3, "addWidgets": [widget] });
    vec![
        (
            "saveDashboard",
            json!({ "archive": true }),
            "archive needs dashboard",
        ),
        (
            "saveDashboard",
            json!({ "dashboard": 3, "archive": true, "publish": false }),
            "goes alone",
        ),
        (
            "saveDashboard",
            json!({ "dashboard": 3, "archive": true, "removeWidgets": [4] }),
            "goes alone",
        ),
        (
            "saveDashboard",
            json!({ "dashboard": "sales-overview", "name": "x" }),
            "not the slug",
        ),
        (
            "saveDashboard",
            json!({ "dashboard": "a b", "name": "x" }),
            "is not a dashboard",
        ),
        (
            "saveDashboard",
            json!({ "publish": true }),
            "a new dashboard needs a name",
        ),
        (
            "saveDashboard",
            json!({ "name": "x", "removeWidgets": [4] }),
            "no widgets to remove",
        ),
        (
            "saveDashboard",
            json!({ "dashboard": 3 }),
            "nothing to change",
        ),
        ("saveDashboard", json!({ "name": "" }), "name is empty"),
        (
            "saveDashboard",
            json!({ "dashboard": 3, "removeWidgets": ["x"] }),
            "removeWidgets[] must",
        ),
        ("saveDashboard", widget(json!({})), "shows one thing"),
        (
            "saveDashboard",
            widget(json!({ "queryId": 1, "text": "x" })),
            "shows one thing",
        ),
        (
            "saveDashboard",
            widget(json!({ "visualizationId": "x" })),
            "visualizationId must",
        ),
        (
            "saveDashboard",
            widget(json!({ "queryId": "x" })),
            "queryId must",
        ),
        (
            "saveDashboard",
            widget(json!({ "text": "x", "height": 1 })),
            "height must be from 2 to 40",
        ),
        (
            "saveDashboard",
            widget(json!({ "text": "x", "width": "wide" })),
            "unknown variant",
        ),
    ]
}

/// Input `saveAlert` refuses before sending, and what it says.
fn alert_refusals() -> Vec<(&'static str, Value, &'static str)> {
    vec![
        (
            "saveAlert",
            json!({ "delete": true }),
            "delete needs alertId",
        ),
        (
            "saveAlert",
            json!({ "alertId": 4, "delete": true, "muted": true }),
            "goes alone",
        ),
        (
            "saveAlert",
            json!({ "alertId": 4, "delete": true, "name": "x" }),
            "goes alone",
        ),
        (
            "saveAlert",
            json!({ "alertId": "x", "muted": true }),
            "alertId must be a number",
        ),
        (
            "saveAlert",
            json!({ "name": "x", "queryId": 1, "column": "c", "op": "<" }),
            "needs name",
        ),
        (
            "saveAlert",
            json!({ "name": "x", "column": "c", "op": "<", "value": 1 }),
            "needs name",
        ),
        ("saveAlert", json!({ "alertId": 4 }), "nothing to change"),
        ("saveAlert", json!({ "name": " " }), "name is empty"),
        (
            "saveAlert",
            json!({ "queryId": "x" }),
            "queryId must be a number",
        ),
        ("saveAlert", json!({ "column": "" }), "column is empty"),
        (
            "saveAlert",
            json!({ "value": [1] }),
            "value must be a number",
        ),
        (
            "saveAlert",
            json!({ "value": {} }),
            "value must be a number",
        ),
        ("saveAlert", json!({ "op": "=>" }), "unknown variant"),
        (
            "saveAlert",
            json!({ "selector": "last" }),
            "unknown variant",
        ),
    ]
}

#[test]
fn input_redash_would_refuse_is_refused_before_sending() {
    for (tool, body, part) in reading_refusals()
        .into_iter()
        .chain(run_refusals())
        .chain(query_refusals())
        .chain(schedule_refusals())
        .chain(parameter_refusals())
        .chain(other_refusals())
        .chain(alert_refusals())
    {
        refused(tool, &body, part);
    }
}

#[test]
fn the_instance_is_an_https_address_with_its_path() {
    let base = |given: &str| {
        instance(&FakeSettings::new([("instance", given)])).map_err(|failure| match failure {
            Failure::Connector(ConnectorError::InvalidInput(message)) => message,
            other => panic!("{other:?}"),
        })
    };
    for (given, expected) in [
        ("redash.example.com", "https://redash.example.com"),
        ("HTTPS://Redash.Example.com/", "https://redash.example.com"),
        (
            "https://redash.example.com/acme",
            "https://redash.example.com/acme",
        ),
        (
            "https://redash.example.com/acme/queries/12/source?p_since=x",
            "https://redash.example.com/acme",
        ),
        (
            "https://redash.example.com/dashboards/3-sales#top",
            "https://redash.example.com",
        ),
        ("bi.example.com:8443", "https://bi.example.com:8443"),
    ] {
        assert_eq!(base(given).as_deref(), Ok(expected), "{given}");
    }
    for (given, part) in [
        ("http://redash.example.com", "plain http"),
        ("acme", "not the address of a Redash"),
        ("https://redash example.com", "not the address of a Redash"),
        (
            "https://redash.example.com/my org",
            "not the address of a Redash",
        ),
    ] {
        let message = base(given).expect_err(given);
        assert!(message.contains(part), "{given}: {message}");
    }
    let unset = instance(&FakeSettings::new([])).expect_err("no instance");
    assert!(format!("{unset:?}").contains("instance input is not set"));
    let set = FakeSettings::new([("base_url", "https://bi.example.org/redash/")]);
    assert_eq!(
        instance(&set).ok().as_deref(),
        Some("https://bi.example.org/redash")
    );
    let mut transport = FakeTransport::default();
    let message = invalid_of(call_with(
        "listAlerts",
        &json!({}),
        &mut transport,
        &FakeSettings::new([("instance", "http://x.example.com")]),
        &mut Paused::default(),
    ));
    assert!(message.contains("plain http"), "{message}");
}

#[test]
fn ids_come_as_numbers_or_digits() {
    let mut transport = answering(&[json!({ "id": 12, "options": {} })]);
    let answer = ok("getQuery", &json!({ "queryId": " 12 " }), &mut transport);
    assert_eq!(answer["id"], 12);
    assert_eq!(line_of(&transport, 0), "GET api/queries/12");
}
