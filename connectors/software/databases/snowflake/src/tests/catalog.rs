// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A `SHOW` result with text `columns` and `rows`.
fn shown(columns: &[&str], rows: &Value) -> (u16, Value) {
    let row_type: Vec<Value> = columns
        .iter()
        .map(|name| json!({ "name": name, "type": "text" }))
        .collect();
    (
        200,
        json!({
            "resultSetMetaData": { "rowType": row_type },
            "data": rows,
            "statementHandle": "01c1a2c0-0000-7d2e-0000-00a1b2c3d601",
        }),
    )
}

#[test]
fn a_reached_limit_is_flagged_and_patterns_are_quoted() {
    let mut transport = answering(&[
        shown(&["name"], &json!([["A"], ["B"]])),
        shown(
            &["name", "auto_resume", "running"],
            &json!([["W1", "maybe", "x"], ["W2", 5, true]]),
        ),
    ]);
    let answer = ok(
        "listObjects",
        &json!({ "limit": 2, "like": "o'brien\\_%" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0)["statement"],
        "SHOW DATABASES LIKE 'o''brien\\\\_%' LIMIT 2"
    );
    assert_eq!(
        transport.body(1)["statement"],
        "SHOW WAREHOUSES LIKE 'o''brien\\\\_%'"
    );
    assert_eq!(answer["truncated"], true);
    assert_eq!(
        answer["warehouses"],
        json!([{ "name": "W1" }, { "name": "W2" }])
    );

    let mut transport = answering(&[
        shown(&["name"], &json!([])),
        shown(&["name"], &json!([["W1"], ["W2"]])),
    ]);
    let answer = ok("listObjects", &json!({ "limit": 1 }), &mut transport);
    assert_eq!(answer["warehouses"], json!([{ "name": "W1" }]));
    assert_eq!(answer["truncated"], true);

    let mut transport = answering(&[shown(&["name"], &json!([["PUBLIC"]]))]);
    let answer = ok(
        "listObjects",
        &json!({ "database": "\"My DB\"", "limit": 1 }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0)["statement"],
        "SHOW SCHEMAS IN DATABASE \"My DB\" LIMIT 1"
    );
    assert_eq!(answer["database"], "My DB");
    assert_eq!(answer["truncated"], true);

    let mut transport = answering(&[shown(
        &["name", "kind", "is_hybrid", "rows"],
        &json!([["H", "TABLE", "Y", "12"]]),
    )]);
    let body = json!({ "database": "db", "schema": "s", "limit": 1 });
    let answer = ok("listObjects", &body, &mut transport);
    assert_eq!(
        answer["objects"],
        json!([{ "name": "H", "kind": "HYBRID TABLE", "rowCount": 12 }])
    );
    assert_eq!(answer["truncated"], true);
}

#[test]
fn a_schema_needs_its_database() {
    refused(
        "listObjects",
        &json!({ "schema": "sales" }),
        "schema goes with database",
    );
    refused(
        "listObjects",
        &json!({ "limit": 0 }),
        "limit must be from 1 to 10000",
    );
    refused(
        "listObjects",
        &json!({ "database": "a.b" }),
        "database \"a.b\" is one name",
    );
    refused(
        "listObjects",
        &json!({ "role": "\"x" }),
        "role \"\\\"x\" is not an object name",
    );
}

#[test]
fn a_statement_still_running_after_a_minute_is_a_tool_error() {
    let handle = "01c1a2c0-0000-7d2e-0000-00a1b2c3d699";
    let still = (202, json!({ "statementHandle": handle }));
    let answers: Vec<(u16, Value)> = (0..10).map(|_| still.clone()).collect();
    let mut transport = answering(&answers);
    let mut pause = Paused::default();
    let text = error_of(call_with(
        "listObjects",
        &json!({ "database": "analytics" }),
        &mut transport,
        &settings(),
        &mut pause,
    ));
    assert_eq!(
        text,
        format!(
            "Snowflake is still running `SHOW SCHEMAS IN DATABASE analytics LIMIT 500` after 60 \
             seconds (statement {handle}): runQuery with this statementHandle answers its rows \
             when it ends, and cancelQuery stops it"
        )
    );
}

#[test]
fn a_table_is_named_by_its_parts_or_with_database_and_schema() {
    for (body, statement) in [
        (
            json!({ "table": "sales.orders", "database": "analytics" }),
            "DESCRIBE TABLE analytics.sales.orders",
        ),
        (
            json!({ "table": "orders", "database": "analytics", "schema": "sales" }),
            "DESCRIBE TABLE analytics.sales.orders",
        ),
        (
            json!({ "table": "a.\"b.c\".\"my \"\"t\"\"\"" }),
            "DESCRIBE TABLE a.\"b.c\".\"my \"\"t\"\"\"",
        ),
        (
            json!({ "table": "a.b.\"my-table\"" }),
            "DESCRIBE TABLE a.b.\"my-table\"",
        ),
        (json!({ "table": " a . b . c " }), "DESCRIBE TABLE a.b.c"),
    ] {
        let mut transport =
            answering(&[shown(&["name"], &json!([])), shown(&["name"], &json!([]))]);
        let answer = ok("describeTable", &body, &mut transport);
        assert_eq!(transport.body(0)["statement"], statement, "{body}");
        assert_eq!(answer["columns"], json!([]));
        assert_eq!(answer.get("kind"), None, "not listed: no kind");
    }
    let mut transport = answering(&[shown(&["name"], &json!([])), shown(&["name"], &json!([]))]);
    let answer = ok(
        "describeTable",
        &json!({ "table": "a.b.\"my-table\"" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(1)["statement"],
        "SHOW OBJECTS LIKE 'my-table' IN SCHEMA a.b"
    );
    assert_eq!(answer["name"], "my-table");
}

#[test]
fn a_table_missing_or_doubling_a_part_is_refused() {
    for body in [
        json!({ "table": "orders" }),
        json!({ "table": "orders", "schema": "sales" }),
        json!({ "table": "sales.orders" }),
        json!({ "table": "sales.orders", "schema": "sales" }),
        json!({ "table": "a.b.c", "database": "a" }),
        json!({ "table": "a.b.c.d" }),
    ] {
        refused("describeTable", &body, "needs its database and schema");
    }
    for table in ["\"unclosed", "a.", "a\"b", "\"a\"b", "", "\"\""] {
        refused(
            "describeTable",
            &json!({ "table": table }),
            "is not an object name",
        );
    }
    refused(
        "describeTable",
        &json!({ "table": "a.b.c", "sampleRows": 101 }),
        "sampleRows must be from 0 to 100",
    );
    refused(
        "describeTable",
        &json!({ "table": "a.b.c", "warehouse": "x.y" }),
        "warehouse \"x.y\" is one name",
    );
}

#[test]
fn odd_show_values_are_left_out() {
    let mut transport = answering(&[
        shown(
            &["name", "retention_time", "is_default", "kind"],
            &json!([["A", "x", "no", ""], ["B", true, 1, null]]),
        ),
        shown(&["name"], &json!([])),
    ]);
    let answer = ok("listObjects", &json!({}), &mut transport);
    assert_eq!(
        answer["databases"],
        json!([{ "name": "A" }, { "name": "B" }])
    );
}

#[test]
fn every_name_is_checked_before_anything_is_sent() {
    refused(
        "listObjects",
        &json!({ "database": "a", "schema": "b.c" }),
        "schema \"b.c\" is one name",
    );
    refused(
        "describeTable",
        &json!({ "table": "a.b.c", "role": "x.y" }),
        "role \"x.y\" is one name",
    );
    refused(
        "describeTable",
        &json!({ "table": "c", "database": "x.y", "schema": "b" }),
        "database \"x.y\" is one name",
    );
    refused(
        "describeTable",
        &json!({ "table": "c", "database": "a", "schema": "x.y" }),
        "schema \"x.y\" is one name",
    );
}

#[test]
fn names_that_need_quotes_get_them() {
    let mut transport = answering(&[shown(&["name"], &json!([])), shown(&["name"], &json!([]))]);
    ok(
        "describeTable",
        &json!({ "table": "\"a\" . _tmp . 1st" }),
        &mut transport,
    );
    assert_eq!(
        transport.body(0)["statement"],
        "DESCRIBE TABLE \"a\"._tmp.\"1st\""
    );
}

#[test]
fn a_partition_refused_while_listing_is_a_tool_error() {
    let first = json!({
        "resultSetMetaData": { "partitionInfo": [{ "rowCount": 1 }, { "rowCount": 1 }], "rowType": [{ "name": "name", "type": "text" }] },
        "data": [["A"]],
        "statementHandle": "h1",
    });
    let mut transport = answering(&[(200, first), (500, json!({ "message": "Boom" }))]);
    let text = error_of(call("listObjects", &json!({}), &mut transport));
    assert_eq!(text, "Snowflake answered 500: Boom");
    assert_eq!(
        line_of(&transport, 1),
        "GET api/v2/statements/h1?partition=1"
    );
}

#[test]
fn boolean_flags_read_as_they_are() {
    let mut transport = answering(&[
        shown(&["name", "is_default"], &json!([["A", true], ["B", false]])),
        shown(&["name"], &json!([])),
    ]);
    let answer = ok("listObjects", &json!({}), &mut transport);
    assert_eq!(
        answer["databases"],
        json!([{ "name": "A", "isDefault": true }, { "name": "B" }])
    );
}
