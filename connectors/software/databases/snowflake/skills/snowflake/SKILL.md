---
name: snowflake
description: "How to use the snowflake connector: run SQL on Snowflake and get typed rows in one call (waiting for long statements and paging through big results), run several statements as one transaction, cancel a statement, list databases, warehouses, schemas, tables and views, and describe a table with sample rows, with worked request/response examples for runQuery, cancelQuery, listObjects and describeTable. Use before querying or changing data in Snowflake through mesher, or when chaining its results in a workflow."
---

# Snowflake

| You want | Call | Read from the answer |
|---|---|---|
| The databases and warehouses you can use | `listObjects` with nothing | `databases[]`, `warehouses[]` (`state`, `isDefault`) |
| A database's schemas | `listObjects` with `database` | `schemas[]` |
| A schema's tables and views, with sizes | `listObjects` with `database`, `schema` (and `like`) | `objects[]` (`kind`, `rowCount`, `bytes`) |
| A table's columns before writing SQL | `describeTable` | `columns[]` (`type`, `nullable`, `primaryKey`, `comment`) |
| What the data looks like | `describeTable` with `sampleRows` | `sampleRows[]` |
| The answer to a question in SQL | `runQuery` with `sql` | `rows[]`, `columns[]`, `rowCount` |
| Values from the user in the SQL, safely | `runQuery` with `?` in `sql` and `bindings` | `rows[]` |
| To insert, update, delete or merge rows | `runQuery` with the DML | `stats` (`numRowsInserted`…) |
| Several changes that succeed or fail together | `runQuery` with `sql` as a list: `begin`, …, `commit` | `statements[]` |
| A long job without waiting | `runQuery` with `waitSeconds: 0` | `status: "running"`, `statementHandle` |
| The rest of a long or big result | `runQuery` with `statementHandle` (and `offset`) | `status`, `rows[]`, `nextOffset` |
| To stop a statement | `cancelQuery` | `cancelled` |

- **Names.** Snowflake stores unquoted names in uppercase: `analytics.sales.orders` is
  `ANALYTICS.SALES.ORDERS`. Put a name in double quotes when its case, spaces or dots
  matter (`"Q4 Targets"`). `database`, `schema`, `warehouse` and `role` follow the
  same rule (`reporting_wh` means `REPORTING_WH`). `describeTable` takes
  `DATABASE.SCHEMA.NAME`, or the name with `database` and `schema`.
