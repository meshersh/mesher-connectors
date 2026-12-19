// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

const HANDLE: &str = "01c1a2b3-0000-7d2e-0000-00a1b2c3d4f2";

/// Snowflake's 202 for a statement still running.
fn still(handle: &str) -> (u16, Value) {
    (
        202,
        json!({ "code": "333334", "message": "Asynchronous execution in progress.", "statementHandle": handle }),
    )
}

/// A finished result of one text column `A` with `data`.
fn done(handle: &str, data: &Value) -> (u16, Value) {
    (
        200,
        json!({
            "resultSetMetaData": { "rowType": [{ "name": "A", "type": "text" }] },
            "data": data,
            "statementHandle": handle,
        }),
    )
}

#[test]
fn a_statement_held_past_45_seconds_is_checked_with_growing_pauses() {
    let mut answers = vec![still(HANDLE)];
    answers.extend((0..6).map(|n| {
        if n == 2 {
            (
                429,
                json!({ "code": "390505", "message": "Too many requests." }),
            )
        } else {
            still(HANDLE)
        }
    }));
    let mut transport = answering(&answers);
    let mut pause = Paused::default();
    let body = json!({ "sql": "select 1" });
    let answer = structured_of(
        &call_with("runQuery", &body, &mut transport, &settings(), &mut pause).unwrap(),
    );
    assert_eq!(pause.0, [1, 1, 2, 3, 5, 3]);
    assert_eq!(
        answer,
        json!({ "status": "running", "statementHandle": HANDLE, "waitedSeconds": 60 })
    );
    assert_eq!(transport.sent.len(), 7);
    assert_eq!(line_of(&transport, 0), "POST api/v2/statements");
    assert_eq!(
        line_of(&transport, 6),
        format!("GET api/v2/statements/{HANDLE}")
    );
}

#[test]
fn a_short_wait_starts_the_statement_asynchronously() {
    let answers: Vec<(u16, Value)> = (0..6).map(|_| still(HANDLE)).collect();
    let mut transport = answering(&answers);
    let mut pause = Paused::default();
    let body = json!({ "sql": "select 1", "waitSeconds": 10 });
    let answer = structured_of(
        &call_with("runQuery", &body, &mut transport, &settings(), &mut pause).unwrap(),
    );
    assert_eq!(pause.0, [1, 1, 2, 3, 3]);
    assert_eq!(answer["waitedSeconds"], 10);
    assert_eq!(line_of(&transport, 0), "POST api/v2/statements?async=true");
    assert_eq!(transport.sent.len(), 6, "the POST and five checks");
}

#[test]
fn a_handle_is_checked_at_once_then_paged() {
    let mut transport = answering(&[still(HANDLE)]);
    let body = json!({ "statementHandle": HANDLE, "waitSeconds": 0 });
    let answer = ok("runQuery", &body, &mut transport);
    assert_eq!(answer["status"], "running");
    assert_eq!(answer["waitedSeconds"], 0);
    let rows = json!([["a"], ["b"], ["c"]]);
    for (offset, max, expected) in [
        (
            1,
            1,
            json!({ "rows": [{ "A": "b" }], "offset": 1, "truncated": true, "nextOffset": 2 }),
        ),
        (
            5,
            10,
            json!({ "rows": [], "offset": 5, "truncated": false }),
        ),
        (
            u64::MAX,
            10,
            json!({ "rows": [], "offset": u64::MAX, "truncated": false }),
        ),
    ] {
        let mut transport = answering(&[done(HANDLE, &rows)]);
        let body = json!({ "statementHandle": HANDLE, "offset": offset, "maxRows": max });
        let answer = ok("runQuery", &body, &mut transport);
        assert_eq!(
            answer["rowCount"], 3,
            "without partitionInfo, the rows sent"
        );
        for (key, value) in expected.as_object().unwrap() {
            assert_eq!(&answer[key], value, "{offset} {key}");
        }
    }
}

#[test]
fn a_statement_that_fails_quotes_snowflake() {
    let failure = json!({
        "code": "000904",
        "message": "SQL compilation error: error line 1 at position 7\ninvalid identifier 'NOPE'",
        "sqlState": "42000",
        "statementHandle": HANDLE,
    });
    let mut transport = answering(&[(422, failure)]);
    let text = error_of(call(
        "runQuery",
        &json!({ "sql": "select nope" }),
        &mut transport,
    ));
    assert_eq!(
        text,
        "Snowflake answered 422: SQL compilation error: error line 1 at position 7\ninvalid \
         identifier 'NOPE' (code 000904)"
    );
}

