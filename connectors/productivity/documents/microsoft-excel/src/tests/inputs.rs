// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// Calls the tools refuse before sending anything: (tool, body, what the
/// refusal says); `"WB"` stands for the examples' workbook.
const CASES: &[(&str, &str, &str)] = &[
    (
        "findWorkbooks",
        r#"{ "limit": 0 }"#,
        "limit must be from 1 to 100",
    ),
    ("findWorkbooks", r#"{ "limit": 101 }"#, "not 101"),
    ("getWorkbook", r#"{ "workbook": " " }"#, "workbook is empty"),
    (
        "getWorkbook",
        r#"{ "workbook": "http://contoso.sharepoint.com/x" }"#,
        "plain http link",
    ),
    (
        "getWorkbook",
        r#"{ "workbook": "/Reports/Q3.csv" }"#,
        "is not an .xlsx file",
    ),
    (
        "getWorkbook",
        r#"{ "workbook": "/Reports/Q3?.xlsx" }"#,
        "is not a path in your OneDrive",
    ),
    (
        "getWorkbook",
        r#"{ "workbook": "/Reports//Q3.xlsx" }"#,
        "is not a path in your OneDrive",
    ),
    (
        "getWorkbook",
        r#"{ "workbook": "a/b/c" }"#,
        "is not a workbook reference",
    ),
    (
        "getWorkbook",
        r#"{ "workbook": "Q3 budget" }"#,
        "is not a workbook reference",
    ),
    (
        "getWorkbook",
        r#"{ "workbook": "drive/" }"#,
        "is not a workbook reference",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "A", "maxRows": 0 }"#,
        "maxRows must be from 1 to 1000",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB" }"#,
        "give sheet (its data)",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": " ", "address": "" }"#,
        "give sheet (its data)",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "table": "T", "sheet": "A" }"#,
        "give table alone",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "table": "T", "address": "A1" }"#,
        "give table alone",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "address": "A1:B2" }"#,
        "needs a sheet",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "address": "A:C" }"#,
        "needs a sheet",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "TaxRate" }"#,
        "is a range name",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "Orders!A1" }"#,
        "is on sheet \"Orders\", not \"Summary\"",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "B2:A1" }"#,
        "is not an address",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "C:A" }"#,
        "is not an address",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "A1:B" }"#,
        "is not an address",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "1abc" }"#,
        "is not an address",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "XFE1" }"#,
        "is a range name",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "A0" }"#,
        "is a range name",
    ),
    (
        "readRange",
        r#"{ "workbook": "WB", "sheet": "Summary", "address": "A1048577" }"#,
        "is a range name",
    ),
    (
        "readRange",
        r#"{ "workbook": "", "sheet": "A" }"#,
        "workbook is empty",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1", "values": [] }"#,
        "values is empty",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1", "values": [[]] }"#,
        "values is empty",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1", "values": [[1, 2], [3]] }"#,
        "values row 2 has 1 cells but row 1 has 2",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1", "values": [[[1]]] }"#,
        "values row 1 holds [1]",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1", "values": [[{ "a": 1 }]] }"#,
        "a cell takes text",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "address": "A1", "values": [[1]] }"#,
        "give sheet",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1", "append": true, "values": [[1]] }"#,
        "give address or append, not both",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "values": [[1]] }"#,
        "give address (the top-left cell",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A:C", "values": [[1]] }"#,
        "is not a cell or range",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1:C2", "values": [[1, 2, 3]] }"#,
        "is 2 rows by 3 columns but values are 1 by 3",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1:B1", "values": [[1, 2, 3]] }"#,
        "is 1 rows by 2 columns",
    ),
    (
        "writeRange",
        r#"{ "workbook": "WB", "sheet": "A", "address": "A1048576", "values": [[1], [2]] }"#,
        "go past the end of the sheet",
    ),
    (
        "writeRange",
        r#"{ "workbook": "", "sheet": "A", "address": "A1", "values": [[1]] }"#,
        "workbook is empty",
    ),
    (
        "addTableRows",
        r#"{ "workbook": "WB", "table": " ", "rows": [[1]] }"#,
        "table is empty",
    ),
    (
        "addTableRows",
        r#"{ "workbook": "WB", "table": "T", "rows": [] }"#,
        "rows must all be",
    ),
    (
        "addTableRows",
        r#"{ "workbook": "WB", "table": "T", "rows": [[1], { "a": 1 }] }"#,
        "rows must all be",
    ),
    (
        "addTableRows",
        r#"{ "workbook": "WB", "table": "T", "rows": ["Ada"] }"#,
        "rows must all be",
    ),
    (
        "addTableRows",
        r#"{ "workbook": "WB", "table": "T", "rows": [[1, 2], [1]] }"#,
        "rows row 2 has 1 cells",
    ),
    (
        "addTableRows",
        r#"{ "workbook": "", "table": "T", "rows": [[1]] }"#,
        "workbook is empty",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Old.xls" }"#,
        "is a .xls file",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Sales/Q1" }"#,
        "has a /: give the folder as folder",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1*" }"#,
        "name /Q1*.xlsx is not a path",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "" }] }"#,
        "sheets[0] name \"\" is empty",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "Q1 [draft]" }] }"#,
        "has one of [ ] : * ? / \\",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "'Q1" }] }"#,
        "starts or ends with '",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "history" }] }"#,
        "is a name Excel keeps for itself",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "Deals" }, { "name": "DEALS" }] }"#,
        "sheets name \"DEALS\" is given twice",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "Deals", "table": true }] }"#,
        "sheets[0] table needs values",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "D", "values": [["a"]], "table": "1st" }] }"#,
        "table \"1st\" is not a table name",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "D", "values": [["a"]], "table": "AB12" }] }"#,
        "not a cell address",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "sheets": [{ "name": "D", "values": [[1], []] }] }"#,
        "sheets[0] values row 2 has 0 cells",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "folder": "Reports" }"#,
        "folder \"Reports\" is not a folder",
    ),
    (
        "createWorkbook",
        r#"{ "name": "Q1", "folder": "/Reports/<2026>" }"#,
        "folder /Reports/<2026> is not a path",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "WB", "action": "rename", "sheet": "A", "newName": "B", "values": [[1]] }"#,
        "values and table are for add, not rename",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "WB", "action": "delete", "sheet": "A", "table": true }"#,
        "values and table are for add, not delete",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "WB", "action": "add", "sheet": "A", "newName": "B" }"#,
        "newName is for rename",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "WB", "action": "rename", "sheet": "A" }"#,
        "newName is for rename",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "WB", "action": "rename", "sheet": " ", "newName": "B" }"#,
        "sheet is empty",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "WB", "action": "rename", "sheet": "A", "newName": "B?" }"#,
        "newName \"B?\" has one of",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "WB", "action": "delete", "sheet": "" }"#,
        "sheet is empty",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "WB", "action": "add", "sheet": "Q:1" }"#,
        "sheet name \"Q:1\" has one of",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "", "action": "add", "sheet": "Q1" }"#,
        "workbook is empty",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "", "action": "rename", "sheet": "A", "newName": "B" }"#,
        "workbook is empty",
    ),
    (
        "manageWorksheet",
        r#"{ "workbook": "", "action": "delete", "sheet": "A" }"#,
        "workbook is empty",
    ),
];

#[test]
fn input_the_api_would_refuse_is_refused_before_anything_is_sent() {
    for (tool, body, part) in CASES {
        let body: Value =
            serde_json::from_str(&body.replace("\"WB\"", &format!("{WB:?}"))).unwrap();
        refused(tool, &body, part);
    }
}

#[test]
fn values_too_many_or_too_wide_are_refused() {
    let row: Vec<i32> = (0..400).collect();
    let body = json!({ "workbook": WB, "sheet": "A", "address": "A1", "values": vec![row; 251] });
    refused("writeRange", &body, "values has 100400 cells");
    let wide: Vec<i32> = (0..16_385).collect();
    let body = json!({ "name": "Q1", "sheets": [{ "name": "D", "values": [wide] }] });
    refused(
        "createWorkbook",
        &body,
        "sheets[0] values do not fit in a worksheet",
    );
    let body = json!({ "name": "Q1", "sheets": [{ "name": "A".repeat(32) }] });
    refused("createWorkbook", &body, "is longer than 31 characters");
}
