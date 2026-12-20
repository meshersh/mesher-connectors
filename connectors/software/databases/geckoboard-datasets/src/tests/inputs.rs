// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use mesher_connectors_kit::fake::{FakeSettings, FakeTransport, response};
use serde_json::{Value, json};

use crate::tests::{call, call_with, error_of, line_of, ok, refused, structured_of};

/// Refusals before anything is sent: (tool, body, part of the message).
const CASES: &[(&str, &str, &str)] = &[
    (
        "deleteDataset",
        r#"{"dataset": "ab"}"#,
        "is not a dataset id",
    ),
    (
        "deleteDataset",
        r#"{"dataset": "Sales.by_day"}"#,
        "is not a dataset id",
    ),
    (
        "deleteDataset",
        r#"{"dataset": ".sales"}"#,
        "is not a dataset id",
    ),
    (
        "deleteDataset",
        r#"{"dataset": "sales-"}"#,
        "is not a dataset id",
    ),
    (
        "deleteDataset",
        r#"{"dataset": "sales by day"}"#,
        "is not a dataset id",
    ),
    ("deleteDataset", r#"{"dataset": ""}"#, "is not a dataset id"),
    (
        "defineDataset",
        r#"{"dataset": "x", "fields": {"a": {"type": "number"}}}"#,
        "dataset \"x\" is not a dataset id",
    ),
    (
        "pushRows",
        r#"{"dataset": "x", "mode": "replace", "rows": []}"#,
        "dataset \"x\" is not a dataset id",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": [{"a": 1}], "fields": {"a": {"type": "money"}}}"#,
        "fields.a: a money field needs currencyCode",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {}}"#,
        "fields takes 1 to 80 fields, not 0",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {" ": {"type": "number"}}}"#,
        "a field's key is blank",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "number", "currency_code": "USD"}}}"#,
        "fields.a: unknown field `currency_code`",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "integer"}}}"#,
        "fields.a: unknown variant `integer`",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "money"}}}"#,
        "fields.a: a money field needs currencyCode",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "money", "currencyCode": "US"}}}"#,
        "fields.a: a money field needs currencyCode",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "money", "currencyCode": "U$D"}}}"#,
        "fields.a: a money field needs currencyCode",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "number", "currencyCode": "USD"}}}"#,
        "fields.a: currencyCode goes with money fields only",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "duration"}}}"#,
        "fields.a: a duration field needs timeUnit",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "duration", "timeUnit": "days"}}}"#,
        "fields.a: a duration field needs timeUnit",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "string", "timeUnit": "hours"}}}"#,
        "fields.a: timeUnit goes with duration fields only",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "number"}}, "uniqueBy": ["a"]}"#,
        "uniqueBy \"a\" is a \"number\" field",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "date"}}, "uniqueBy": ["b"]}"#,
        "uniqueBy \"b\" is not one of the fields",
    ),
    (
        "defineDataset",
        r#"{"dataset": "abc", "fields": {"a": {"type": "money"}}, "uniqueBy": ["a"]}"#,
        "fields.a: a money field needs currencyCode",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": []}"#,
        "rows is empty, so there is nothing to append",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "replace", "rows": [], "deleteBy": "day"}"#,
        "deleteBy goes with mode append only",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": [{"a": 1}], "uniqueBy": ["a"]}"#,
        "uniqueBy is part of the dataset's definition",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": [{"a": 1}], "fields": {"a": {"type": "number"}}, "deleteBy": "a"}"#,
        "deleteBy \"a\" must name a date or datetime field",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": [{"a": 1}], "fields": {"a": {"type": "number"}}, "deleteBy": "b"}"#,
        "deleteBy \"b\" must name a date or datetime field",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": [{"a": 1, "b": 2}], "fields": {"a": {"type": "number"}}}"#,
        "rows[0] has \"b\", which is not a field",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": [{}], "fields": {"a": {"type": "number"}}}"#,
        "rows[0].a: missing, and the field is not optional",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": [{"a": null}], "fields": {"a": {"type": "number"}}}"#,
        "rows[0].a: missing, and the field is not optional",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "append", "rows": [1], "fields": {"a": {"type": "number"}}}"#,
        "body: invalid type: integer `1`, expected a map",
    ),
    (
        "pushRows",
        r#"{"dataset": "abc", "mode": "upsert", "rows": [{}]}"#,
        "unknown variant `upsert`",
    ),
];

