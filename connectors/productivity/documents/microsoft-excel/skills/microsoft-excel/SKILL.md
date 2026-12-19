---
name: microsoft-excel
description: "How to use the microsoft-excel connector: find .xlsx workbooks in OneDrive for Business and SharePoint, see a workbook's worksheets, tables and range names, read a sheet, an address, a range name or a table a page of rows at a time, write values and formulas from a cell or below the data, add table rows by column name, create workbooks with sheets, values and tables, and add, rename or delete worksheets, with worked request/response examples for findWorkbooks, getWorkbook, readRange, writeRange, addTableRows, createWorkbook and manageWorksheet. Use before working on Excel workbooks through mesher, or when chaining their results in a workflow."
---

# Microsoft Excel

| You want | Call | Read from the answer |
|---|---|---|
| The workbook someone means, by name or words in it | `findWorkbooks` with `query` | `workbooks[].workbook`, `webUrl` |
| Workbooks by author or site | `findWorkbooks` with KQL (`author:"Ada Lovelace"`, `path:"https://contoso.sharepoint.com/sites/Sales"`) | `workbooks[]` |
| What is in a workbook: sheets, tables, columns | `getWorkbook` | `worksheets[].usedRange`, `tables[].columns`, `names[]` |
| A sheet's data | `readRange` with `sheet` | `values`, `more`, `nextOffset` |
| A table's rows with its header | `readRange` with `table` | `headers`, `values` |
| Particular cells, columns or a named range | `readRange` with `address` (`A1:D20`, `Orders!A:C`, `TaxRate`) | `values`, `firstRow` |
| Dates and money as Excel shows them | `readRange` with `valuesAs: "text"` | `values` |
| The formulas behind numbers | `readRange` with `valuesAs: "formulas"` | `values` |
| To change cells or put in formulas | `writeRange` with `address` (top-left cell) | `address`, `values` (worked out) |
| To add rows under a sheet's data | `writeRange` with `append: true` | `address` |
| To add records to a table | `addTableRows` (objects by column name) | `index`, `values` |
| A new workbook, with sheets, data and tables | `createWorkbook` | `workbook`, `webUrl`, `tables[]` |
| A new sheet, or to rename or delete one | `manageWorksheet` | `worksheet`, `table`, `deleted` |

- **Workbooks.** Every tool but `findWorkbooks` and `createWorkbook` takes
  `workbook` as `findWorkbooks`, `getWorkbook` and `createWorkbook` answer
  it (`<driveId>/<itemId>`), as a path in your own OneDrive
  (`/Reports/Q3.xlsx`), as an item id in your OneDrive, or as a link: a
  sharing link or the address Excel for the web shows (one more request
  finds the file). The Excel API opens `.xlsx` files in OneDrive for
  Business and SharePoint only: not personal OneDrive, not `.xls`, `.xlsm`
  or `.csv` (Graph answers `unsupportedWorkbook`).
- **Finding.** `findWorkbooks` runs Microsoft Search over every drive and
  site you can read, with `filetype:xlsx` added: `query` takes words (in the
  name or the content) or KQL. Search finds new files after a few minutes.
  `summary` shows where the words matched. Page with `offset` = the last
  answer's `nextOffset`.
- **Addresses.** Name a sheet by its name. `address` takes `A1` style
  (`B2`, `A1:D20`, `$A$1`), whole columns or rows (`A:C`, `2:5`: read as
  the data within them), a sheet in front (`Orders!A1:D20`,
  `'Q3 Sales'!B2`) or with `sheet`, or a range name alone (`getWorkbook`
  lists them in `names`).
- **Reading.** `readRange` answers at most `maxRows` rows (100, up to 1000)
  from `offset`: `firstRow` is the sheet row of `values[0]`, `totalRows`
  the rows of the whole range, and `more` with `nextOffset` say there is
  more. `values` gives numbers as numbers and dates as serial numbers
  (46375 is 2026-12-19); `valuesAs: "text"` gives what Excel shows
  (`12/19/2026`, `$1,250.50`); `valuesAs: "formulas"` gives `=SUM(B2:B4)`
  where a cell has a formula. Empty cells are `""`.
