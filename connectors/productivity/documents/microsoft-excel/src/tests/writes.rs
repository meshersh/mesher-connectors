// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A transport answering 200 with each of `bodies`, then 204 to close the
/// session.
fn then_closed(bodies: &[Value]) -> FakeTransport {
    let mut answers: Vec<_> = bodies
        .iter()
        .map(|body| Ok(response(200, &body.to_string())))
        .collect();
    answers.push(Ok(response(204, "")));
    FakeTransport::new(answers)
}

#[test]
fn append_on_an_empty_sheet_writes_from_a1_and_below_a_lone_value_from_a2() {
    let mut transport = answering(&[
        json!({ "address": "Log!A1" }),
        json!({ "values": [[""]] }),
        json!({ "address": "Log!A1", "values": [["x"]] }),
    ]);
    let body = json!({ "workbook": WB, "sheet": "Log", "append": true, "values": [["x"]] });
    let answer = ok("writeRange", &body, &mut transport);
    assert_eq!(answer["address"], "A1");
    assert_eq!(
        line_of(&transport, 1),
        format!("GET {BOOK}/workbook/worksheets/Log/range(address='A1')?$select=values")
    );
    assert_eq!(
        line_of(&transport, 2),
        format!("PATCH {BOOK}/workbook/worksheets/Log/range(address='A1')")
    );
    let mut transport = answering(&[
        json!({ "address": "Log!A1" }),
        json!({ "values": [["Title"]] }),
        json!({ "values": [["x"]] }),
    ]);
    let answer = ok("writeRange", &body, &mut transport);
    assert_eq!(answer["address"], "A2");
    let mut transport = answering(&[json!({ "address": "Log!C5" }), json!({ "values": [["x"]] })]);
    let answer = ok("writeRange", &body, &mut transport);
    assert_eq!(answer["address"], "C6");
}

#[test]
fn a_blank_number_format_is_left_out() {
    let mut transport = answering(&[json!({ "values": [[1]] })]);
    let body = json!({ "workbook": WB, "sheet": "A", "address": "$b$2", "values": [[1]], "numberFormat": " " });
    let answer = ok("writeRange", &body, &mut transport);
    assert_eq!(answer["address"], "B2");
    assert_eq!(transport.body(0), json!({ "values": [[1]] }));
}

#[test]
fn rows_by_column_name_refuse_keys_that_are_no_column_and_values_that_are_no_cell() {
    let header = json!({ "values": [["Order", "Customer"]] });
    let mut transport = answering(std::slice::from_ref(&header));
    let body =
        json!({ "workbook": WB, "table": "T", "rows": [{ "Order": 1 }, { "Client": "Ada" }] });
    let message = invalid_of(call("addTableRows", &body, &mut transport));
    assert_eq!(
        message,
        "rows 2 has \"Client\", which is no column of the table: its columns are Order, Customer"
    );
    let mut transport = answering(std::slice::from_ref(&header));
    let body = json!({ "workbook": WB, "table": "T", "rows": [{ "Order": [1] }] });
    let message = invalid_of(call("addTableRows", &body, &mut transport));
    assert!(
        message.starts_with("rows 1 \"Order\" holds [1]"),
        "{message}"
    );
}

#[test]
fn a_workbook_goes_into_a_folder_a_link_names_and_not_into_a_file() {
    let link = "https://contoso.sharepoint.com/:f:/s/Sales/EkJ8r2Q";
    let token = "u!aHR0cHM6Ly9jb250b3NvLnNoYXJlcG9pbnQuY29tLzpmOi9zL1NhbGVzL0VrSjhyMlE";
    let mut transport = answering(&[
        json!({ "id": "01FOLDER", "name": "Reports", "parentReference": { "driveId": "b!s" }, "folder": { "childCount": 3 } }),
        json!({ "id": "01NEW", "name": "Q1.xlsx", "parentReference": { "driveId": "b!s" } }),
    ]);
    let body = json!({ "name": "Q1", "folder": link, "conflict": "replace" });
    let answer = ok("createWorkbook", &body, &mut transport);
    assert_eq!(
        line_of(&transport, 0),
        format!("GET shares/{token}/driveItem?$select=id,name,parentReference,folder")
    );
    assert_eq!(
        line_of(&transport, 1),
        "PUT drives/b%21s/items/01FOLDER:/Q1.xlsx:/content?@microsoft.graph.conflictBehavior=replace"
    );
    assert_eq!(answer["workbook"], "b!s/01NEW");
    let mut transport = answering(&[json!({ "id": "01F", "name": "Notes.docx" })]);
    let message = invalid_of(call(
        "createWorkbook",
        &json!({ "name": "Q1", "folder": link }),
        &mut transport,
    ));
    assert!(
        message.ends_with("is a link to a file (Notes.docx), not a folder"),
        "{message}"
    );
}