/// A value of each type that its field refuses: (type, value, message).
const WRONG: &[(&str, &str, &str)] = &[
    ("date", r#""2026-13-01""#, "is not a date as YYYY-MM-DD"),
    (
        "date",
        r#""2026-12-20T09:30:00Z""#,
        "is not a date as YYYY-MM-DD",
    ),
    ("date", "20261220", "is not a date as YYYY-MM-DD"),
    (
        "datetime",
        r#""2026-12-20""#,
        "is not an ISO 8601 date-time",
    ),
    (
        "datetime",
        r#""2026-12-20Tnoon""#,
        "is not an ISO 8601 date-time",
    ),
    ("datetime", "1766223000", "is not an ISO 8601 date-time"),
    (
        "money",
        "10.5",
        "is not an integer in the currency's smallest unit",
    ),
    (
        "money",
        r#""1000""#,
        "is not an integer in the currency's smallest unit",
    ),
    ("number", r#""12""#, "is not a number"),
    ("percentage", "true", "is not a number (0.35 is 35%)"),
    (
        "duration",
        r#""5m""#,
        "is not a number of the field's time unit",
    ),
    ("string", "42", "is not text of at most 256 characters"),
];

/// The definition each type in `WRONG` gets.
fn field_of(kind: &str) -> Value {
    match kind {
        "money" => json!({ "type": "money", "currencyCode": "EUR" }),
        "duration" => json!({ "type": "duration", "timeUnit": "seconds" }),
        other => json!({ "type": other }),
    }
}

#[test]
fn refuses_what_geckoboard_would_before_sending() {
    for (tool, body, part) in CASES {
        refused(tool, &serde_json::from_str(body).unwrap(), part);
    }
    for (kind, value, part) in WRONG {
        let body = json!({
            "dataset": "abc",
            "mode": "append",
            "fields": { "v": field_of(kind) },
            "rows": [{ "v": serde_json::from_str::<Value>(value).unwrap() }],
        });
        refused("pushRows", &body, &format!("rows[0].v: {value} {part}"));
    }
}

#[test]
fn refuses_too_many_rows_fields_and_long_text() {
    let rows: Vec<Value> = (0..5001).map(|n| json!({ "n": n })).collect();
    refused(
        "pushRows",
        &json!({ "dataset": "abc", "mode": "append", "rows": rows }),
        "rows has 5001 rows, and a dataset keeps at most 5000: send fewer",
    );
    let fields: serde_json::Map<String, Value> = (0..81)
        .map(|n| (format!("f{n}"), json!({ "type": "number" })))
        .collect();
    refused(
        "defineDataset",
        &json!({ "dataset": "abc", "fields": fields }),
        "fields takes 1 to 80 fields, not 81",
    );
    let long = "x".repeat(257);
    refused(
        "pushRows",
        &json!({
            "dataset": "abc",
            "mode": "append",
            "fields": { "s": { "type": "string" } },
            "rows": [{ "s": "x".repeat(256) }, { "s": long }],
        }),
        "rows[1].s: \"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx… is not text",
    );
    let rows: Vec<Value> = (0..12).map(|n| json!({ "n": format!("{n}") })).collect();
    refused(
        "pushRows",
        &json!({
            "dataset": "abc",
            "mode": "append",
            "fields": { "n": { "type": "number" } },
            "rows": rows,
        }),
        "rows[9].n: \"9\" is not a number; and 2 more",
    );
}

#[test]
fn takes_optional_nulls_big_money_and_defaults() {
    let mut transport = FakeTransport::answering([(200, "{}"), (200, "{}")]);
    let got = ok(
        "pushRows",
        &json!({
            "dataset": "abc",
            "mode": "append",
            "fields": {
                "price": { "type": "money", "currencyCode": "usd", "name": " " },
                "note": { "type": "string", "optional": true },
                "at": { "type": "datetime", "optional": true },
            },
            "deleteBy": " at ",
            "rows": [{ "price": 18_446_744_073_709_551_615_u64, "note": null }],
        }),
        &mut transport,
    );
    assert_eq!(got["rowsSent"], 1);
    assert_eq!(
        transport.body(0),
        json!({ "fields": {
            "price": { "type": "money", "name": "price", "optional": false, "currency_code": "USD" },
            "note": { "type": "string", "name": "note", "optional": true },
            "at": { "type": "datetime", "name": "at", "optional": true },
        } })
    );
    assert_eq!(transport.body(1)["delete_by"], "at");
}

#[test]
fn splits_more_than_500_rows() {
    let rows: Vec<Value> = (0..1200).map(|n| json!({ "n": n })).collect();
    let mut transport = FakeTransport::answering([(200, "{}"), (200, "{}"), (200, "{}")]);
    let got = ok(
        "pushRows",
        &json!({ "dataset": "abc", "mode": "replace", "rows": rows }),
        &mut transport,
    );
    assert_eq!(
        got,
        json!({ "dataset": "abc", "mode": "replace", "rowsSent": 1200, "requests": 3, "defined": false })
    );
    let lines: Vec<String> = (0..3).map(|n| line_of(&transport, n)).collect();
    assert_eq!(
        lines,
        [
            "PUT /datasets/abc/data",
            "POST /datasets/abc/data",
            "POST /datasets/abc/data"
        ]
    );
    let sizes: Vec<usize> = (0..3)
        .map(|n| transport.body(n)["data"].as_array().unwrap().len())
        .collect();
    assert_eq!(sizes, [500, 500, 200]);
    assert_eq!(transport.body(2)["data"][0], json!({ "n": 1000 }));
}

#[test]
fn a_refused_later_request_says_which_rows_went_in() {
    let rows: Vec<Value> = (0..1200).map(|n| json!({ "n": n })).collect();
    let limit = r#"{"error": {"message": "You have exceeded the API rate limit of 60 requests per minute. Try sending data less frequently"}}"#;
    let wait = "Geckoboard answered 429: You have exceeded the API rate limit of 60 requests per \
                minute. Try sending data less frequently. Geckoboard takes 60 requests a minute \
                per API key: wait 42 seconds, then retry.";
    for (mode, after) in [
        (
            "append",
            " Rows 0 to 999 (1000 of 1200) were already added: send only the rows from 1000 on",
        ),
        (
            "replace",
            " The dataset was already replaced with rows 0 to 999 (1000 of 1200): send the rows \
             from 1000 on with mode append",
        ),
    ] {
        let mut limited = response(429, limit);
        limited.headers.push(("retry-after".into(), "42".into()));
        let mut transport = FakeTransport::new([
            Ok(response(200, "{}")),
            Ok(response(200, "{}")),
            Ok(limited),
        ]);
        let text = error_of(call(
            "pushRows",
            &json!({ "dataset": "abc", "mode": mode, "rows": rows }),
            &mut transport,
        ));
        assert_eq!(text, format!("{wait}{after}"), "{mode}");
    }
}

#[test]
fn a_dataset_with_other_fields_is_recreated_only_when_asked() {
    let conflict = r#"{"error": {"message": "Dataset already exists with different fields"}}"#;
    let hint = "Geckoboard answered 409: Dataset already exists with different fields. The \
                dataset exists with other fields: call defineDataset with recreate true to \
                delete it (with its rows) and create it with these fields, or give the fields it \
                has";
    let define = json!({ "dataset": "abc", "fields": { "a": { "type": "number" } } });
    let mut transport = FakeTransport::answering([(409, conflict)]);
    assert_eq!(
        error_of(call("defineDataset", &define, &mut transport)),
        hint
    );
    let push = json!({
        "dataset": "abc",
        "mode": "append",
        "fields": { "a": { "type": "number" } },
        "rows": [{ "a": 1 }],
    });
    let mut transport = FakeTransport::answering([(409, conflict)]);
    assert_eq!(error_of(call("pushRows", &push, &mut transport)), hint);
    let mut recreate = define.clone();
    recreate["recreate"] = json!(true);
    let mut transport = FakeTransport::answering([
        (409, conflict),
        (404, r#"{"error": {"message": "Not found"}}"#),
    ]);
    assert_eq!(
        error_of(call("defineDataset", &recreate, &mut transport)),
        "Geckoboard answered 404: Not found"
    );
    let mut transport = FakeTransport::answering([
        (409, conflict),
        (200, "{}"),
        (400, r#"{"error": {"message": "Too many datasets"}}"#),
    ]);
    assert_eq!(
        error_of(call("defineDataset", &recreate, &mut transport)),
        "Geckoboard answered 400: Too many datasets. The old dataset abc and its rows were \
         already deleted: call defineDataset again, without recreate"
    );
}

#[test]
fn reads_sparse_answers() {
    let define = json!({ "dataset": "abc", "fields": { "a": { "type": "number" } } });
    let mut transport = FakeTransport::answering([(200, r#"{"fields": {"a": 1}}"#)]);
    assert_eq!(
        ok("defineDataset", &define, &mut transport),
        json!({ "dataset": "abc", "fields": { "a": {} }, "uniqueBy": [], "recreated": false })
    );
    let mut transport = FakeTransport::answering([(204, "")]);
    assert_eq!(
        ok(
            "deleteDataset",
            &json!({ "dataset": " abc " }),
            &mut transport
        ),
        json!({ "dataset": "abc", "deleted": true })
    );
}

#[test]
fn quotes_every_error_shape() {
    for (status, body, text) in [
        (
            500,
            "Internal Server Error\n",
            "Geckoboard answered 500: Internal Server Error",
        ),
        (502, "", "Geckoboard answered 502"),
        (
            400,
            r#"{"error": "Bad data."}"#,
            "Geckoboard answered 400: Bad data",
        ),
        (400, r#"{"message": "Bad"}"#, "Geckoboard answered 400: Bad"),
        (
            400,
            r#"{"errors": ["One", {"message": " Two "}, {"code": 3}]}"#,
            "Geckoboard answered 400: One; Two",
        ),
        (
            400,
            r#"{"errors": [{"message": " "}]}"#,
            r#"Geckoboard answered 400: {"errors": [{"message": " "}]}"#,
        ),
        (
            400,
            r#"{"code": 1}"#,
            r#"Geckoboard answered 400: {"code": 1}"#,
        ),
        (
            429,
            "",
            "Geckoboard answered 429. Geckoboard takes 60 requests a minute per API key: wait 60 \
             seconds, then retry",
        ),
    ] {
        let mut transport = FakeTransport::answering([(status, body)]);
        assert_eq!(
            error_of(call("checkKey", &json!({}), &mut transport)),
            text,
            "{body}"
        );
    }
}

#[test]
fn uses_the_base_url_input() {
    let settings = FakeSettings::new([("base_url", "https://gecko.example.com/")]);
    let mut transport = FakeTransport::answering([(200, "{}")]);
    let answer = call_with("checkKey", &json!({}), &mut transport, &settings).unwrap();
    assert_eq!(structured_of(&answer), json!({ "valid": true }));
    assert_eq!(transport.sent[0].url, "https://gecko.example.com/");
}