- **Writing.** `values` is rows of cells, every row as long. Cells are
  written as if typed: `=SUM(B2:B4)` is a formula, `2026-12-19` becomes a
  date, `""` clears a cell and `null` leaves it as it is. `address` is the
  top-left cell, or a range exactly as big as `values`. `append: true`
  writes below the last row holding values, from the data's first column
  (A1 on an empty sheet). `numberFormat` sets one format on every cell
  written (`yyyy-mm-dd`, `#,##0.00`, `@` for text). The answer's `values`
  are what Excel holds afterwards. At most 100,000 cells per call.
- **Tables.** `addTableRows` adds rows at the end (or at `index`, 0 being
  the first data row). Objects are matched to the header by column name
  (case ignored when no name matches exactly); a column a row leaves out
  stays blank, and a key that is no column is refused with the columns
  listed. Formulas of calculated columns fill in by themselves.
- **Creating.** `createWorkbook` uploads an `.xlsx` with the sheets named
  (the name gets `.xlsx`; `conflict` says what happens when the folder has
  that file), then writes each sheet's `values` from A1 and makes the
  tables (`table: true` or a name; the first row is the header) in one
  workbook session. If Graph refuses a step after the file exists, the
  answer has the workbook and `error`. `manageWorksheet` with
  `action: "add"` does the same for one new sheet at the end.
- **Sessions.** `getWorkbook` reads in one non-persistent session;
  `createWorkbook` and `manageWorksheet` (add with values) write in one
  persistent session, which they close at the end. Other calls are single
  requests.
- **Refusals** quote Graph: `Microsoft Graph answered 404: itemNotFound:
  The resource could not be found` A sheet, table or range name that does
  not exist answers 404 (`ItemNotFound`); a workbook open in the desktop
  app may answer 409 or 423 (try again shortly); 429 says how many seconds
  to wait. A 401 means sign in again.

## findWorkbooks

Find .xlsx workbooks you can open in OneDrive and SharePoint by words in their name or content, newest matches first by relevance.

Request 1:

```json
{
  "query": "budget"
}
```

Response:

```json
{
  "total": 7,
  "more": true,
  "nextOffset": 25,
  "workbooks": [
    {
      "workbook": "b!Fn4cE7tH2kQ9mWz1xV5bR8yL3pJ6sD0aG2uK7oI4eN9qT1wC5vB8nM3hX6jZ0lP/01FINANCEXK3QW7RT2Y6UP4ZM5NB8VC1D9",
      "name": "Budget 2027.xlsx",
      "webUrl": "https://contoso.sharepoint.com/sites/Finance/Shared Documents/Budget 2027.xlsx",
      "size": 30774,
      "modifiedAt": "2026-12-17T11:05:44Z",
      "modifiedBy": "Grace Hopper",
      "summary": "Budget 2027 Summary Region Plan Actual … North 120000 …"
    },
    {
      "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
      "name": "Sales tracker.xlsx",
      "webUrl": "https://contoso.sharepoint.com/sites/Sales/Shared Documents/Sales tracker.xlsx",
      "size": 48213,
      "modifiedAt": "2026-12-18T16:42:07Z",
      "modifiedBy": "Ada Lovelace",
      "summary": "Orders … marketing budget line …"
    }
  ]
}
```

Request 2:

```json
{
  "query": "author:\"Ada Lovelace\" quarterly",
  "limit": 10
}
```

Response:

```json
{
  "total": 0,
  "more": false,
  "workbooks": []
}
```

## getWorkbook

A workbook's file details, its worksheets with the range their data uses, its tables with their columns and row counts, and its range names.

