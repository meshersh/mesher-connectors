---
name: redash
description: "How to use the redash connector: find saved queries and dashboards, run a saved or ad-hoc query and get its rows in one call, read a dashboard with each widget's data, write, publish, schedule and archive queries, build dashboards from visualizations and text, list data sources with their tables and columns, and create, mute or delete alerts, with worked request/response examples for listQueries, getQuery, runQuery, saveQuery, listDashboards, getDashboard, saveDashboard, listDataSources, listAlerts and saveAlert. Use before working on a self-hosted Redash through mesher, or when chaining its results in a workflow."
---

# Redash

| You want | Call | Read from the answer |
|---|---|---|
| The queries that exist, or one by words or tag | `listQueries` (`search`, `tags`) | `queries[].id`, `parameters`, `lastRunAt` |
| Your own queries, or the archived ones | `listQueries` with `mine` or `archived` | `queries[]` |
| A query's SQL, parameters and visualizations | `getQuery` | `sql`, `parameters[]`, `visualizations[].id` |
| The numbers a saved query gives now | `runQuery` with `queryId` | `rows[]`, `columns[]` |
| The same with other parameter values | `runQuery` with `parameters` | `parameters` (the values used), `rows[]` |
| A recent cached result rather than a new run | `runQuery` with `maxAge` (seconds, or -1) | `fromCache`, `retrievedAt` |
| To run your own SQL | `runQuery` with `dataSourceId` and `sql` | `rows[]` |
| A run that took longer than waitSeconds | `runQuery` with `jobId` | `status`, then `rows[]` |
| Which data sources exist, and their ids | `listDataSources` | `dataSources[]` |
| A source's tables and columns, to write SQL | `listDataSources` with `dataSourceId` (and `search`) | `schema.tables[].columns` |
| The dashboards that exist | `listDashboards` (`search`, `tags`, `mine`) | `dashboards[].id`, `url` |
| What a dashboard shows, with its data | `getDashboard` with `rows` | `widgets[].result.rows` |
| To save SQL as a query, publish or schedule it | `saveQuery` | `query.id`, `query.visualizations` |
| To change or archive a query | `saveQuery` with `queryId` | `action`, `query` |
| To build a dashboard, or add and remove widgets | `saveDashboard` | `dashboard.widgets[]`, `addedWidgets` |
| Which alerts fire now | `listAlerts` with `state: "triggered"` | `alerts[].condition`, `lastTriggeredAt` |
| To create, change, mute or delete an alert | `saveAlert` | `action`, `alert` |

- **Ids.** Queries, dashboards, visualizations, widgets, data sources and
  alerts are named by number (12). `getDashboard` also takes a dashboard's
  address (`https://redash.example.com/dashboards/3-sales-overview`) or slug
  (`sales-overview`); the other tools take its id. A run's `jobId` is a
  UUID.
- **Running queries.** `runQuery` starts the run, checks Redash's job with
  growing pauses (1, 1, 2, 3, then 5 seconds) for up to `waitSeconds`
  (default 60), then reads the result: `status: "done"` with `columns`,
  `rowCount` and the first `maxRows` rows (default 100, at most 1000;
  `truncated` says more were left out). A run still going answers
  `status: "queued"` or `"running"` with its `jobId`: call `runQuery` with
  `jobId` alone to go on waiting. `maxAge` 0 (default) always runs the
  query; a number of seconds takes a cached result that recent, -1 any
  cached result (`fromCache: true`). A run that fails answers a tool error
  quoting the database (`column "nope" does not exist`).
- **Parameters.** `{{ since }}` in a query's SQL is a parameter. Redash's
  API does not fill in a parameter's saved value, so `runQuery` reads the
  query and sends the saved value of every parameter you leave out
  (`parameters` in the answer shows the values used). A date range is
  `{"start": "2026-12-01", "end": "2026-12-31"}`. A saved value that is a
  dynamic date (`d_last_7_days`) is worked out only by Redash's web page:
  give that parameter yourself. A name the query does not have is refused
  before anything is sent. Ad-hoc SQL takes `parameters` as given.
- **Writing queries.** A new query needs `name`, `sql` and `dataSourceId`;
  Redash creates it as a draft with a Table visualization (`publish: true`
  publishes it in the same call). `parameters` replaces the parameter
  definitions (`type` text, number, enum with `options`, query with
  `queryId`, date, date-range...). `schedule` refreshes the query: `every`
  as seconds or `30m`, `1h`, `1d`, `1w`, with `at` (HH:MM in UTC) for whole
  days and `weekday` for whole weeks, and `until` a date; `schedule: null`
  stops it. `archive: true` archives (it stays readable, and
  `listQueries` with `archived` lists it).
