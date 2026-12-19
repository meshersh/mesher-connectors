// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn whole_columns_are_read_within_the_data() {
    let mut transport = answering(&[
        json!({ "address": "'Q3 Sales'!A1:C3" }),
        json!({ "address": "'Q3 Sales'!A1:C3", "values": [["a", 1, 2], ["b", 3, 4], ["c", 5, 6]] }),
    ]);
    let body = json!({ "workbook": WB, "address": "'Q3 Sales'!$a:$c" });
    let answer = ok("readRange", &body, &mut transport);
    assert_eq!(
        line_of(&transport, 0),
        format!(
            "GET {BOOK}/workbook/worksheets/Q3%20Sales/range(address='A:C')/usedRange(valuesOnly=true)?$select=address"
        )
    );
    assert_eq!(
        line_of(&transport, 1),
        format!(
            "GET {BOOK}/workbook/worksheets/Q3%20Sales/range(address='A1:C3')?$select=address,values"
        )
    );
    assert_eq!(answer["worksheet"], "Q3 Sales");
    assert_eq!(answer["totalRows"], 3);
    let mut transport = answering(&[
        json!({ "address": "Orders!A2:E9" }),
        json!({ "values": [[1]] }),
    ]);
    let body = json!({ "workbook": WB, "sheet": "Orders", "address": "2:9", "maxRows": 1 });
    let answer = ok("readRange", &body, &mut transport);
    assert!(line_of(&transport, 0).contains("range(address='2:9')/usedRange"));
    assert_eq!(answer["nextOffset"], 1);
}

#[test]
fn rows_past_the_end_are_none_and_send_no_read() {
    let mut transport = answering(&[json!({ "address": "Orders!A1:E43" })]);
    let body = json!({ "workbook": WB, "sheet": "Orders", "offset": 43 });
    let answer = ok("readRange", &body, &mut transport);
    assert_eq!(transport.sent.len(), 1);
    assert_eq!(answer["values"], json!([]));
    assert_eq!(answer["rows"], 0);
    assert_eq!(answer["more"], false);
    assert_eq!(answer.get("firstRow"), None);
    let mut transport = FakeTransport::default();
    let body = json!({ "workbook": WB, "sheet": "Orders", "address": "B2", "offset": u64::MAX });
    let answer = ok("readRange", &body, &mut transport);
    assert_eq!(answer["values"], json!([]));
    assert_eq!(transport.sent.len(), 0);
}

#[test]
fn an_address_graph_answers_that_cannot_be_read_is_an_upstream_error() {
    for address in [json!(""), json!("A1:B2"), json!("Orders!nope"), json!(null)] {
        let mut transport = answering(&[json!({ "address": address })]);
        let message = upstream_of(call(
            "readRange",
            &json!({ "workbook": WB, "sheet": "Orders" }),
            &mut transport,
        ));
        assert!(
            message.starts_with("Microsoft Graph sent a range address that could not be read"),
            "{message}"
        );
    }
}

#[test]
fn an_answer_that_is_not_json_is_an_upstream_error() {
    let mut transport = FakeTransport::answering([(200, "<html>Sign in</html>")]);
    let message = upstream_of(call(
        "readRange",
        &json!({ "workbook": WB, "sheet": "Orders" }),
        &mut transport,
    ));
    assert_eq!(
        message,
        "Microsoft Graph sent an answer that is not JSON (<html>Sign in</html>)"
    );
}