Request 1:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K"
}
```

Response:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "name": "Sales tracker.xlsx",
  "webUrl": "https://contoso.sharepoint.com/sites/Sales/Shared%20Documents/Sales%20tracker.xlsx",
  "size": 48213,
  "modifiedAt": "2026-12-18T16:42:07Z",
  "modifiedBy": "Ada Lovelace",
  "worksheets": [
    {
      "name": "Orders",
      "position": 0,
      "visibility": "Visible",
      "usedRange": "A1:E43",
      "rows": 43,
      "columns": 5
    },
    {
      "name": "Summary",
      "position": 1,
      "visibility": "Visible",
      "usedRange": "A1:C6",
      "rows": 6,
      "columns": 3
    },
    {
      "name": "Lookups",
      "position": 2,
      "visibility": "Hidden",
      "usedRange": "A1:B12",
      "rows": 12,
      "columns": 2
    }
  ],
  "tables": [
    {
      "name": "OrdersTable",
      "worksheet": "Orders",
      "address": "A1:E43",
      "columns": [
        "Order",
        "Date",
        "Customer",
        "Amount",
        "Status"
      ],
      "rows": 42
    }
  ],
  "names": [
    {
      "name": "TaxRate",
      "type": "Range",
      "refersTo": "Summary!$B$8"
    },
    {
      "name": "Regions",
      "type": "Range",
      "refersTo": "Lookups!$A$2:$A$5",
      "hidden": true
    }
  ]
}
```

Request 2:

```json
{
  "workbook": "https://contoso.sharepoint.com/:x:/s/Finance/EQxR7mFvZk1Mm4Gq2b3c4d5BqT9w8v7u6t5s4r3q2p1o0A?e=Xy12Ab"
}
```

Response:

```json
{
  "workbook": "b!Fn4cE7tH2kQ9mWz1xV5bR8yL3pJ6sD0aG2uK7oI4eN9qT1wC5vB8nM3hX6jZ0lP/01FINANCEXK3QW7RT2Y6UP4ZM5NB8VC1D9",
  "name": "Budget 2027.xlsx",
  "webUrl": "https://contoso.sharepoint.com/sites/Finance/Shared%20Documents/Budget%202027.xlsx",
  "size": 30774,
  "modifiedAt": "2026-12-17T11:05:44Z",
  "modifiedBy": "Grace Hopper",
  "worksheets": [
    {
      "name": "Plan 2027",
      "position": 0,
      "visibility": "Visible",
      "usedRange": "A1:F25",
      "rows": 25,
      "columns": 6
    }
  ],
  "tables": [
    {
      "name": "Plan",
      "worksheet": "Plan 2027",
      "address": "A3:F25",
      "columns": [
        "Department",
        "Q1",
        "Q2",
        "Q3",
        "Q4",
        "Year"
      ],
      "rows": 21,
      "totalsRow": true
    }
  ],
  "names": []
}
```

## readRange

Read a page of rows from a sheet's data, an address, a range name or a table: values, the text Excel shows, or formulas.

Request 1:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "sheet": "Summary"
}
```

Response:

```json
{
  "worksheet": "Summary",
  "address": "A1:C6",
  "firstRow": 1,
  "totalRows": 6,
  "rows": 6,
  "values": [
    [
      "Region",
      "Orders",
      "Revenue"
    ],
    [
      "North",
      18,
      22450.5
    ],
    [
      "South",
      14,
      17320
    ],
    [
      "West",
      11,
      13980.25
    ],
    [
      "",
      "",
      ""
    ],
    [
      "Total",
      43,
      53750.75
    ]
  ],
  "more": false
}
```

Request 2:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "table": "OrdersTable",
  "maxRows": 2,
  "valuesAs": "text"
}
```

Response:

```json
{
  "worksheet": "Orders",
  "address": "A2:E43",
  "table": "OrdersTable",
  "headers": [
    "Order",
    "Date",
    "Customer",
    "Amount",
    "Status"
  ],
  "firstRow": 2,
  "totalRows": 42,
  "rows": 2,
  "values": [
    [
      "1001",
      "12/1/2026",
      "Contoso",
      "$1,250.50",
      "Paid"
    ],
    [
      "1002",
      "12/1/2026",
      "Fabrikam",
      "$980.00",
      "Open"
    ]
  ],
  "more": true,
  "nextOffset": 2
}
```