- **Dashboards.** `getDashboard` lists the widgets top to bottom with what
  each shows: a visualization (its query) or text. With `rows`, each
  widget's query runs once with its saved parameter values (and values the
  widget fixes); a cached result will do. Each widget then carries `result`
  (its rows), `pending` (its job: run it with `runQuery`) or `error`.
  `saveDashboard` adds widgets from a `visualizationId` (`getQuery` lists
  a query's), a `queryId` (its first visualization, the table) or `text`
  (Markdown), half or full width, in rows below the existing widgets;
  `removeWidgets` takes widget ids from `getDashboard`.
- **Alerts** check one column of a query's latest result: the `first`
  row's value, or the `min` or `max`, against `value` with `op`. `state` is
  `triggered`, `ok` or `unknown` (not checked yet). `rearm` is how many
  seconds pass before a still-triggered alert notifies again (0: once).
  Changing an alert keeps every setting you do not give.
- **Access.** The key is a user API key, with that user's permissions: a
  query or data source the user may not see answers 403 or 404, and a
  `viewOnly` data source runs saved queries but not new SQL. A key Redash
  does not take answers `Redash answered 404: Couldn't find resource.
  Please login and try again`: copy the key again from the profile page.

## listQueries

Saved queries with their data source, tags, parameters, schedule and last run.

Request 1:

```json
{}
```

Response:

```json
{
  "count": 3,
  "page": 1,
  "more": false,
  "queries": [
    {
      "id": 12,
      "name": "Revenue by region",
      "description": "Orders and revenue per region since a date",
      "dataSourceId": 1,
      "tags": [
        "sales"
      ],
      "draft": false,
      "archived": false,
      "schedule": {
        "everySeconds": 86400,
        "at": "07:30"
      },
      "parameters": [
        "since"
      ],
      "author": "Ada Lovelace",
      "lastRunAt": "2026-12-19T07:30:04.512Z",
      "runtime": 0.0213,
      "updatedAt": "2026-12-18T09:12:44.120Z",
      "url": "https://redash.example.com/queries/12"
    },
    {
      "id": 14,
      "name": "Orders today",
      "dataSourceId": 1,
      "tags": [
        "sales",
        "daily"
      ],
      "draft": false,
      "archived": false,
      "author": "Ada Lovelace",
      "lastRunAt": "2026-12-19T08:00:02.020Z",
      "runtime": 0.0041,
      "updatedAt": "2026-12-17T16:40:00.000Z",
      "url": "https://redash.example.com/queries/14"
    },
    {
      "id": 15,
      "name": "Top customers",
      "dataSourceId": 2,
      "tags": [],
      "draft": true,
      "archived": false,
      "author": "Grace Hopper",
      "updatedAt": "2026-12-16T11:05:31.000Z",
      "url": "https://redash.example.com/queries/15"
    }
  ]
}
```

Request 2:

```json
{
  "search": "revenue",
  "tags": [
    "sales"
  ],
  "pageSize": 10
}
```

Response:

```json
{
  "count": 1,
  "page": 1,
  "more": false,
  "queries": [
    {
      "id": 12,
      "name": "Revenue by region",
      "description": "Orders and revenue per region since a date",
      "dataSourceId": 1,
      "tags": [
        "sales"
      ],
      "draft": false,
      "archived": false,
      "schedule": {
        "everySeconds": 86400,
        "at": "07:30"
      },
      "parameters": [
        "since"
      ],
      "author": "Ada Lovelace",
      "lastRunAt": "2026-12-19T07:30:04.512Z",
      "runtime": 0.0213,
      "updatedAt": "2026-12-18T09:12:44.120Z",
      "url": "https://redash.example.com/queries/12"
    }
  ]
}
```

Request 3:

```json
{
  "mine": true,
  "page": 2,
  "pageSize": 2
}
```

Response:

```json
{
  "count": 3,
  "page": 2,
  "more": false,
  "queries": [
    {
      "id": 14,
      "name": "Orders today",
      "dataSourceId": 1,
      "tags": [
        "sales",
        "daily"
      ],
      "draft": false,
      "archived": false,
      "author": "Ada Lovelace",
      "lastRunAt": "2026-12-19T08:00:02.020Z",
      "runtime": 0.0041,
      "updatedAt": "2026-12-17T16:40:00.000Z",
      "url": "https://redash.example.com/queries/14"
    }
  ]
}
```

## getQuery

A query's SQL, its parameters with their types and saved values, its schedule and its visualizations (the ids saveDashboard adds).

Request:

```json
{
  "queryId": 12
}
```

Response:

```json
{
  "id": 12,
  "name": "Revenue by region",
  "description": "Orders and revenue per region since a date",
  "dataSourceId": 1,
  "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\ngroup by 1 order by 1",
  "tags": [
    "sales"
  ],
  "draft": false,
  "archived": false,
  "schedule": {
    "everySeconds": 86400,
    "at": "07:30"
  },
  "parameters": [
    {
      "name": "since",
      "title": "Since",
      "type": "date",
      "value": "2026-12-01"
    }
  ],
  "visualizations": [
    {
      "id": 21,
      "type": "TABLE",
      "name": "Table"
    },
    {
      "id": 22,
      "type": "CHART",
      "name": "Revenue chart"
    }
  ],
  "version": 4,
  "canEdit": true,
  "author": "Ada Lovelace",
  "lastModifiedBy": "Ada Lovelace",
  "latestResultId": 40,
  "createdAt": "2026-11-02T14:03:10.488Z",
  "updatedAt": "2026-12-18T09:12:44.120Z",
  "url": "https://redash.example.com/queries/12"
}
```

## runQuery

Runs a query and answers its rows in one call: it starts the run, checks the job with growing pauses, then reads the result.

Request 1:

```json
{
  "queryId": 12
}
```

Response:

```json
{
  "status": "done",
  "queryId": 12,
  "queryName": "Revenue by region",
  "parameters": {
    "since": "2026-12-01"
  },
  "fromCache": false,
  "queryResultId": 42,
  "retrievedAt": "2026-12-19T10:54:11.172Z",
  "runtime": 0.0077,
  "columns": [
    {
      "name": "region",
      "type": "string"
    },
    {
      "name": "orders",
      "type": "integer"
    },
    {
      "name": "revenue",
      "type": "float"
    }
  ],
  "rowCount": 3,
  "truncated": false,
  "rows": [
    {
      "region": "APAC",
      "orders": 20,
      "revenue": 4575.0
    },
    {
      "region": "EU",
      "orders": 20,
      "revenue": 4725.0
    },
    {
      "region": "US",
      "orders": 20,
      "revenue": 4425.0
    }
  ]
}
```

Request 2:

```json
{
  "queryId": 12,
  "parameters": {
    "since": "2026-12-10"
  },
  "maxAge": 3600,
  "maxRows": 2
}
```

Response:

```json
{
  "status": "done",
  "queryId": 12,
  "queryName": "Revenue by region",
  "parameters": {
    "since": "2026-12-10"
  },
  "fromCache": true,
  "queryResultId": 40,
  "retrievedAt": "2026-12-19T09:41:27.903Z",
  "runtime": 0.0102,
  "columns": [
    {
      "name": "region",
      "type": "string"
    },
    {
      "name": "orders",
      "type": "integer"
    },
    {
      "name": "revenue",
      "type": "float"
    }
  ],
  "rowCount": 3,
  "truncated": true,
  "rows": [
    {
      "region": "APAC",
      "orders": 9,
      "revenue": 2160.0
    },
    {
      "region": "EU",
      "orders": 9,
      "revenue": 2227.5
    }
  ]
}
```

Request 3:

```json
{
  "dataSourceId": 1,
  "sql": "select region, count(*) as orders, sum(amount) as revenue from shop.orders group by 1 order by 1"
}
```

Response:

```json
{
  "status": "done",
  "dataSourceId": 1,
  "fromCache": false,
  "queryResultId": 43,
  "retrievedAt": "2026-12-19T10:58:40.310Z",
  "runtime": 0.4182,
  "columns": [
    {
      "name": "region",
      "type": "string"
    },
    {
      "name": "orders",
      "type": "integer"
    },
    {
      "name": "revenue",
      "type": "float"
    }
  ],
  "rowCount": 3,
  "truncated": false,
  "rows": [
    {
      "region": "APAC",
      "orders": 412,
      "revenue": 98650.0
    },
    {
      "region": "EU",
      "orders": 538,
      "revenue": 131204.5
    },
    {
      "region": "US",
      "orders": 601,
      "revenue": 152310.0
    }
  ]
}
```

Request 4:

```json
{
  "dataSourceId": 1,
  "sql": "select * from shop.orders_archive",
  "waitSeconds": 0
}
```

Response:

```json
{
  "status": "queued",
  "dataSourceId": 1,
  "jobId": "a4b3c2d1-e0f9-4a8b-b7c6-d5e4f3a2b1c0",
  "waitedSeconds": 0
}
```

Request 5:

```json
{
  "jobId": "a4b3c2d1-e0f9-4a8b-b7c6-d5e4f3a2b1c0",
  "waitSeconds": 30
}
```

Response:

```json
{
  "status": "done",
  "fromCache": false,
  "queryResultId": 43,
  "retrievedAt": "2026-12-19T10:58:40.310Z",
  "runtime": 0.4182,
  "columns": [
    {
      "name": "region",
      "type": "string"
    },
    {
      "name": "orders",
      "type": "integer"
    },
    {
      "name": "revenue",
      "type": "float"
    }
  ],
  "rowCount": 3,
  "truncated": false,
  "rows": [
    {
      "region": "APAC",
      "orders": 412,
      "revenue": 98650.0
    },
    {
      "region": "EU",
      "orders": 538,
      "revenue": 131204.5
    },
    {
      "region": "US",
      "orders": 601,
      "revenue": 152310.0
    }
  ]
}
```

## saveQuery

Writes queries. A new query needs name, sql and dataSourceId; Redash creates it as a draft with a Table visualization, and publish: true publishes it in the same call.

Request 1:

```json
{
  "name": "Revenue by region",
  "dataSourceId": 1,
  "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\ngroup by 1 order by 1",
  "description": "Orders and revenue per region since a date",
  "tags": [
    "sales"
  ],
  "parameters": [
    {
      "name": "since",
      "title": "Since",
      "type": "date",
      "value": "2026-12-01"
    }
  ],
  "publish": true
}
```

Response:

```json
{
  "action": "created",
  "query": {
    "id": 12,
    "name": "Revenue by region",
    "description": "Orders and revenue per region since a date",
    "dataSourceId": 1,
    "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\ngroup by 1 order by 1",
    "tags": [
      "sales"
    ],
    "draft": false,
    "archived": false,
    "parameters": [
      {
        "name": "since",
        "title": "Since",
        "type": "date",
        "value": "2026-12-01"
      }
    ],
    "visualizations": [
      {
        "id": 21,
        "type": "TABLE",
        "name": "Table"
      }
    ],
    "version": 1,
    "canEdit": true,
    "author": "Ada Lovelace",
    "lastModifiedBy": "Ada Lovelace",
    "createdAt": "2026-12-19T11:02:00.000Z",
    "updatedAt": "2026-12-19T11:02:01.000Z",
    "url": "https://redash.example.com/queries/12"
  }
}
```

Request 2:

```json
{
  "queryId": 12,
  "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\nand status = 'paid'\ngroup by 1 order by 1",
  "schedule": {
    "every": "1d",
    "at": "06:00"
  }
}
```

Response:

```json
{
  "action": "updated",
  "query": {
    "id": 12,
    "name": "Revenue by region",
    "description": "Orders and revenue per region since a date",
    "dataSourceId": 1,
    "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\nand status = 'paid'\ngroup by 1 order by 1",
    "tags": [
      "sales"
    ],
    "draft": false,
    "archived": false,
    "schedule": {
      "everySeconds": 86400,
      "at": "06:00"
    },
    "parameters": [
      {
        "name": "since",
        "title": "Since",
        "type": "date",
        "value": "2026-12-01"
      }
    ],
    "visualizations": [
      {
        "id": 21,
        "type": "TABLE",
        "name": "Table"
      },
      {
        "id": 22,
        "type": "CHART",
        "name": "Revenue chart"
      }
    ],
    "version": 5,
    "canEdit": true,
    "author": "Ada Lovelace",
    "lastModifiedBy": "Ada Lovelace",
    "latestResultId": 40,
    "createdAt": "2026-11-02T14:03:10.488Z",
    "updatedAt": "2026-12-19T11:10:00.000Z",
    "url": "https://redash.example.com/queries/12"
  }
}
```

Request 3:

```json
{
  "queryId": 12,
  "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\nand region = '{{ region }}'\ngroup by 1 order by 1",
  "parameters": [
    {
      "name": "since",
      "title": "Since",
      "type": "date",
      "value": "2026-12-01"
    },
    {
      "name": "region",
      "type": "enum",
      "title": "Region",
      "options": [
        "EU",
        "US",
        "APAC"
      ],
      "value": "EU"
    }
  ]
}
```

Response:

```json
{
  "action": "updated",
  "query": {
    "id": 12,
    "name": "Revenue by region",
    "description": "Orders and revenue per region since a date",
    "dataSourceId": 1,
    "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\nand region = '{{ region }}'\ngroup by 1 order by 1",
    "tags": [
      "sales"
    ],
    "draft": false,
    "archived": false,
    "schedule": {
      "everySeconds": 86400,
      "at": "07:30"
    },
    "parameters": [
      {
        "name": "since",
        "title": "Since",
        "type": "date",
        "value": "2026-12-01"
      },
      {
        "name": "region",
        "title": "Region",
        "type": "enum",
        "value": "EU",
        "options": [
          "EU",
          "US",
          "APAC"
        ]
      }
    ],
    "visualizations": [
      {
        "id": 21,
        "type": "TABLE",
        "name": "Table"
      },
      {
        "id": 22,
        "type": "CHART",
        "name": "Revenue chart"
      }
    ],
    "version": 5,
    "canEdit": true,
    "author": "Ada Lovelace",
    "lastModifiedBy": "Ada Lovelace",
    "latestResultId": 40,
    "createdAt": "2026-11-02T14:03:10.488Z",
    "updatedAt": "2026-12-19T11:12:00.000Z",
    "url": "https://redash.example.com/queries/12"
  }
}
```

Request 4:

```json
{
  "queryId": 12,
  "schedule": null,
  "publish": false
}
```

Response:

```json
{
  "action": "updated",
  "query": {
    "id": 12,
    "name": "Revenue by region",
    "description": "Orders and revenue per region since a date",
    "dataSourceId": 1,
    "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\ngroup by 1 order by 1",
    "tags": [
      "sales"
    ],
    "draft": true,
    "archived": false,
    "parameters": [
      {
        "name": "since",
        "title": "Since",
        "type": "date",
        "value": "2026-12-01"
      }
    ],
    "visualizations": [
      {
        "id": 21,
        "type": "TABLE",
        "name": "Table"
      },
      {
        "id": 22,
        "type": "CHART",
        "name": "Revenue chart"
      }
    ],
    "version": 5,
    "canEdit": true,
    "author": "Ada Lovelace",
    "lastModifiedBy": "Ada Lovelace",
    "latestResultId": 40,
    "createdAt": "2026-11-02T14:03:10.488Z",
    "updatedAt": "2026-12-19T11:14:00.000Z",
    "url": "https://redash.example.com/queries/12"
  }
}
```

Request 5:

```json
{
  "queryId": 12,
  "archive": true
}
```

Response:

```json
{
  "action": "archived",
  "query": {
    "id": 12,
    "name": "Revenue by region",
    "description": "Orders and revenue per region since a date",
    "dataSourceId": 1,
    "sql": "select region, count(*) as orders, sum(amount) as revenue\nfrom shop.orders\nwhere created_at >= '{{ since }}'\ngroup by 1 order by 1",
    "tags": [
      "sales"
    ],
    "draft": false,
    "archived": true,
    "parameters": [
      {
        "name": "since",
        "title": "Since",
        "type": "date",
        "value": "2026-12-01"
      }
    ],
    "visualizations": [
      {
        "id": 21,
        "type": "TABLE",
        "name": "Table"
      },
      {
        "id": 22,
        "type": "CHART",
        "name": "Revenue chart"
      }
    ],
    "version": 5,
    "canEdit": true,
    "author": "Ada Lovelace",
    "lastModifiedBy": "Ada Lovelace",
    "latestResultId": 40,
    "createdAt": "2026-11-02T14:03:10.488Z",
    "updatedAt": "2026-12-19T11:16:00.000Z",
    "url": "https://redash.example.com/queries/12"
  }
}
```

## listDashboards

Dashboards with their tags, whether each is a draft, and their address.

Request 1:

```json
{}
```

Response:

```json
{
  "count": 3,
  "page": 1,
  "more": false,
  "dashboards": [
    {
      "id": 3,
      "slug": "sales-overview",
      "name": "Sales overview",
      "tags": [
        "sales"
      ],
      "draft": false,
      "archived": false,
      "author": "Ada Lovelace",
      "updatedAt": "2026-12-18T09:20:00.000Z",
      "url": "https://redash.example.com/dashboards/3-sales-overview"
    },
    {
      "id": 5,
      "slug": "weekly-kpis",
      "name": "Weekly KPIs",
      "tags": [
        "weekly",
        "sales"
      ],
      "draft": false,
      "archived": false,
      "author": "Ada Lovelace",
      "updatedAt": "2026-12-15T12:00:00.000Z",
      "url": "https://redash.example.com/dashboards/5-weekly-kpis"
    },
    {
      "id": 6,
      "slug": "support-load-draft",
      "name": "Support load (draft)",
      "tags": [],
      "draft": true,
      "archived": false,
      "author": "Ada Lovelace",
      "updatedAt": "2026-12-10T12:00:00.000Z",
      "url": "https://redash.example.com/dashboards/6-support-load-draft"
    }
  ]
}
```

Request 2:

```json
{
  "search": "sales",
  "tags": [
    "weekly"
  ],
  "mine": true
}
```

Response:

```json
{
  "count": 1,
  "page": 1,
  "more": false,
  "dashboards": [
    {
      "id": 5,
      "slug": "weekly-kpis",
      "name": "Weekly KPIs",
      "tags": [
        "weekly",
        "sales"
      ],
      "draft": false,
      "archived": false,
      "author": "Ada Lovelace",
      "updatedAt": "2026-12-15T12:00:00.000Z",
      "url": "https://redash.example.com/dashboards/5-weekly-kpis"
    }
  ]
}
```

## getDashboard

A dashboard's widgets top to bottom. With rows, each widget's query runs once (a cached result will do) with its saved parameter values, and the widget carries its rows.

Request 1:

```json
{
  "dashboard": 3
}
```

Response:

```json
{
  "id": 3,
  "slug": "sales-overview",
  "name": "Sales overview",
  "tags": [
    "sales"
  ],
  "draft": false,
  "archived": false,
  "author": "Ada Lovelace",
  "updatedAt": "2026-12-18T09:20:00.000Z",
  "url": "https://redash.example.com/dashboards/3-sales-overview",
  "widgets": [
    {
      "id": 31,
      "type": "visualization",
      "visualization": {
        "id": 22,
        "type": "CHART",
        "name": "Revenue chart"
      },
      "query": {
        "id": 12,
        "name": "Revenue by region"
      },
      "position": {
        "col": 0,
        "row": 0,
        "width": 6,
        "height": 8
      }
    },
    {
      "id": 32,
      "type": "visualization",
      "visualization": {
        "id": 23,
        "type": "COUNTER",
        "name": "Orders today"
      },
      "query": {
        "id": 14,
        "name": "Orders today"
      },
      "position": {
        "col": 6,
        "row": 0,
        "width": 6,
        "height": 8
      }
    },
    {
      "id": 33,
      "type": "text",
      "text": "Numbers refresh daily at 07:30 UTC.",
      "position": {
        "col": 0,
        "row": 8,
        "width": 12,
        "height": 3
      }
    }
  ]
}
```

Request 2:

```json
{
  "dashboard": "https://redash.example.com/dashboards/3-sales-overview",
  "rows": 5
}
```

Response:

```json
{
  "id": 3,
  "slug": "sales-overview",
  "name": "Sales overview",
  "tags": [
    "sales"
  ],
  "draft": false,
  "archived": false,
  "author": "Ada Lovelace",
  "updatedAt": "2026-12-18T09:20:00.000Z",
  "url": "https://redash.example.com/dashboards/3-sales-overview",
  "widgets": [
    {
      "id": 31,
      "type": "visualization",
      "visualization": {
        "id": 22,
        "type": "CHART",
        "name": "Revenue chart"
      },
      "query": {
        "id": 12,
        "name": "Revenue by region"
      },
      "position": {
        "col": 0,
        "row": 0,
        "width": 6,
        "height": 8
      },
      "result": {
        "queryResultId": 40,
        "retrievedAt": "2026-12-19T07:30:04.512Z",
        "runtime": 0.0213,
        "columns": [
          {
            "name": "region",
            "type": "string"
          },
          {
            "name": "orders",
            "type": "integer"
          },
          {
            "name": "revenue",
            "type": "float"
          }
        ],
        "rowCount": 3,
        "truncated": false,
        "rows": [
          {
            "region": "APAC",
            "orders": 20,
            "revenue": 4575.0
          },
          {
            "region": "EU",
            "orders": 20,
            "revenue": 4725.0
          },
          {
            "region": "US",
            "orders": 20,
            "revenue": 4425.0
          }
        ]
      }
    },
    {
      "id": 32,
      "type": "visualization",
      "visualization": {
        "id": 23,
        "type": "COUNTER",
        "name": "Orders today"
      },
      "query": {
        "id": 14,
        "name": "Orders today"
      },
      "position": {
        "col": 6,
        "row": 0,
        "width": 6,
        "height": 8
      },
      "result": {
        "queryResultId": 44,
        "retrievedAt": "2026-12-19T11:00:03.000Z",
        "runtime": 0.0039,
        "columns": [
          {
            "name": "orders",
            "type": "integer"
          }
        ],
        "rowCount": 1,
        "truncated": false,
        "rows": [
          {
            "orders": 37
          }
        ]
      }
    },
    {
      "id": 33,
      "type": "text",
      "text": "Numbers refresh daily at 07:30 UTC.",
      "position": {
        "col": 0,
        "row": 8,
        "width": 12,
        "height": 3
      }
    }
  ]
}
```

Request 3:

```json
{
  "dashboard": "sales-overview"
}
```

Response:

```json
{
  "id": 3,
  "slug": "sales-overview",
  "name": "Sales overview",
  "tags": [
    "sales"
  ],
  "draft": false,
  "archived": false,
  "author": "Ada Lovelace",
  "updatedAt": "2026-12-18T09:20:00.000Z",
  "url": "https://redash.example.com/dashboards/3-sales-overview",
  "widgets": [
    {
      "id": 31,
      "type": "visualization",
      "visualization": {
        "id": 22,
        "type": "CHART",
        "name": "Revenue chart"
      },
      "query": {
        "id": 12,
        "name": "Revenue by region"
      },
      "position": {
        "col": 0,
        "row": 0,
        "width": 6,
        "height": 8
      }
    },
    {
      "id": 32,
      "type": "visualization",
      "visualization": {
        "id": 23,
        "type": "COUNTER",
        "name": "Orders today"
      },
      "query": {
        "id": 14,
        "name": "Orders today"
      },
      "position": {
        "col": 6,
        "row": 0,
        "width": 6,
        "height": 8
      }
    },
    {
      "id": 33,
      "type": "text",
      "text": "Numbers refresh daily at 07:30 UTC.",
      "position": {
        "col": 0,
        "row": 8,
        "width": 12,
        "height": 3
      }
    }
  ]
}
```

## saveDashboard

Builds dashboards: a new one needs a name; widgets go in rows below the existing ones, two half-width widgets to a row.

Request 1:

```json
{
  "name": "Sales overview",
  "tags": [
    "sales"
  ],
  "publish": true,
  "addWidgets": [
    {
      "queryId": 12
    },
    {
      "visualizationId": 23
    },
    {
      "text": "Numbers refresh daily at 07:30 UTC.",
      "width": "full"
    }
  ]
}
```

Response:

```json
{
  "action": "created",
  "dashboard": {
    "id": 3,
    "slug": "sales-overview",
    "name": "Sales overview",
    "tags": [
      "sales"
    ],
    "draft": false,
    "archived": false,
    "author": "Ada Lovelace",
    "updatedAt": "2026-12-19T11:20:01.000Z",
    "url": "https://redash.example.com/dashboards/3-sales-overview",
    "widgets": [
      {
        "id": 31,
        "type": "visualization",
        "visualization": {
          "id": 21,
          "type": "TABLE",
          "name": "Table"
        },
        "query": {
          "id": 12,
          "name": "Revenue by region"
        },
        "position": {
          "col": 0,
          "row": 0,
          "width": 6,
          "height": 8
        }
      },
      {
        "id": 32,
        "type": "visualization",
        "visualization": {
          "id": 23,
          "type": "COUNTER",
          "name": "Orders today"
        },
        "query": {
          "id": 14,
          "name": "Orders today"
        },
        "position": {
          "col": 6,
          "row": 0,
          "width": 6,
          "height": 8
        }
      },
      {
        "id": 33,
        "type": "text",
        "text": "Numbers refresh daily at 07:30 UTC.",
        "position": {
          "col": 0,
          "row": 8,
          "width": 12,
          "height": 3
        }
      }
    ]
  },
  "addedWidgets": [
    31,
    32,
    33
  ],
  "removedWidgets": []
}
```

Request 2:

```json
{
  "dashboard": 3,
  "removeWidgets": [
    33
  ],
  "addWidgets": [
    {
      "visualizationId": 22,
      "width": "full",
      "height": 10
    }
  ]
}
```

Response:

```json
{
  "action": "updated",
  "dashboard": {
    "id": 3,
    "slug": "sales-overview",
    "name": "Sales overview",
    "tags": [
      "sales"
    ],
    "draft": false,
    "archived": false,
    "author": "Ada Lovelace",
    "updatedAt": "2026-12-19T11:30:00.000Z",
    "url": "https://redash.example.com/dashboards/3-sales-overview",
    "widgets": [
      {
        "id": 31,
        "type": "visualization",
        "visualization": {
          "id": 22,
          "type": "CHART",
          "name": "Revenue chart"
        },
        "query": {
          "id": 12,
          "name": "Revenue by region"
        },
        "position": {
          "col": 0,
          "row": 0,
          "width": 6,
          "height": 8
        }
      },
      {
        "id": 32,
        "type": "visualization",
        "visualization": {
          "id": 23,
          "type": "COUNTER",
          "name": "Orders today"
        },
        "query": {
          "id": 14,
          "name": "Orders today"
        },
        "position": {
          "col": 6,
          "row": 0,
          "width": 6,
          "height": 8
        }
      },
      {
        "id": 34,
        "type": "visualization",
        "visualization": {
          "id": 22,
          "type": "CHART",
          "name": "Revenue chart"
        },
        "query": {
          "id": 12,
          "name": "Revenue by region"
        },
        "position": {
          "col": 0,
          "row": 8,
          "width": 12,
          "height": 10
        }
      }
    ]
  },
  "addedWidgets": [
    34
  ],
  "removedWidgets": [
    33
  ]
}
```

Request 3:

```json
{
  "dashboard": 3,
  "name": "Sales (all regions)"
}
```

Response:

```json
{
  "action": "updated",
  "dashboard": {
    "id": 3,
    "slug": "sales-all-regions",
    "name": "Sales (all regions)",
    "tags": [
      "sales"
    ],
    "draft": false,
    "archived": false,
    "author": "Ada Lovelace",
    "updatedAt": "2026-12-19T11:32:00.000Z",
    "url": "https://redash.example.com/dashboards/3-sales-all-regions",
    "widgets": [
      {
        "id": 31,
        "type": "visualization",
        "visualization": {
          "id": 22,
          "type": "CHART",
          "name": "Revenue chart"
        },
        "query": {
          "id": 12,
          "name": "Revenue by region"
        },
        "position": {
          "col": 0,
          "row": 0,
          "width": 6,
          "height": 8
        }
      },
      {
        "id": 32,
        "type": "visualization",
        "visualization": {
          "id": 23,
          "type": "COUNTER",
          "name": "Orders today"
        },
        "query": {
          "id": 14,
          "name": "Orders today"
        },
        "position": {
          "col": 6,
          "row": 0,
          "width": 6,
          "height": 8
        }
      },
      {
        "id": 33,
        "type": "text",
        "text": "Numbers refresh daily at 07:30 UTC.",
        "position": {
          "col": 0,
          "row": 8,
          "width": 12,
          "height": 3
        }
      }
    ]
  },
  "addedWidgets": [],
  "removedWidgets": []
}
```

Request 4:

```json
{
  "dashboard": 3,
  "archive": true
}
```

Response:

```json
{
  "action": "archived",
  "dashboard": {
    "id": 3,
    "slug": "sales-overview",
    "name": "Sales overview",
    "tags": [
      "sales"
    ],
    "draft": false,
    "archived": true,
    "author": "Ada Lovelace",
    "updatedAt": "2026-12-19T11:34:00.000Z",
    "url": "https://redash.example.com/dashboards/3-sales-overview",
    "widgets": [
      {
        "id": 31,
        "type": "visualization",
        "visualization": {
          "id": 22,
          "type": "CHART",
          "name": "Revenue chart"
        },
        "query": {
          "id": 12,
          "name": "Revenue by region"
        },
        "position": {
          "col": 0,
          "row": 0,
          "width": 6,
          "height": 8
        }
      },
      {
        "id": 32,
        "type": "visualization",
        "visualization": {
          "id": 23,
          "type": "COUNTER",
          "name": "Orders today"
        },
        "query": {
          "id": 14,
          "name": "Orders today"
        },
        "position": {
          "col": 6,
          "row": 0,
          "width": 6,
          "height": 8
        }
      },
      {
        "id": 33,
        "type": "text",
        "text": "Numbers refresh daily at 07:30 UTC.",
        "position": {
          "col": 0,
          "row": 8,
          "width": 12,
          "height": 3
        }
      }
    ]
  },
  "addedWidgets": [],
  "removedWidgets": []
}
```

## listDataSources

Data sources (the ids runQuery and saveQuery take) and, with dataSourceId, the tables and columns to write SQL against.

Request 1:

```json
{}
```

Response:

```json
{
  "dataSources": [
    {
      "id": 2,
      "name": "Events (BigQuery)",
      "type": "bigquery",
      "syntax": "sql",
      "paused": false,
      "viewOnly": true
    },
    {
      "id": 1,
      "name": "Shop DB",
      "type": "pg",
      "syntax": "sql",
      "paused": false,
      "viewOnly": false
    },
    {
      "id": 3,
      "name": "Legacy MySQL",
      "type": "mysql",
      "syntax": "sql",
      "paused": true,
      "pauseReason": "Migrating to Shop DB",
      "viewOnly": false
    }
  ]
}
```

Request 2:

```json
{
  "dataSourceId": 1,
  "search": "order"
}
```

Response:

```json
{
  "dataSources": [
    {
      "id": 2,
      "name": "Events (BigQuery)",
      "type": "bigquery",
      "syntax": "sql",
      "paused": false,
      "viewOnly": true
    },
    {
      "id": 1,
      "name": "Shop DB",
      "type": "pg",
      "syntax": "sql",
      "paused": false,
      "viewOnly": false
    },
    {
      "id": 3,
      "name": "Legacy MySQL",
      "type": "mysql",
      "syntax": "sql",
      "paused": true,
      "pauseReason": "Migrating to Shop DB",
      "viewOnly": false
    }
  ],
  "schema": {
    "dataSourceId": 1,
    "tableCount": 4,
    "matched": 2,
    "truncated": false,
    "tables": [
      {
        "name": "shop.order_items",
        "columns": [
          "order_id (integer)",
          "product_id (integer)",
          "quantity (integer)"
        ]
      },
      {
        "name": "shop.orders",
        "columns": [
          "amount (numeric)",
          "created_at (date)",
          "customer_id (integer)",
          "id (integer)",
          "region (text)"
        ]
      }
    ]
  }
}
```

Request 3:

```json
{
  "dataSourceId": 1,
  "refresh": true
}
```

Response:

```json
{
  "dataSources": [
    {
      "id": 2,
      "name": "Events (BigQuery)",
      "type": "bigquery",
      "syntax": "sql",
      "paused": false,
      "viewOnly": true
    },
    {
      "id": 1,
      "name": "Shop DB",
      "type": "pg",
      "syntax": "sql",
      "paused": false,
      "viewOnly": false
    },
    {
      "id": 3,
      "name": "Legacy MySQL",
      "type": "mysql",
      "syntax": "sql",
      "paused": true,
      "pauseReason": "Migrating to Shop DB",
      "viewOnly": false
    }
  ],
  "schema": {
    "dataSourceId": 1,
    "tableCount": 4,
    "matched": 4,
    "truncated": false,
    "tables": [
      {
        "name": "shop.customers",
        "columns": [
          "country (text)",
          "created_at (timestamp with time zone)",
          "email (text)",
          "id (integer)"
        ]
      },
      {
        "name": "shop.order_items",
        "columns": [
          "order_id (integer)",
          "product_id (integer)",
          "quantity (integer)"
        ]
      },
      {
        "name": "shop.orders",
        "columns": [
          "amount (numeric)",
          "created_at (date)",
          "customer_id (integer)",
          "id (integer)",
          "region (text)"
        ]
      },
      {
        "name": "shop.products",
        "columns": [
          "id (integer)",
          "name (text)",
          "price (numeric)"
        ]
      }
    ]
  }
}
```

## listAlerts

Alerts and their state: which fire now, on which query and column, and whether they are muted.

Request 1:

```json
{}
```

Response:

```json
{
  "count": 3,
  "triggered": 1,
  "alerts": [
    {
      "id": 4,
      "name": "Few orders today",
      "state": "triggered",
      "condition": "orders < 50 in the first row",
      "column": "orders",
      "op": "<",
      "value": 50,
      "selector": "first",
      "muted": false,
      "rearm": 3600,
      "lastTriggeredAt": "2026-12-19T08:00:05.000Z",
      "query": {
        "id": 14,
        "name": "Orders today"
      },
      "author": "Ada Lovelace",
      "updatedAt": "2026-12-18T10:00:00.000Z",
      "url": "https://redash.example.com/alerts/4"
    },
    {
      "id": 7,
      "name": "EU revenue drop",
      "state": "ok",
      "condition": "min(revenue) < 4000",
      "column": "revenue",
      "op": "<",
      "value": 4000,
      "selector": "min",
      "muted": false,
      "customSubject": "EU revenue under 4000",
      "query": {
        "id": 12,
        "name": "Revenue by region"
      },
      "author": "Ada Lovelace",
      "updatedAt": "2026-12-12T10:00:00.000Z",
      "url": "https://redash.example.com/alerts/7"
    },
    {
      "id": 9,
      "name": "Big spender",
      "state": "unknown",
      "condition": "max(spent) > 10000",
      "column": "spent",
      "op": ">",
      "value": 10000,
      "selector": "max",
      "muted": true,
      "query": {
        "id": 15,
        "name": "Top customers"
      },
      "author": "Ada Lovelace",
      "updatedAt": "2026-12-16T11:10:00.000Z",
      "url": "https://redash.example.com/alerts/9"
    }
  ]
}
```

Request 2:

```json
{
  "state": "triggered"
}
```

Response:

```json
{
  "count": 1,
  "triggered": 1,
  "alerts": [
    {
      "id": 4,
      "name": "Few orders today",
      "state": "triggered",
      "condition": "orders < 50 in the first row",
      "column": "orders",
      "op": "<",
      "value": 50,
      "selector": "first",
      "muted": false,
      "rearm": 3600,
      "lastTriggeredAt": "2026-12-19T08:00:05.000Z",
      "query": {
        "id": 14,
        "name": "Orders today"
      },
      "author": "Ada Lovelace",
      "updatedAt": "2026-12-18T10:00:00.000Z",
      "url": "https://redash.example.com/alerts/4"
    }
  ]
}
```

## saveAlert

Writes alerts. A new alert needs name, queryId, column, op and value; a change reads the alert and keeps every option it does not set.

Request 1:

```json
{
  "name": "Few EU orders",
  "queryId": 12,
  "column": "orders",
  "op": "<",
  "value": 100,
  "rearm": 3600
}
```

Response:

```json
{
  "action": "created",
  "alert": {
    "id": 11,
    "name": "Few EU orders",
    "state": "unknown",
    "condition": "orders < 100 in the first row",
    "column": "orders",
    "op": "<",
    "value": 100,
    "selector": "first",
    "muted": false,
    "rearm": 3600,
    "query": {
      "id": 12,
      "name": "Revenue by region"
    },
    "author": "Ada Lovelace",
    "updatedAt": "2026-12-19T11:40:00.000Z",
    "url": "https://redash.example.com/alerts/11"
  }
}
```

Request 2:

```json
{
  "alertId": 4,
  "muted": true
}
```

Response:

```json
{
  "action": "updated",
  "alert": {
    "id": 4,
    "name": "Few orders today",
    "state": "triggered",
    "condition": "orders < 50 in the first row",
    "column": "orders",
    "op": "<",
    "value": 50,
    "selector": "first",
    "muted": true,
    "rearm": 3600,
    "lastTriggeredAt": "2026-12-19T08:00:05.000Z",
    "query": {
      "id": 14,
      "name": "Orders today"
    },
    "author": "Ada Lovelace",
    "updatedAt": "2026-12-19T11:42:00.000Z",
    "url": "https://redash.example.com/alerts/4"
  }
}
```

Request 3:

```json
{
  "alertId": 7,
  "value": 3500,
  "selector": "first",
  "customSubject": "EU revenue under 3500"
}
```

Response:

```json
{
  "action": "updated",
  "alert": {
    "id": 7,
    "name": "EU revenue drop",
    "state": "ok",
    "condition": "revenue < 3500 in the first row",
    "column": "revenue",
    "op": "<",
    "value": 3500,
    "selector": "first",
    "muted": false,
    "customSubject": "EU revenue under 3500",
    "query": {
      "id": 12,
      "name": "Revenue by region"
    },
    "author": "Ada Lovelace",
    "updatedAt": "2026-12-19T11:44:00.000Z",
    "url": "https://redash.example.com/alerts/7"
  }
}
```

Request 4:

```json
{
  "alertId": 9,
  "delete": true
}
```

Response:

```json
{
  "action": "deleted",
  "alert": {
    "id": 9,
    "name": "Big spender",
    "state": "unknown",
    "condition": "max(spent) > 10000",
    "column": "spent",
    "op": ">",
    "value": 10000,
    "selector": "max",
    "muted": true,
    "query": {
      "id": 15,
      "name": "Top customers"
    },
    "author": "Ada Lovelace",
    "updatedAt": "2026-12-16T11:10:00.000Z",
    "url": "https://redash.example.com/alerts/9"
  }
}
```