#[test]
fn a_workbook_without_sheets_has_sheet1_in_the_root() {
    let mut transport = answering(&[json!({ "id": "01NEW", "name": "Plan.xlsx" })]);
    let answer = ok(
        "createWorkbook",
        &json!({ "name": "Plan.XLSX", "folder": "/", "sheets": [] }),
        &mut transport,
    );
    assert_eq!(answer["worksheets"], json!(["Sheet1"]));
    assert_eq!(
        line_of(&transport, 0),
        "PUT me/drive/root:/Plan.XLSX:/content?@microsoft.graph.conflictBehavior=fail"
    );
}

#[test]
fn values_without_a_table_make_no_table() {
    let mut transport = then_closed(&[
        json!({ "id": "01X", "name": "Q1.xlsx", "parentReference": { "driveId": "b!d" } }),
        json!({ "id": "s1" }),
        json!({ "address": "D!A1" }),
    ]);
    let body =
        json!({ "name": "Q1", "sheets": [{ "name": "D", "values": [["a"]], "table": false }] });
    let answer = ok("createWorkbook", &body, &mut transport);
    assert_eq!(answer["tables"], json!([]));
    assert_eq!(transport.sent.len(), 4);
}

#[test]
fn a_worksheet_without_values_is_added_without_a_session() {
    let mut transport =
        answering(&[json!({ "name": "Notes", "position": 4, "visibility": "Visible" })]);
    let body = json!({ "workbook": WB, "action": "add", "sheet": " Notes " });
    let answer = ok("manageWorksheet", &body, &mut transport);
    assert_eq!(
        answer,
        json!({ "action": "add", "worksheet": { "name": "Notes", "position": 4, "visibility": "Visible" } })
    );
    assert_eq!(transport.body(0), json!({ "name": "Notes" }));
    assert_eq!(transport.header(0, "workbook-session-id"), None);
}

#[test]
fn a_named_table_on_a_new_worksheet_is_renamed() {
    let mut transport = then_closed(&[
        json!({ "id": "s1" }),
        json!({ "name": "Q1", "position": 1, "visibility": "Visible" }),
        json!({ "address": "Q1!A1:B2" }),
        json!({ "id": "{7A}", "name": "Table1" }),
        json!({ "id": "{7A}", "name": "Deals" }),
    ]);
    let body = json!({ "workbook": WB, "action": "add", "sheet": "Q1", "values": [["a", "b"], [1, 2]], "table": "Deals" });
    let answer = ok("manageWorksheet", &body, &mut transport);
    assert_eq!(answer["table"]["name"], "Deals");
    assert_eq!(
        line_of(&transport, 4),
        format!("PATCH {BOOK}/workbook/tables/%7B7A%7D")
    );
}

#[test]
fn a_write_names_one_sheet_and_stops_at_a_refused_first_cell() {
    let body = json!({ "workbook": WB, "sheet": "Log", "address": "Orders!A1", "values": [[1]] });
    refused("writeRange", &body, "is on sheet \"Orders\", not \"Log\"");
    let mut transport = FakeTransport::new([
        Ok(response(200, r#"{"address": "Log!A1"}"#)),
        Ok(response(500, REFUSAL)),
    ]);
    let body = json!({ "workbook": WB, "sheet": "Log", "append": true, "values": [[1]] });
    assert_eq!(error_of(call("writeRange", &body, &mut transport)), REFUSED);
}

#[test]
fn too_many_cells_by_column_name_are_refused() {
    let rows = vec![json!({}); 100_001];
    let mut transport = answering(&[json!({ "values": [["Order"]] })]);
    let body = json!({ "workbook": WB, "table": "T", "rows": rows });
    let message = invalid_of(call("addTableRows", &body, &mut transport));
    assert!(message.starts_with("rows has 100001 cells"), "{message}");
}

#[test]
fn a_refused_folder_link_stops_before_the_upload() {
    let mut transport = FakeTransport::new([Ok(response(500, REFUSAL))]);
    let body = json!({ "name": "Q1", "folder": "https://contoso.sharepoint.com/:f:/s/Sales/x" });
    assert_eq!(
        error_of(call("createWorkbook", &body, &mut transport)),
        REFUSED
    );
    assert_eq!(transport.sent.len(), 1);
}