Request 3:

```json
{
  "workbook": "/Finance/Budget 2027.xlsx",
  "address": "'Plan 2027'!B4:C5",
  "valuesAs": "formulas"
}
```

Response:

```json
{
  "worksheet": "Plan 2027",
  "address": "B4:C5",
  "firstRow": 4,
  "totalRows": 2,
  "rows": 2,
  "values": [
    [
      120000,
      95000
    ],
    [
      "=B4*1.05",
      "=C4*1.05"
    ]
  ],
  "more": false
}
```

Request 4:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "address": "Regions",
  "offset": 2
}
```

Response:

```json
{
  "worksheet": "Lookups",
  "address": "A2:A5",
  "firstRow": 4,
  "totalRows": 4,
  "rows": 2,
  "values": [
    [
      "West"
    ],
    [
      "East"
    ]
  ],
  "more": false
}
```

## writeRange

Write rows of values or formulas from a top-left cell, or below a sheet's data with append, optionally with a number format.

Request 1:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "sheet": "Orders",
  "address": "A44",
  "values": [
    [
      1043,
      "2026-12-19",
      "Northwind",
      1520,
      "Open"
    ],
    [
      1044,
      "2026-12-19",
      "Tailspin Toys",
      310.75,
      "Paid"
    ]
  ]
}
```

Response:

```json
{
  "worksheet": "Orders",
  "address": "A44:E45",
  "rows": 2,
  "columns": 5,
  "values": [
    [
      1043,
      46375,
      "Northwind",
      1520,
      "Open"
    ],
    [
      1044,
      46375,
      "Tailspin Toys",
      310.75,
      "Paid"
    ]
  ]
}
```

Request 2:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "sheet": "Log",
  "append": true,
  "values": [
    [
      "2026-12-19 09:30",
      "Ada",
      "Approved the Q1 budget"
    ]
  ],
  "numberFormat": "yyyy-mm-dd hh:mm"
}
```

Response:

```json
{
  "worksheet": "Log",
  "address": "A18:C18",
  "rows": 1,
  "columns": 3,
  "values": [
    [
      46375.395833333336,
      "Ada",
      "Approved the Q1 budget"
    ]
  ]
}
```

Request 3:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "address": "Summary!B7:C7",
  "values": [
    [
      "=SUM(B2:B4)",
      "=SUM(C2:C4)"
    ]
  ]
}
```

Response:

```json
{
  "worksheet": "Summary",
  "address": "B7:C7",
  "rows": 1,
  "columns": 2,
  "values": [
    [
      43,
      53750.75
    ]
  ]
}
```

## addTableRows

Add rows to an Excel table, as lists of cells in column order or as objects keyed by column name; at the end, or at index.

Request 1:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "table": "OrdersTable",
  "rows": [
    [
      1045,
      "2026-12-19",
      "Contoso",
      2210,
      "Open"
    ]
  ]
}
```

Response:

```json
{
  "table": "OrdersTable",
  "added": 1,
  "index": 44,
  "values": [
    [
      1045,
      46375,
      "Contoso",
      2210,
      "Open"
    ]
  ]
}
```

Request 2:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "table": "OrdersTable",
  "rows": [
    {
      "Order": 1046,
      "customer": "Fabrikam",
      "Amount": 99.5
    },
    {
      "Order": 1047,
      "Customer": "Northwind",
      "Status": "Open"
    }
  ],
  "index": 0
}
```

Response:

```json
{
  "table": "OrdersTable",
  "added": 2,
  "index": 0,
  "columns": [
    "Order",
    "Date",
    "Customer",
    "Amount",
    "Status"
  ],
  "values": [
    [
      1046,
      "",
      "Fabrikam",
      99.5,
      ""
    ],
    [
      1047,
      "",
      "Northwind",
      "",
      "Open"
    ]
  ]
}
```