#[test]
fn refusals_say_what_to_do() {
    let page = "<!DOCTYPE html><html><head><title>File not Found</title></head></html>";
    for (status, body, said) in [
        (
            404,
            page,
            "Snowflake answered 404 with a web page, not its API: no Snowflake account answers at this address. Check the account input",
        ),
        (
            502,
            page,
            "Snowflake answered 502 with a web page, not its API: is the account input your account identifier?",
        ),
        (
            503,
            "upstream connect error",
            "Snowflake answered 503: upstream connect error",
        ),
        (
            400,
            r#"{"code": "390142"}"#,
            "Snowflake answered 400 (code 390142)",
        ),
        (405, "", "Snowflake answered 405"),
        (
            401,
            r#"{"code": "394400", "message": "Programmatic access token is invalid."}"#,
            "Snowflake answered 401: Programmatic access token is invalid. (code 394400). The token was refused: a programmatic access token expires (after 15 days",
        ),
        (
            403,
            "{}",
            "Snowflake answered 403. Snowflake refused the request: a network policy",
        ),
        (
            429,
            r#"{"code": "390505", "message": "Too many requests."}"#,
            "Snowflake answered 429: Too many requests. (code 390505). Too many requests or statements at once",
        ),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        let text = error_of(call(
            "runQuery",
            &json!({ "sql": "select 1" }),
            &mut transport,
        ));
        assert!(text.starts_with(said), "{status}: {text}");
    }
}

#[test]
fn unreadable_answers_are_upstream_errors() {
    for (body, answer, said) in [
        (
            json!({ "sql": "select 1" }),
            (200, "<html>"),
            "is the account input your account identifier?",
        ),
        (json!({ "sql": "select 1" }), (202, "nope"), "not JSON"),
        (
            json!({ "statementHandle": HANDLE }),
            (200, "nope"),
            "not JSON",
        ),
    ] {
        let mut transport = FakeTransport::answering([answer]);
        let message = upstream_of(call("runQuery", &body, &mut transport));
        assert!(message.contains(said), "{message}");
    }
}

#[test]
fn a_202_without_a_handle_is_a_tool_error() {
    for (body, said) in [
        (json!({ "message": "Overloaded" }), "Overloaded"),
        (json!({}), "no message"),
    ] {
        let mut transport = answering(&[(202, body)]);
        let text = error_of(call(
            "runQuery",
            &json!({ "sql": "select 1" }),
            &mut transport,
        ));
        assert_eq!(
            text,
            format!("Snowflake answered 202 without a statement handle: {said}")
        );
    }
}

#[test]
fn an_unreadable_gzipped_partition_is_an_upstream_error() {
    let first = json!({
        "resultSetMetaData": { "numRows": 2, "partitionInfo": [{ "rowCount": 1 }, { "rowCount": 1 }], "rowType": [{ "name": "A", "type": "text" }] },
        "data": [["a"]],
        "statementHandle": HANDLE,
    });
    let mut broken = gzipped("{\"data\": [[\"b\"]]}");
    broken.truncate(12);
    let mut transport = FakeTransport::new([
        Ok(response(200, &first.to_string())),
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: broken,
        }),
    ]);
    let message = upstream_of(call(
        "runQuery",
        &json!({ "sql": "select a" }),
        &mut transport,
    ));
    assert!(
        message.starts_with("Snowflake sent a gzipped answer that could not be read"),
        "{message}"
    );
    assert_eq!(
        line_of(&transport, 1),
        format!("GET api/v2/statements/{HANDLE}?partition=1")
    );
}

#[test]
fn a_statement_of_a_list_still_running_is_shown_as_such() {
    let children = [
        "01c1a2b5-0000-7d2e-0000-00a1b2c3d521",
        "01c1a2b5-0000-7d2e-0000-00a1b2c3d522",
    ];
    let mut answers = vec![(
        200,
        json!({ "statementHandle": "01c1a2b5-0000-7d2e-0000-00a1b2c3d520", "statementHandles": children, "data": [["Multiple statements executed successfully."]] }),
    )];
    answers.push(done(children[0], &json!([["ok"]])));
    answers.extend((0..40).map(|_| still(children[1])));
    let mut transport = answering(&answers);
    let mut pause = Paused::default();
    let body = json!({ "sql": ["select 1", "call slow()"], "maxRows": 1 });
    let answer = structured_of(
        &call_with("runQuery", &body, &mut transport, &settings(), &mut pause).unwrap(),
    );
    assert_eq!(pause.0.iter().sum::<u64>(), 60);
    assert_eq!(
        answer["statements"],
        json!([
            { "statementHandle": children[0], "columns": [{ "name": "A", "type": "VARCHAR" }], "rows": [{ "A": "ok" }], "rowCount": 1, "truncated": false },
            { "status": "running", "statementHandle": children[1] },
        ])
    );
    assert_eq!(
        transport.body(0)["parameters"],
        json!({ "MULTI_STATEMENT_COUNT": "2" })
    );
    assert_eq!(transport.body(0)["statement"], "select 1;\ncall slow()");
}

#[test]
fn a_single_statement_naming_itself_in_statement_handles_is_one_result() {
    let mut transport = answering(&[(
        200,
        json!({ "statementHandle": HANDLE, "statementHandles": [HANDLE], "data": [["x"]], "resultSetMetaData": { "rowType": [{ "name": "A", "type": "text" }] } }),
    )]);
    let answer = ok(
        "runQuery",
        &json!({ "sql": "select 'x' as a" }),
        &mut transport,
    );
    assert_eq!(answer["rows"], json!([{ "A": "x" }]));
}

