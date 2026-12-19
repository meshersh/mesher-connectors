// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use serde_json::{Value, json};

use crate::values::{columns_of, row_of};

/// How each value reads in a column of `kind` (and `scale`): `(type, scale,
/// sent, answered)`.
fn cases() -> Vec<(&'static str, i64, Value, Value)> {
    vec![
        ("fixed", 0, json!("42"), json!(42)),
        ("fixed", 0, json!("-7"), json!(-7)),
        (
            "fixed",
            0,
            json!("123456789012345678901234567890"),
            json!("123456789012345678901234567890"),
        ),
        ("fixed", 2, json!("98231.50"), json!(98231.5)),
        ("fixed", 2, json!("0.05"), json!(0.05)),
        (
            "fixed",
            2,
            json!("1234567890123456.78"),
            json!("1234567890123456.78"),
        ),
        ("fixed", 2, json!("NaN"), json!("NaN")),
        ("fixed", 2, json!("abc"), json!("abc")),
        ("decfloat", 0, json!("1.5"), json!(1.5)),
        ("decfloat", 0, json!("1.23e-40"), json!("1.23e-40")),
        ("real", 0, json!("1.25"), json!(1.25)),
        ("real", 0, json!("inf"), json!("inf")),
        ("real", 0, json!("x"), json!("x")),
        ("boolean", 0, json!("TRUE"), json!(true)),
        ("boolean", 0, json!("false"), json!(false)),
        ("boolean", 0, json!("maybe"), json!("maybe")),
        ("date", 0, json!("20805"), json!("2026-12-18")),
        ("date", 0, json!("-1"), json!("1969-12-31")),
        ("date", 0, json!("12/18/2026"), json!("12/18/2026")),
        ("time", 9, json!("82919.000000000"), json!("23:01:59")),
        ("time", 9, json!("45296.5"), json!("12:34:56.5")),
        (
            "timestamp_ntz",
            9,
            json!("1797590412.000000001"),
            json!("2026-12-18T10:40:12.000000001"),
        ),
        (
            "timestamp_ntz",
            9,
            json!("-1.500000000"),
            json!("1969-12-31T23:59:58.5"),
        ),
        (
            "timestamp_ntz",
            9,
            json!("-2"),
            json!("1969-12-31T23:59:58"),
        ),
        ("timestamp_ntz", 9, json!(""), json!("")),
        ("timestamp_ntz", 9, json!(".5"), json!(".5")),
        ("timestamp_ntz", 9, json!("1.x"), json!("1.x")),
        (
            "timestamp_ntz",
            9,
            json!("1.1234567891"),
            json!("1.1234567891"),
        ),
        (
            "timestamp_ntz",
            9,
            json!("99999999999999999999"),
            json!("99999999999999999999"),
        ),
        (
            "timestamp_ltz",
            9,
            json!("1797590412.250000000"),
            json!("2026-12-18T10:40:12.25Z"),
        ),
        (
            "timestamp_tz",
            9,
            json!("1616173619.000000000 1500"),
            json!("2021-03-19T18:06:59+01:00"),
        ),
        (
            "timestamp_tz",
            9,
            json!("1616173619.5 1380"),
            json!("2021-03-19T16:06:59.5-01:00"),
        ),
        ("timestamp_tz", 9, json!("1616173619"), json!("1616173619")),
        ("timestamp_tz", 9, json!("x 1500"), json!("x 1500")),
        ("timestamp_tz", 9, json!("1 abc"), json!("1 abc")),
        ("timestamp_tz", 9, json!("1 9000"), json!("1 9000")),
        (
            "variant",
            0,
            json!("{\"a\": [1, 2]}"),
            json!({ "a": [1, 2] }),
        ),
        ("array", 0, json!("[\n  1\n]"), json!([1])),
        ("geography", 0, json!("not json"), json!("not json")),
        ("binary", 0, json!("CAFE"), json!("CAFE")),
        ("text", 0, json!("null"), json!("null")),
        ("fixed", 0, json!(5), json!(5)),
        ("fixed", 0, Value::Null, Value::Null),
    ]
}

#[test]
fn every_kind_of_value_is_typed_or_kept_as_sent() {
    for (kind, scale, sent, answered) in cases() {
        let result = json!({
            "resultSetMetaData": { "rowType": [{ "name": "V", "type": kind, "scale": scale }] }
        });
        let columns = columns_of(&result);
        let row = row_of(&columns, &json!([sent]));
        assert_eq!(row["V"], answered, "{kind} {sent}");
    }
}

#[test]
fn columns_show_their_snowflake_type_and_repeated_names_are_told_apart() {
    let result = json!({ "resultSetMetaData": { "rowType": [
        { "name": "ID", "type": "fixed", "precision": 38, "scale": 0, "nullable": false },
        { "name": "ID", "type": "fixed", "scale": 0 },
        { "name": "ID", "type": "real", "nullable": true },
        { "name": "NAME", "type": "text", "length": 20 },
        { "name": "AT", "type": "TIMESTAMP_TZ" },
        { "type": "boolean" },
    ] } });
    let columns = columns_of(&result);
    let shown: Vec<Value> = columns.iter().map(|column| column.shown.clone()).collect();
    assert_eq!(
        shown,
        [
            json!({ "name": "ID", "type": "NUMBER(38,0)", "nullable": false }),
            json!({ "name": "ID_2", "type": "NUMBER" }),
            json!({ "name": "ID_3", "type": "FLOAT", "nullable": true }),
            json!({ "name": "NAME", "type": "VARCHAR" }),
            json!({ "name": "AT", "type": "TIMESTAMP_TZ" }),
            json!({ "name": "", "type": "BOOLEAN" }),
        ]
    );
    let row = row_of(&columns, &json!(["1", "2", "3.5"]));
    assert_eq!(
        Value::Object(row),
        json!({ "ID": 1, "ID_2": 2, "ID_3": 3.5 })
    );
    assert_eq!(columns_of(&json!({})).len(), 0);
}