## createWorkbook

Create an .xlsx workbook in your OneDrive or a SharePoint folder, with named worksheets, starting values and tables.

Request 1:

```json
{
  "name": "Q1 pipeline",
  "folder": "/Sales/2027",
  "sheets": [
    {
      "name": "Deals",
      "values": [
        [
          "Deal",
          "Owner",
          "Stage",
          "Amount"
        ],
        [
          "Contoso renewal",
          "Ada",
          "Proposal",
          48000
        ],
        [
          "Fabrikam expansion",
          "Grace",
          "Negotiation",
          72500
        ]
      ],
      "table": "Pipeline"
    },
    {
      "name": "Notes"
    }
  ]
}
```

Response:

```json
{
  "workbook": "b!Xq2nVb7kQ0m3c8LrT5yUo1HfWd9sAeZg4KpJ6iMhN0lO2BvC7xR8tY3uE5wQ1aS/01NEWPIPE7LQ3XKZ5RB2WVYT6MUAH4DOC8",
  "name": "Q1 pipeline.xlsx",
  "webUrl": "https://contoso-my.sharepoint.com/personal/ada_contoso_com/Documents/Sales/2027/Q1%20pipeline.xlsx",
  "size": 8114,
  "modifiedAt": "2026-12-19T10:02:31Z",
  "modifiedBy": "Ada Lovelace",
  "worksheets": [
    "Deals",
    "Notes"
  ],
  "tables": [
    {
      "name": "Pipeline",
      "worksheet": "Deals",
      "address": "A1:D3",
      "columns": [
        "Deal",
        "Owner",
        "Stage",
        "Amount"
      ],
      "rows": 2
    }
  ]
}
```

Request 2:

```json
{
  "name": "Scratch.xlsx",
  "conflict": "rename"
}
```

Response:

```json
{
  "workbook": "b!Xq2nVb7kQ0m3c8LrT5yUo1HfWd9sAeZg4KpJ6iMhN0lO2BvC7xR8tY3uE5wQ1aS/01SCRATCH2B4D6F8H0J2L4N6P8R0T2V4X",
  "name": "Scratch 1.xlsx",
  "webUrl": "https://contoso-my.sharepoint.com/personal/ada_contoso_com/Documents/Scratch%201.xlsx",
  "size": 2391,
  "modifiedAt": "2026-12-19T10:04:12Z",
  "modifiedBy": "Ada Lovelace",
  "worksheets": [
    "Sheet1"
  ]
}
```

## manageWorksheet

Add a worksheet (with values from A1 and a table), rename one, or delete one with everything on it.

Request 1:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "action": "add",
  "sheet": "December",
  "values": [
    [
      "Day",
      "Visits"
    ],
    [
      "2026-12-01",
      1830
    ],
    [
      "2026-12-02",
      1912
    ]
  ],
  "table": true
}
```

Response:

```json
{
  "action": "add",
  "worksheet": {
    "name": "December",
    "position": 3,
    "visibility": "Visible"
  },
  "address": "A1:B3",
  "table": {
    "name": "Table2",
    "worksheet": "December",
    "address": "A1:B3",
    "columns": [
      "Day",
      "Visits"
    ],
    "rows": 2
  }
}
```

Request 2:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "action": "rename",
  "sheet": "Sheet2",
  "newName": "Archive 2025"
}
```

Response:

```json
{
  "action": "rename",
  "worksheet": {
    "name": "Archive 2025",
    "position": 1,
    "visibility": "Visible"
  },
  "renamedFrom": "Sheet2"
}
```

Request 3:

```json
{
  "workbook": "b!pRm8Y1bOGkWlDKUi6c4mH1x2YqZ0nMhLvC3dE4fG5hI6jK7lM8nO9pQrStUvWxYz/01BYE5RZ6QN3ZWBTUFOFD3GSPGOHDJD36K",
  "action": "delete",
  "sheet": "Old data"
}
```

Response:

```json
{
  "action": "delete",
  "deleted": "Old data"
}
```
