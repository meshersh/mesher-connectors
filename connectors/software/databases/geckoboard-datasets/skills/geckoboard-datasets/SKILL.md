---
name: geckoboard-datasets
description: "How to use the geckoboard-datasets connector (Geckoboard Datasets API): push data to Geckoboard dashboards by adding, upserting or replacing a dataset's rows (the dataset created from its fields when needed, rows checked before sending, more than 500 rows split into several requests), clear a dataset, define or redefine a dataset's fields and unique key, delete a dataset and check the API key, with worked request/response examples for pushRows, defineDataset, deleteDataset, checkKey. Use before sending data to a Geckoboard dashboard through mesher, or when chaining its results in a workflow."
---

# Geckoboard Datasets

| You want | Call | Read from the answer |
|---|---|---|
| To put a table of numbers on a dashboard (new dataset) | `pushRows` with `fields`, `mode: "replace"` and the `rows` | `rowsSent`, `defined` |
| To add today's figures and keep the history | `pushRows` with `mode: "append"` (and `deleteBy` a date field) | `rowsSent` |
| To update rows that changed (upsert) | `pushRows` with `mode: "append"`, on a dataset whose `uniqueBy` names the key fields | `rowsSent` |
| To swap every row for a fresh export | `pushRows` with `mode: "replace"` (more than 500 rows are fine, up to 5000) | `rowsSent`, `requests` |
| To empty a dataset but keep it | `pushRows` with `mode: "replace"` and `rows: []` | `rowsSent: 0` |
| To create a dataset before any data, or see that its fields match | `defineDataset` | `fields`, `uniqueBy` |
| To change a dataset's fields | `defineDataset` with the new `fields` and `recreate: true` (its rows are deleted) | `recreated` |
| To remove a dataset | `deleteDataset` | `deleted` |
| To know whether the key works | `checkKey` | `valid`, `reason` |

- **Sign-in.** mesher sends HTTP Basic with the API key as username and an empty password to
  `https://api.geckoboard.com`. The key is under your initials (top right) > Account > API Key.
  A refused key answers `401` (`checkKey` answers `valid: false` with the reason).
- **Write-only API.** Geckoboard cannot list datasets or read rows back. Keep the dataset ids
  and fields you use; widgets are built from a dataset in Geckoboard's dashboard editor.
  The read-only `geckoboard` remote server reads metrics instead.
- **Dataset ids** are at least 3 lowercase letters, digits, dots, hyphens or underscores,
  starting and ending with a letter or digit: `sales.by_day`. Field keys: use lowercase
  letters, digits and underscores (`first_reply`); `name` is what dashboards show.
- **Field types and values.** `date` `"2026-12-20"`; `datetime` ISO 8601 `"2026-12-20T09:30:00Z"`
  (needed for a "today" filter); `number`; `percentage` `0.35` for 35%; `money` an integer in
  the currency's smallest unit (`1000` is $10.00) with `currencyCode` on the field; `duration` a
  number of the field's `timeUnit` (`milliseconds`, `seconds`, `minutes`, `hours`); `string` up
  to 256 characters. A row may leave a field out or null only when the field is `optional`.
  With `fields`, `pushRows` refuses bad rows (wrong type, unknown key, missing value) before
  sending anything, naming each by row number from 0.
- **Append or replace.** `append` adds rows; with `uniqueBy` (string, date or datetime fields)
  a row with the same key values replaces the old one, so sending a day again corrects it.
  `replace` deletes every row first. Geckoboard recommends append with `uniqueBy` and
  `deleteBy` for anything sent often. Pick `deleteBy` (a date or datetime field) so the oldest
  days go first when the dataset passes 5000 rows; by default the oldest added go.
- **Limits.** 60 requests a minute per key (`requests` in the answer counts them; a `429` says
  how many seconds to wait), 500 rows a request (`pushRows` splits, so 1200 rows are 3
  requests), 5000 rows and 80 fields a dataset, 200 datasets an account. Widgets refresh at
  most every 10 seconds: do not push more often.
- **Partial pushes.** If Geckoboard refuses a later request of a split push, the error says
  which rows were already sent: resend only the rest (with `mode: "append"`), never all of
  them, unless the dataset has a `uniqueBy` that makes resending harmless.
- **Confirm first.** `replace`, `recreate` and `deleteDataset` delete rows with no undo.

## pushRows

Adds rows to a Geckoboard dataset (upserting by its unique key) or replaces all its rows, creating it from fields first when given; up to 5000 rows, checked before sending. Appends add rows (rows with the same `uniqueBy` values are updated); `replace` swaps every row for these, and `replace` with `rows: []` clears the dataset. With `fields`, the dataset is found or created first and every row is checked against them before anything is sent. More than 500 rows go in several requests (a replace sends the first 500, then appends the rest).

Request (1):

```json
{
  "dataset": "sales.by_day",
  "mode": "append",
  "fields": {
    "day": {
      "type": "date",
      "name": "Day"
    },
    "region": {
      "type": "string",
      "name": "Region"
    },
    "revenue": {
      "type": "money",
      "name": "Revenue",
      "currencyCode": "USD"
    },
    "orders": {
      "type": "number",
      "name": "Orders"
    }
  },
  "uniqueBy": [
    "day",
    "region"
  ],
  "deleteBy": "day",
  "rows": [
    {
      "day": "2026-12-19",
      "region": "EMEA",
      "revenue": 1284050,
      "orders": 312
    },
    {
      "day": "2026-12-19",
      "region": "Americas",
      "revenue": 2210375,
      "orders": 540
    },
    {
      "day": "2026-12-20",
      "region": "EMEA",
      "revenue": 402200,
      "orders": 97
    }
  ]
}
```