#[test]
fn refusals_quote_graph_with_its_codes_and_what_to_do() {
    let throttled = Response {
        status: 429,
        headers: vec![("retry-after".into(), " 12 ".into())],
        body: br#"{"error":{"code":"tooManyRequests","message":"The app or user has been throttled.","innerError":{"code":"tooManyRequests"}}}"#.to_vec(),
    };
    assert_eq!(
        crate::refused(&throttled),
        "Microsoft Graph answered 429: tooManyRequests: The app or user has been throttled. \
         Retry after 12 seconds"
    );
    let unsupported = response(
        400,
        r#"{"error":{"code":"badRequest","message":"The workbook cannot be opened.","innerError":{"code":"unsupportedWorkbook"}}}"#,
    );
    assert_eq!(
        crate::refused(&unsupported),
        "Microsoft Graph answered 400: badRequest: The workbook cannot be opened \
         (unsupportedWorkbook). The Excel API opens .xlsx workbooks in OneDrive for Business and \
         SharePoint only"
    );
    assert_eq!(
        crate::refused(&response(502, "Bad Gateway")),
        "Microsoft Graph answered 502: Bad Gateway"
    );
    assert_eq!(
        crate::refused(&response(404, r#"{"error":{"code":"itemNotFound"}}"#)),
        "Microsoft Graph answered 404: itemNotFound"
    );
}

#[test]
fn an_item_id_is_in_your_own_onedrive() {
    let mut transport = answering(&[
        json!({ "address": "Orders!A1" }),
        json!({ "values": [[""]] }),
    ]);
    ok(
        "readRange",
        &json!({ "workbook": " 01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K ", "sheet": "Orders" }),
        &mut transport,
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET me/drive/items/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K/workbook/worksheets/Orders/usedRange(valuesOnly=true)?$select=address"
    );
}

#[test]
fn a_base_url_input_moves_every_request() {
    let mut transport = answering(&[json!({ "values": [[1]] })]);
    let settings = FakeSettings::new([("base_url", "https://graph.example.com/v1.0/")]);
    let body = json!({ "workbook": WB, "address": "Orders!A1" });
    finish(run(&request("readRange", &body), &mut transport, &settings)).unwrap();
    assert!(
        transport.sent[0]
            .url
            .starts_with("https://graph.example.com/v1.0/drives/")
    );
}

#[test]
fn a_hit_without_a_drive_or_summary_answers_its_id_alone() {
    let mut transport = answering(&[json!({ "value": [{ "hitsContainers": [{
        "total": 1, "moreResultsAvailable": false,
        "hits": [{ "summary": "", "resource": { "id": "01ABC", "name": "Mine.xlsx" } }],
    }] }] })]);
    let answer = ok(
        "findWorkbooks",
        &json!({ "query": "  ", "offset": 5 }),
        &mut transport,
    );
    assert_eq!(
        answer["workbooks"],
        json!([{ "workbook": "01ABC", "name": "Mine.xlsx" }])
    );
    assert_eq!(
        transport.body(0)["requests"][0]["query"]["queryString"],
        "filetype:xlsx"
    );
    assert_eq!(transport.body(0)["requests"][0]["from"], 5);
    let mut transport = answering(&[json!({})]);
    let answer = ok("findWorkbooks", &json!({}), &mut transport);
    assert_eq!(
        answer,
        json!({ "total": 0, "more": false, "workbooks": [] })
    );
}

#[test]
fn a_table_without_a_header_row_has_no_columns() {
    let bodies = [
        json!({ "id": "01X", "name": "B.xlsx", "parentReference": { "driveId": "b!d" } }),
        json!({ "id": "s1" }),
        json!({ "value": [] }),
        json!({ "value": [{ "name": "Raw", "showHeaders": false, "showTotals": false }] }),
        json!({ "address": "Data!B2:C9" }),
        json!({ "value": [] }),
    ];
    let mut answers: Vec<_> = bodies
        .iter()
        .map(|body| Ok(response(200, &body.to_string())))
        .collect();
    answers.push(Ok(response(204, "")));
    let mut transport = FakeTransport::new(answers);
    let answer = ok(
        "getWorkbook",
        &json!({ "workbook": "/B.xlsx" }),
        &mut transport,
    );
    assert_eq!(
        answer["tables"],
        json!([{ "name": "Raw", "worksheet": "Data", "address": "B2:C9", "rows": 8 }])
    );
    assert_eq!(
        line_of(&transport, 0),
        "GET me/drive/root:/B.xlsx?$select=id,name,webUrl,size,lastModifiedDateTime,lastModifiedBy,parentReference"
    );
    assert_eq!(
        line_of(&transport, 1),
        "POST me/drive/root:/B.xlsx:/workbook/createSession"
    );
    assert_eq!(transport.sent.len(), 7);
}

#[test]
fn a_session_without_an_id_is_an_upstream_error() {
    let mut transport = answering(&[json!({ "id": "01X" }), json!({ "persistChanges": false })]);
    let message = upstream_of(call(
        "getWorkbook",
        &json!({ "workbook": WB }),
        &mut transport,
    ));
    assert_eq!(message, "Microsoft Graph sent a session without an id");
}

#[test]
fn an_unreadable_address_stops_every_tool_that_reads_one() {
    let bad = json!({ "address": "nope" });
    let item = json!({ "id": "01X", "parentReference": { "driveId": "b!d" } });
    let session = json!({ "id": "s1" });
    let cases = [
        (
            "readRange",
            json!({ "workbook": WB, "table": "T" }),
            vec![json!({ "values": [["a"]] }), bad.clone()],
        ),
        (
            "readRange",
            json!({ "workbook": WB, "address": "Regions" }),
            vec![bad.clone()],
        ),
        (
            "writeRange",
            json!({ "workbook": WB, "sheet": "Log", "append": true, "values": [[1]] }),
            vec![bad.clone()],
        ),
        (
            "getWorkbook",
            json!({ "workbook": WB }),
            vec![
                item.clone(),
                session.clone(),
                json!({ "value": [{ "name": "A" }] }),
                bad.clone(),
                json!({}),
            ],
        ),
        (
            "getWorkbook",
            json!({ "workbook": WB }),
            vec![
                item,
                session,
                json!({ "value": [] }),
                json!({ "value": [{ "name": "T" }] }),
                bad,
                json!({}),
            ],
        ),
    ];
    for (tool, body, answers) in cases {
        let mut transport = answering(&answers);
        let message = upstream_of(call(tool, &body, &mut transport));
        assert!(
            message.contains("could not be read (\"nope\")"),
            "{tool}: {message}"
        );
    }
}

#[test]
fn values_read_as_text_numbers_and_flags() {
    assert_eq!(text(&json!(2026)), "2026");
    assert_eq!(text(&json!(true)), "true");
    assert_eq!(text(&json!(null)), "");
}