#[test]
fn bindings_are_typed_from_their_json() {
    let mut transport = answering(&[done(HANDLE, &json!([]))]);
    let body = json!({
        "sql": "insert into t values (?, ?, ?, ?, ?, ?, ?, ?)",
        "bindings": [1.5, 7, true, null, { "a": 1 }, [1, 2], "x", { "type": "date", "value": 1_797_552_000_000_i64 }],
    });
    ok("runQuery", &body, &mut transport);
    assert_eq!(
        transport.body(0)["bindings"],
        json!({
            "1": { "type": "REAL", "value": "1.5" },
            "2": { "type": "FIXED", "value": "7" },
            "3": { "type": "BOOLEAN", "value": "true" },
            "4": { "type": "TEXT", "value": null },
            "5": { "type": "TEXT", "value": "{\"a\":1}" },
            "6": { "type": "TEXT", "value": "[1,2]" },
            "7": { "type": "TEXT", "value": "x" },
            "8": { "type": "DATE", "value": "1797552000000" },
        })
    );
}

#[test]
fn the_warehouse_and_role_inputs_apply_unless_a_call_names_its_own() {
    let settings = FakeSettings::new([
        ("account", "myorg-analytics"),
        ("warehouse", "reporting_wh"),
        ("role", "\"Analyst Team\""),
    ]);
    for (body, warehouse, role) in [
        (json!({ "sql": "select 1" }), "REPORTING_WH", "Analyst Team"),
        (
            json!({ "sql": "select 1", "warehouse": "\"adhoc\"", "role": "sysadmin" }),
            "adhoc",
            "SYSADMIN",
        ),
    ] {
        let mut transport = answering(&[done(HANDLE, &json!([]))]);
        call_with(
            "runQuery",
            &body,
            &mut transport,
            &settings,
            &mut Paused::default(),
        )
        .unwrap();
        assert_eq!(transport.body(0)["warehouse"], warehouse);
        assert_eq!(transport.body(0)["role"], role);
    }
    let settings = FakeSettings::new([("account", "myorg-analytics"), ("warehouse", "a.b")]);
    let message = invalid_of(call_with(
        "runQuery",
        &json!({ "sql": "select 1" }),
        &mut FakeTransport::default(),
        &settings,
        &mut Paused::default(),
    ));
    assert!(
        message.starts_with("the warehouse input \"a.b\" is one name"),
        "{message}"
    );
}

#[test]
fn cancelling_quotes_a_refusal_and_reads_the_answer() {
    let failure = json!({ "code": "000709", "message": format!("Statement {HANDLE} not found"), "sqlState": "02000" });
    let mut transport = answering(&[(422, failure)]);
    let text = error_of(call(
        "cancelQuery",
        &json!({ "statementHandle": HANDLE }),
        &mut transport,
    ));
    assert_eq!(
        text,
        format!("Snowflake answered 422: Statement {HANDLE} not found (code 000709)")
    );
    let mut transport = FakeTransport::answering([(200, "nope")]);
    let message = upstream_of(call(
        "cancelQuery",
        &json!({ "statementHandle": HANDLE }),
        &mut transport,
    ));
    assert!(message.contains("not JSON"), "{message}");
    let mut transport = answering(&[(200, json!({}))]);
    let answer = ok(
        "cancelQuery",
        &json!({ "statementHandle": format!(" {HANDLE} ") }),
        &mut transport,
    );
    assert_eq!(
        answer,
        json!({ "statementHandle": HANDLE, "cancelled": true })
    );
}

#[test]
fn a_partition_refused_for_a_statement_of_a_list_is_a_tool_error() {
    let child = "01c1a2b5-0000-7d2e-0000-00a1b2c3d521";
    let parent = json!({ "statementHandle": "p", "statementHandles": [child, "c2"], "data": [] });
    let first = json!({
        "resultSetMetaData": { "partitionInfo": [{ "rowCount": 1 }, { "rowCount": 1 }], "rowType": [{ "name": "A", "type": "text" }] },
        "data": [["a"]],
        "statementHandle": child,
    });
    let mut transport = answering(&[
        (200, parent),
        (200, first),
        (500, json!({ "message": "Boom" })),
    ]);
    let body = json!({ "sql": ["select 1", "select 2"], "maxRows": 2 });
    let text = error_of(call("runQuery", &body, &mut transport));
    assert_eq!(text, "Snowflake answered 500: Boom");
}

#[test]
fn names_in_the_context_are_checked() {
    refused(
        "runQuery",
        &json!({ "sql": "select 1", "warehouse": "a.b" }),
        "warehouse \"a.b\" is one name",
    );
    let settings = FakeSettings::new([("account", "myorg-analytics"), ("role", "a.b")]);
    let message = invalid_of(call_with(
        "runQuery",
        &json!({ "sql": "select 1" }),
        &mut FakeTransport::default(),
        &settings,
        &mut Paused::default(),
    ));
    assert!(
        message.starts_with("the role input \"a.b\" is one name"),
        "{message}"
    );
}