Response (1):

```json
{
  "dataset": "sales.by_day",
  "mode": "append",
  "rowsSent": 3,
  "requests": 2,
  "defined": true
}
```

Request (2):

```json
{
  "dataset": "support.tickets_by_agent",
  "mode": "replace",
  "rows": [
    {
      "agent": "Priya Shah",
      "solved": 48,
      "csat": 0.94,
      "updated_at": "2026-12-20T09:30:00Z"
    },
    {
      "agent": "Tom Becker",
      "solved": 37,
      "csat": 0.89,
      "updated_at": "2026-12-20T09:30:00Z"
    }
  ]
}
```

Response (2):

```json
{
  "dataset": "support.tickets_by_agent",
  "mode": "replace",
  "rowsSent": 2,
  "requests": 1,
  "defined": false
}
```

Request (3):

```json
{
  "dataset": "support.tickets_by_agent",
  "mode": "replace",
  "rows": []
}
```

Response (3):

```json
{
  "dataset": "support.tickets_by_agent",
  "mode": "replace",
  "rowsSent": 0,
  "requests": 1,
  "defined": false
}
```

## defineDataset

Finds or creates a Geckoboard dataset with these fields and unique key; with recreate, replaces one that has other fields (deleting its rows). Run it to set a dataset up before pushing, or call `pushRows` with `fields`, which does the same first. A dataset that already has these fields is left as it is. When it exists with other fields Geckoboard refuses (409): `recreate: true` then deletes it, rows included, and creates it with the new fields; confirm that with the user first.

Request (1):

```json
{
  "dataset": "sales.by_day",
  "fields": {
    "day": {
      "type": "date",
      "name": "Day"
    },
    "region": {
      "type": "string",
      "name": "Region"
    },
    "revenue": {
      "type": "money",
      "name": "Revenue",
      "currencyCode": "USD"
    },
    "orders": {
      "type": "number",
      "name": "Orders"
    }
  },
  "uniqueBy": [
    "day",
    "region"
  ]
}
```

Response (1):

```json
{
  "dataset": "sales.by_day",
  "fields": {
    "day": {
      "type": "date",
      "name": "Day",
      "optional": false
    },
    "region": {
      "type": "string",
      "name": "Region",
      "optional": false
    },
    "revenue": {
      "type": "money",
      "name": "Revenue",
      "optional": false,
      "currencyCode": "USD"
    },
    "orders": {
      "type": "number",
      "name": "Orders",
      "optional": false
    }
  },
  "uniqueBy": [
    "day",
    "region"
  ],
  "recreated": false
}
```

Request (2):

```json
{
  "dataset": "support.response_times",
  "fields": {
    "week": {
      "type": "date",
      "name": "Week"
    },
    "agent": {
      "type": "string",
      "name": "Agent"
    },
    "first_reply": {
      "type": "duration",
      "name": "First reply",
      "timeUnit": "minutes"
    },
    "csat": {
      "type": "percentage",
      "name": "CSAT"
    },
    "checked_at": {
      "type": "datetime",
      "name": "Checked at",
      "optional": true
    }
  },
  "recreate": true
}
```

Response (2):

```json
{
  "dataset": "support.response_times",
  "fields": {
    "week": {
      "type": "date",
      "name": "Week",
      "optional": false
    },
    "agent": {
      "type": "string",
      "name": "Agent",
      "optional": false
    },
    "first_reply": {
      "type": "duration",
      "name": "First reply",
      "optional": false,
      "timeUnit": "minutes"
    },
    "csat": {
      "type": "percentage",
      "name": "CSAT",
      "optional": false
    },
    "checked_at": {
      "type": "datetime",
      "name": "Checked at",
      "optional": true
    }
  },
  "uniqueBy": [],
  "recreated": true
}
```

## deleteDataset

Deletes a Geckoboard dataset and all its rows; widgets built on it stop updating. There is no undo: confirm with the user first. To empty a dataset but keep it, call `pushRows` with `mode: "replace"` and `rows: []` instead.

Request (1):

```json
{
  "dataset": "support.response_times"
}
```

Response (1):

```json
{
  "dataset": "support.response_times",
  "deleted": true
}
```

## checkKey

Checks that Geckoboard takes the stored API key: valid, or the reason it refused. The second example is what a key Geckoboard refuses answers.

Request (1):

```json
{}
```

Response (1):

```json
{
  "valid": true
}
```

Request (2):

```json
{}
```

Response (2):

```json
{
  "valid": false,
  "reason": "Geckoboard answered 401: The API key you provided is invalid. You need to provide your API key as the username in a Basic Auth request. You do not need to specify a password. Visit https://developer.geckoboard.com/api-reference/curl/#authentication for more details. The API key was refused: copy it from Geckoboard (your initials at the top right, then Account, then API Key; https://developer.geckoboard.com/), then run mesher geckoboard-datasets tools auth logout and auth login again"
}
```