- **Context.** A statement runs in `database`/`schema` (else the user's default
  namespace), on `warehouse` and as `role` (else the connector's `warehouse` and `role`
  inputs, else the user's defaults). Queries on tables need a running or auto-resuming
  warehouse (`listObjects` shows each one's `state`); `SHOW`, `DESCRIBE` and
  `listObjects` need none. A token restricted to one role always runs as that role.
- **Rows.** Rows are objects by column name, typed from Snowflake's column types:
  NUMBER and FLOAT as numbers (a number with more than 15 digits stays text so no
  digit is lost), BOOLEAN as true/false, DATE as `2026-12-18`, TIME as `09:15:01`,
  TIMESTAMP_NTZ as `2026-12-18T09:15:01` (no zone), TIMESTAMP_LTZ as UTC
  (`2026-12-18T09:15:01Z`), TIMESTAMP_TZ with its offset (`…+01:00`), VARIANT, OBJECT
  and ARRAY as JSON, SQL NULL as null. A repeated column name gets `_2`, `_3`.
  `maxRows` (default 100, at most 5000) caps the rows; `rowCount` is the whole
  result's size and `truncated` with `nextOffset` says more follow: call `runQuery` with
  `statementHandle` and `offset` to read on (Snowflake keeps results for 24 hours).
  Prefer aggregating in SQL (`group by`, `limit`) to reading many rows.
- **Waiting.** `runQuery` waits up to `waitSeconds` (default 60, at most 240): a
  statement still running answers `status: "running"` with its `statementHandle`;
  call `runQuery` with that handle to go on waiting, or `cancelQuery` to stop it.
  `waitSeconds: 0` starts it and answers at once. `timeoutSeconds` makes Snowflake
  cancel it after that long.
- **Several statements.** `sql` as a list runs them in order in one session, which
  the API needs for `BEGIN … COMMIT`, `USE`, `SET` variables and temporary tables;
  if one fails, Snowflake stops there and the error names it. Each statement's
  result is in `statements[]`. `bindings` work with a single statement only.
- **Bindings.** `?` placeholders take `bindings` in order: plain values (an integer
  binds as FIXED, a decimal as REAL, true/false as BOOLEAN, text as TEXT, which
  Snowflake converts to the column's type, dates included), or `{type, value}` for an
  explicit Snowflake binding type. Use bindings for values that come from people
  rather than putting them in the SQL.
- **Writes.** `runQuery` runs anything the role may run, DROP and DELETE included:
  confirm with the user before changing or dropping data, and prefer a transaction
  for related changes.
- **Errors** quote Snowflake: `Snowflake answered 422: SQL compilation error: … (code
  000904)`. 401 means the token was refused: expired (after 15 days by default),
  revoked, or used by a user who is not subject to a network policy that lets mesher
  in (see the connector's instructions). A 404 web page means the account input
  names no account.

## runQuery

Runs SQL (a query, DML, DDL, SHOW…; or several statements in order, as a transaction) and answers its typed rows, waiting for long statements and reading every result partition the rows need.

Request:

```json
{
  "sql": "select region, count(*) as orders, sum(amount) as revenue, max(ordered_at) as last_order from orders where ordered_at >= ? group by region order by revenue desc",
  "bindings": [
    "2026-12-01"
  ],
  "database": "analytics",
  "schema": "sales",
  "warehouse": "reporting_wh"
}
```

Response:

```json
{
  "status": "done",
  "statementHandle": "01c1a2b3-0000-7d2e-0000-00a1b2c3d401",
  "columns": [
    {
      "name": "REGION",
      "type": "VARCHAR",
      "nullable": true
    },
    {
      "name": "ORDERS",
      "type": "NUMBER(18,0)",
      "nullable": false
    },
    {
      "name": "REVENUE",
      "type": "NUMBER(38,2)",
      "nullable": true
    },
    {
      "name": "LAST_ORDER",
      "type": "TIMESTAMP_LTZ",
      "nullable": true
    }
  ],
  "rows": [
    {
      "REGION": "EMEA",
      "ORDERS": 412,
      "REVENUE": 98231.5,
      "LAST_ORDER": "2026-12-18T17:42:11.12Z"
    },
    {
      "REGION": "AMER",
      "ORDERS": 388,
      "REVENUE": 87410.0,
      "LAST_ORDER": "2026-12-18T23:58:02Z"
    },
    {
      "REGION": "APAC",
      "ORDERS": 104,
      "REVENUE": 20112.75,
      "LAST_ORDER": null
    }
  ],
  "rowCount": 3,
  "truncated": false
}
```

Request:

```json
{
  "sql": "select event_id, user_id, event, properties, at from analytics.web.events where at >= dateadd(day, -1, current_timestamp()) order by at",
  "maxRows": 3
}
```

Response:

```json
{
  "status": "done",
  "statementHandle": "01c1a2b3-0000-7d2e-0000-00a1b2c3d4f2",
  "columns": [
    {
      "name": "EVENT_ID",
      "type": "NUMBER(38,0)",
      "nullable": false
    },
    {
      "name": "USER_ID",
      "type": "VARCHAR",
      "nullable": true
    },
    {
      "name": "EVENT",
      "type": "VARCHAR",
      "nullable": false
    },
    {
      "name": "PROPERTIES",
      "type": "VARIANT",
      "nullable": true
    },
    {
      "name": "AT",
      "type": "TIMESTAMP_NTZ",
      "nullable": false
    }
  ],
  "rows": [
    {
      "EVENT_ID": 90001,
      "USER_ID": "u_1842",
      "EVENT": "signup",
      "PROPERTIES": {
        "plan": "trial",
        "source": "ads"
      },
      "AT": "2026-12-18T09:00:03.25"
    },
    {
      "EVENT_ID": 90002,
      "USER_ID": "u_1842",
      "EVENT": "checkout",
      "PROPERTIES": {
        "amount": 49,
        "currency": "EUR"
      },
      "AT": "2026-12-18T09:14:40"
    },
    {
      "EVENT_ID": 90003,
      "USER_ID": null,
      "EVENT": "pageview",
      "PROPERTIES": null,
      "AT": "2026-12-18T09:15:01"
    }
  ],
  "rowCount": 5,
  "truncated": true,
  "nextOffset": 3
}
```

Request:

```json
{
  "sql": "create or replace table analytics.sales.orders_2026 as select * from analytics.sales.orders where year(ordered_at) = 2026",
  "warehouse": "transform_wh",
  "timeoutSeconds": 3600,
  "queryTag": "mesher-backfill",
  "waitSeconds": 0
}
```

Response:

```json
{
  "status": "running",
  "statementHandle": "01c1a2b4-0000-7d2e-0000-00a1b2c3d513",
  "waitedSeconds": 0
}
```

Request:

```json
{
  "statementHandle": "01c1a2b3-0000-7d2e-0000-00a1b2c3d4f2",
  "offset": 3
}
```

Response:

```json
{
  "status": "done",
  "statementHandle": "01c1a2b3-0000-7d2e-0000-00a1b2c3d4f2",
  "columns": [
    {
      "name": "EVENT_ID",
      "type": "NUMBER(38,0)",
      "nullable": false
    },
    {
      "name": "USER_ID",
      "type": "VARCHAR",
      "nullable": true
    },
    {
      "name": "EVENT",
      "type": "VARCHAR",
      "nullable": false
    },
    {
      "name": "PROPERTIES",
      "type": "VARIANT",
      "nullable": true
    },
    {
      "name": "AT",
      "type": "TIMESTAMP_NTZ",
      "nullable": false
    }
  ],
  "rows": [
    {
      "EVENT_ID": 90004,
      "USER_ID": "u_2210",
      "EVENT": "signup",
      "PROPERTIES": {
        "plan": "team"
      },
      "AT": "2026-12-18T09:20:59.5"
    },
    {
      "EVENT_ID": 90005,
      "USER_ID": "u_2210",
      "EVENT": "invite",
      "PROPERTIES": {
        "invited": 3
      },
      "AT": "2026-12-18T09:31:12"
    }
  ],
  "rowCount": 5,
  "offset": 3,
  "truncated": false
}
```

Request:

```json
{
  "sql": [
    "begin",
    "update analytics.sales.orders set status = 'shipped' where order_id = 1042",
    "insert into analytics.sales.order_events (order_id, event) values (1042, 'shipped')",
    "commit"
  ],
  "warehouse": "reporting_wh"
}
```

Response:

```json
{
  "status": "done",
  "statementHandle": "01c1a2b5-0000-7d2e-0000-00a1b2c3d520",
  "statements": [
    {
      "statementHandle": "01c1a2b5-0000-7d2e-0000-00a1b2c3d521",
      "columns": [
        {
          "name": "status",
          "type": "VARCHAR",
          "nullable": true
        }
      ],
      "rows": [
        {
          "status": "Statement executed successfully."
        }
      ],
      "rowCount": 1,
      "truncated": false
    },
    {
      "statementHandle": "01c1a2b5-0000-7d2e-0000-00a1b2c3d522",
      "columns": [
        {
          "name": "number of rows updated",
          "type": "NUMBER(19,0)",
          "nullable": false
        },
        {
          "name": "number of multi-joined rows updated",
          "type": "NUMBER(19,0)",
          "nullable": false
        }
      ],
      "rows": [
        {
          "number of rows updated": 1,
          "number of multi-joined rows updated": 0
        }
      ],
      "rowCount": 1,
      "truncated": false,
      "stats": {
        "numRowsUpdated": 1
      }
    },
    {
      "statementHandle": "01c1a2b5-0000-7d2e-0000-00a1b2c3d523",
      "columns": [
        {
          "name": "number of rows inserted",
          "type": "NUMBER(19,0)",
          "nullable": false
        }
      ],
      "rows": [
        {
          "number of rows inserted": 1
        }
      ],
      "rowCount": 1,
      "truncated": false,
      "stats": {
        "numRowsInserted": 1
      }
    },
    {
      "statementHandle": "01c1a2b5-0000-7d2e-0000-00a1b2c3d524",
      "columns": [
        {
          "name": "status",
          "type": "VARCHAR",
          "nullable": true
        }
      ],
      "rows": [
        {
          "status": "Statement executed successfully."
        }
      ],
      "rowCount": 1,
      "truncated": false
    }
  ]
}
```

## cancelQuery

Cancels a statement that is still running, by the statementHandle runQuery answered.

Request:

```json
{
  "statementHandle": "01c1a2b4-0000-7d2e-0000-00a1b2c3d513"
}
```

Response:

```json
{
  "statementHandle": "01c1a2b4-0000-7d2e-0000-00a1b2c3d513",
  "cancelled": true,
  "message": "SQL execution canceled"
}
```

## listObjects

Lists the databases and warehouses the role sees, a database's schemas, or a schema's tables and views with row counts and sizes; needs no running warehouse.

Request:

```json
{}
```

Response:

```json
{
  "databases": [
    {
      "name": "ANALYTICS",
      "kind": "STANDARD",
      "owner": "SYSADMIN",
      "comment": "Curated reporting data",
      "retentionDays": 1,
      "createdAt": "2025-03-02T10:11:12.123Z"
    },
    {
      "name": "RAW",
      "kind": "STANDARD",
      "owner": "LOADER",
      "retentionDays": 1,
      "createdAt": "2025-03-02T10:05:40Z"
    },
    {
      "name": "SNOWFLAKE",
      "kind": "APPLICATION",
      "retentionDays": 1,
      "createdAt": "2024-11-20T08:00:00Z"
    },
    {
      "name": "SNOWFLAKE_SAMPLE_DATA",
      "kind": "IMPORTED DATABASE",
      "owner": "ACCOUNTADMIN",
      "comment": "Sample data for TPC-H and TPC-DS",
      "origin": "SFSALESSHARED.SFC_SAMPLES.SAMPLE_DATA",
      "retentionDays": 1,
      "createdAt": "2024-11-20T08:00:01Z"
    }
  ],
  "warehouses": [
    {
      "name": "REPORTING_WH",
      "state": "STARTED",
      "type": "STANDARD",
      "size": "X-Small",
      "running": 1,
      "queued": 0,
      "autoSuspendSeconds": 60,
      "autoResume": true,
      "owner": "SYSADMIN",
      "comment": "Dashboards and ad-hoc queries",
      "isDefault": true
    },
    {
      "name": "TRANSFORM_WH",
      "state": "SUSPENDED",
      "type": "STANDARD",
      "size": "Medium",
      "running": 0,
      "queued": 0,
      "autoSuspendSeconds": 300,
      "autoResume": true,
      "owner": "SYSADMIN",
      "comment": "dbt runs"
    }
  ]
}
```

Request:

```json
{
  "database": "analytics"
}
```

Response:

```json
{
  "database": "ANALYTICS",
  "schemas": [
    {
      "name": "INFORMATION_SCHEMA",
      "comment": "Views describing the contents of schemas in this database",
      "retentionDays": 1,
      "createdAt": "2026-12-19T08:00:00Z"
    },
    {
      "name": "PUBLIC",
      "owner": "SYSADMIN",
      "retentionDays": 1,
      "createdAt": "2025-03-02T10:11:12Z"
    },
    {
      "name": "SALES",
      "owner": "SYSADMIN",
      "comment": "Orders, customers and revenue",
      "retentionDays": 7,
      "createdAt": "2025-03-02T10:20:00Z"
    },
    {
      "name": "WEB",
      "owner": "SYSADMIN",
      "comment": "Site events",
      "retentionDays": 1,
      "createdAt": "2025-04-11T15:30:00Z"
    }
  ]
}
```

Request:

```json
{
  "database": "analytics",
  "schema": "sales",
  "like": "%order%",
  "role": "analyst"
}
```

Response:

```json
{
  "database": "ANALYTICS",
  "schema": "SALES",
  "objects": [
    {
      "name": "OPEN_ORDERS",
      "kind": "VIEW",
      "owner": "SYSADMIN",
      "comment": "Orders not shipped yet",
      "createdAt": "2025-03-02T10:26:00Z"
    },
    {
      "name": "ORDER_EVENTS",
      "kind": "TABLE",
      "rowCount": 5120988,
      "bytes": 161480704,
      "owner": "SYSADMIN",
      "createdAt": "2025-05-14T09:00:00Z"
    },
    {
      "name": "ORDERS",
      "kind": "TABLE",
      "rowCount": 1284331,
      "bytes": 48210944,
      "owner": "SYSADMIN",
      "comment": "One row per order",
      "clusterBy": "LINEAR(ordered_at)",
      "createdAt": "2025-03-02T10:25:00.5Z"
    },
    {
      "name": "ORDERS_DAILY",
      "kind": "DYNAMIC TABLE",
      "rowCount": 712,
      "bytes": 30208,
      "owner": "SYSADMIN",
      "comment": "Orders and revenue per day, refreshed every hour",
      "createdAt": "2026-01-08T12:00:00Z"
    }
  ]
}
```

## describeTable

A table's or view's columns (type, nullability, default, keys, comments, masking policy), kind, row count, size, owner and clustering, and optionally a few sample rows.

Request:

```json
{
  "table": "analytics.sales.orders",
  "sampleRows": 2,
  "warehouse": "reporting_wh"
}
```

Response:

```json
{
  "database": "ANALYTICS",
  "schema": "SALES",
  "name": "ORDERS",
  "kind": "TABLE",
  "rowCount": 1284331,
  "bytes": 48210944,
  "owner": "SYSADMIN",
  "comment": "One row per order",
  "clusterBy": "LINEAR(ordered_at)",
  "createdAt": "2025-03-02T10:25:00.5Z",
  "columns": [
    {
      "name": "ORDER_ID",
      "type": "NUMBER(38,0)",
      "nullable": false,
      "primaryKey": true
    },
    {
      "name": "CUSTOMER_ID",
      "type": "NUMBER(38,0)",
      "nullable": false
    },
    {
      "name": "STATUS",
      "type": "VARCHAR(20)",
      "nullable": true,
      "default": "'new'",
      "comment": "new, paid, shipped or cancelled"
    },
    {
      "name": "AMOUNT",
      "type": "NUMBER(12,2)",
      "nullable": true
    },
    {
      "name": "ORDERED_AT",
      "type": "TIMESTAMP_LTZ(9)",
      "nullable": false,
      "default": "CURRENT_TIMESTAMP()"
    },
    {
      "name": "EMAIL",
      "type": "VARCHAR(255)",
      "nullable": true,
      "maskingPolicy": "ANALYTICS.GOVERNANCE.EMAIL_MASK"
    },
    {
      "name": "IS_PAID",
      "type": "BOOLEAN",
      "nullable": true,
      "expression": "STATUS IN ('paid', 'shipped')"
    }
  ],
  "sampleRows": [
    {
      "ORDER_ID": 1042,
      "CUSTOMER_ID": 311,
      "STATUS": "shipped",
      "AMOUNT": 129.9,
      "ORDERED_AT": "2026-12-17T14:03:22Z",
      "EMAIL": "***MASKED***",
      "IS_PAID": true
    },
    {
      "ORDER_ID": 1043,
      "CUSTOMER_ID": 87,
      "STATUS": "new",
      "AMOUNT": 15.0,
      "ORDERED_AT": "2026-12-18T08:41:09.5Z",
      "EMAIL": "***MASKED***",
      "IS_PAID": false
    }
  ]
}
```

Request:

```json
{
  "table": "\"Q4 Targets\"",
  "database": "analytics",
  "schema": "sales",
  "role": "analyst"
}
```

Response:

```json
{
  "database": "ANALYTICS",
  "schema": "SALES",
  "name": "Q4 Targets",
  "kind": "VIEW",
  "owner": "ANALYST",
  "comment": "Revenue targets per region for Q4",
  "createdAt": "2026-10-01T09:00:00Z",
  "columns": [
    {
      "name": "Region",
      "type": "VARCHAR(16777216)",
      "nullable": true
    },
    {
      "name": "Target",
      "type": "NUMBER(38,2)",
      "nullable": true
    }
  ]
}
```
