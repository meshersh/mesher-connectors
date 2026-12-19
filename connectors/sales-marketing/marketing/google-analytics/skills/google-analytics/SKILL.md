---
name: google-analytics
description: "How to use the google-analytics connector: find your GA4 accounts and properties (by name too), read a property's setup (streams and measurement ids, key events, custom dimensions and metrics, retention, Google Ads links), run reports and realtime reports, pick dimensions and metrics that go together, create a property with a web stream, change settings and data retention, mark key events and manage custom definitions, with worked request/response examples for listProperties, getProperty, runReport, runRealtimeReport, listFields, createProperty, updateProperty, manageKeyEvents and manageCustomDefinitions. Use before working on Google Analytics through mesher, or when chaining its results in a workflow."
---

# Google Analytics (GA4)

| You want | Call | Read from the answer |
|---|---|---|
| The properties you can reach | `listProperties` | `accounts[].properties[].propertyId` |
| A property's setup: streams, measurement ids, key events, custom definitions, retention | `getProperty` | `dataStreams`, `keyEvents`, `customDimensions[].apiName` |
| Users, sessions, revenue… by date, channel, page, country… | `runReport` | `rows[]`, `totals`, `nextOffset` |
| Who is on the site right now | `runRealtimeReport` | `rows[]` |
| The names of dimensions and metrics, and which go together | `listFields` | `dimensions[].apiName`, `metrics[].apiName`, `compatible` |
| A new property for a site, with its measurement id | `createProperty` | `propertyId`, `dataStream.measurementId` |
| To rename, change time zone or currency, keep data longer, add a site | `updateProperty` | `property`, `dataRetention`, `dataStream` |
| To count an event as a conversion, or stop | `manageKeyEvents` | `results[]`, `failed` |
| To report on an event parameter or user property | `manageCustomDefinitions`, then `runReport` with its `apiName` | `results[].definition.apiName` |

- **Properties.** Every tool but `listProperties` works on one property:
  `property` takes its id (`123456789` or `properties/123456789`) or its
  display name (`"Acme Shop"`, case ignored; a part of the name works when
  only one property matches). Without it the `property` input is used, and
  without that a user with a single property gets it. When a name matches
  several, the error lists them as `id (name, account …)`: pass the id.
  Universal Analytics (UA-) properties are gone: only GA4 is reachable.
- **Reports.** Dimensions and metrics take API names (`sessionDefaultChannelGroup`,
  not "Default channel group"): find them with `listFields` `search`. Common
  ones: dimensions `date`, `yearMonth`, `country`, `city`, `deviceCategory`,
  `sessionSource`, `sessionMedium`, `sessionDefaultChannelGroup`,
  `sessionCampaignName`, `landingPage`, `pagePath`, `pageTitle`,
  `eventName`, `itemName`; metrics `activeUsers`, `newUsers`, `totalUsers`,
  `sessions`, `engagedSessions`, `engagementRate`, `bounceRate`,
  `averageSessionDuration`, `screenPageViews`, `eventCount`, `keyEvents`,
  `sessionKeyEventRate`, `purchaseRevenue`, `totalRevenue`, `transactions`,
  `itemsPurchased`. Custom definitions report as `customEvent:<param>`,
  `customUser:<param>`, `customItem:<param>` (`getProperty` gives each
  `apiName`). Dates are `YYYY-MM-DD`, `today`, `yesterday` or `NdaysAgo`, in
  the property's time zone; the default is `28daysAgo` to `yesterday`.
  `dateRanges` compares up to 4 ranges: rows get a `dateRange` column with
  each range's name. A report gives at most 9 dimensions and 10 metrics.
- **Rows.** Each row is an object: dimension values as text (`date` as
  `20261130`), metrics as numbers (`metricTypes` says which are money,
  seconds or rates: `engagementRate` 0.61 is 61 %). `rowCount` is every
  matching row; when it is above what came back, `nextOffset` is the
  `offset` of the next page. `limit` is 1000 by default. With `totals`,
  `totals` has one row per date range, its dimensions `RESERVED_TOTAL`.
  Rows whose metrics are all 0 are left out unless `keepEmptyRows`.
  `subjectToThresholding: true` means Google withheld small rows for
  privacy (demographics, user-id reports).
- **Filters.** `filters` is the shorthand: `{"country": "France"}` keeps an
  exact value, `{"deviceCategory": ["mobile", "tablet"]}` a list. Anything
  else (contains, begins with, regex, numbers, OR, NOT) goes in
  `dimensionFilter` as the API's FilterExpression; both are joined with AND.
  `metricFilter` filters on metric values after aggregation. `orderBy` takes
  names, `-` first for descending: a metric of the report sorts by value,
  another name sorts by that dimension.
- **Realtime.** `runRealtimeReport` covers the last 30 minutes (60 on
  Analytics 360) and takes only realtime fields: dimensions such as
  `country`, `city`, `deviceCategory`, `platform`, `unifiedScreenName`,
  `eventName`, `minutesAgo`, `streamName`; metrics `activeUsers`,
  `eventCount`, `screenPageViews`, `keyEvents`. It has no dates, paging or
  thresholds.
- **Compatibility.** Some fields cannot go together (item-scoped with
  session-scoped). Pass a report's `dimensions` and `metrics` to
  `listFields` to see which other fields it can take (`compatible`), and
  `compatibleOnly: true` for only those.
- **Setup.** Writes need the Editor role on the property (`canEdit` in
  `listProperties`). `createProperty` with `websiteUrl` answers the web
  stream's `measurementId` (G-…) to put in the site's Google tag. A
  standard property keeps event data for `TWO_MONTHS` unless set to
  `FOURTEEN_MONTHS`: `updateProperty` changes it (a shorter retention
  deletes older data: confirm with the user). Changing the time zone or
  currency applies from now on.
- **Key events** are the events GA4 counts as conversions (`keyEvents`
  metric). `add` marks events by name (it may not have happened yet);
  `remove` unmarks them, which stops counting from now on, past reports
  keep them. A key event with `deletable: false` (a default one such as
  `purchase`) cannot be removed.
- **Custom definitions** make an event parameter, user property or item
  parameter reportable, from the moment they are created (never
  backfilled). A property holds a limited number of each (more on
  Analytics 360); `archive` frees a slot and cannot be undone: confirm
  with the user. Update and archive find a
  definition by `parameterName` or `apiName` (`customUser:plan`) when the
  same parameter has several scopes.
- **Errors.** A refusal quotes Google: `Google Analytics answered 403: User does not have sufficient permissions for this property.`
  or `Google Analytics answered 400: Field sessions is not a valid dimension.`
  `429` means the property's quota (200,000 tokens a day, 40,000 an hour,
  10 concurrent requests on a standard property) ran out: wait, or ask for
  fewer rows. `manageKeyEvents` and `manageCustomDefinitions` make each
  change on its own and report its `error`; `failed` counts them.

## listProperties

Request: the properties whose name contains shop.

```json
{
  "search": "shop"
}
```

Response:

```json
{
  "accounts": [
    {
      "accountId": "1000",
      "displayName": "Acme",
      "properties": [
        {
          "propertyId": "123456789",
          "displayName": "Acme Shop",
          "propertyType": "PROPERTY_TYPE_ORDINARY",
          "parent": "accounts/1000",
          "canEdit": true
        },
        {
          "propertyId": "987654321",
          "displayName": "Acme Shop (staging)",
          "propertyType": "PROPERTY_TYPE_ORDINARY",
          "parent": "accounts/1000",
          "canEdit": false
        }
      ]
    }
  ]
}
```

## getProperty

Request: everything about the property named Acme Shop.

```json
{
  "property": "Acme Shop"
}
```

Response:

```json
{
  "propertyId": "123456789",
  "displayName": "Acme Shop",
  "timeZone": "Europe/Paris",
  "currencyCode": "EUR",
  "industryCategory": "SHOPPING",
  "serviceLevel": "GOOGLE_ANALYTICS_STANDARD",
  "propertyType": "PROPERTY_TYPE_ORDINARY",
  "parent": "accounts/1000",
  "createTime": "2024-03-04T09:12:44.512Z",
  "updateTime": "2026-10-01T08:00:00Z",
  "accountId": "1000",
  "dataStreams": [
    {
      "streamId": "4567",
      "type": "WEB_DATA_STREAM",
      "displayName": "www.acme.example",
      "measurementId": "G-1A2BCD345E",
      "defaultUri": "https://www.acme.example",
      "createTime": "2024-03-04T09:13:02Z"
    }
  ],
  "keyEvents": [
    {
      "eventName": "purchase",
      "countingMethod": "ONCE_PER_EVENT",
      "custom": false,
      "deletable": false,
      "createTime": "2024-03-04T09:12:45Z"
    },
    {
      "eventName": "sign_up",
      "countingMethod": "ONCE_PER_SESSION",
      "defaultValue": 5,
      "currencyCode": "EUR",
      "custom": true,
      "deletable": true,
      "createTime": "2025-01-10T10:00:00Z"
    }
  ],
  "customDimensions": [
    {
      "parameterName": "plan",
      "displayName": "Plan",
      "scope": "USER",
      "description": "Subscription plan",
      "apiName": "customUser:plan",
      "id": "3001"
    }
  ],
  "customMetrics": [
    {
      "parameterName": "points",
      "displayName": "Points",
      "scope": "EVENT",
      "measurementUnit": "STANDARD",
      "apiName": "customEvent:points",
      "id": "3002"
    }
  ],
  "dataRetention": {
    "eventDataRetention": "FOURTEEN_MONTHS",
    "userDataRetention": "FOURTEEN_MONTHS",
    "resetUserDataOnNewActivity": true
  },
  "googleAdsLinks": [
    {
      "customerId": "1234567890",
      "adsPersonalizationEnabled": true,
      "canManageClients": false,
      "createTime": "2025-02-01T12:00:00Z"
    }
  ]
}
```

## runReport

Request: November's sessions, users, key events and revenue by channel, top 3, with totals.

```json
{
  "property": "Acme Shop",
  "dimensions": [
    "sessionDefaultChannelGroup"
  ],
  "metrics": [
    "sessions",
    "activeUsers",
    "keyEvents",
    "totalRevenue"
  ],
  "startDate": "2026-11-01",
  "endDate": "2026-11-30",
  "orderBy": [
    "-sessions"
  ],
  "limit": 3,
  "totals": true
}
```

Response:

```json
{
  "propertyId": "123456789",
  "rowCount": 7,
  "nextOffset": 3,
  "metricTypes": {
    "sessions": "TYPE_INTEGER",
    "activeUsers": "TYPE_INTEGER",
    "keyEvents": "TYPE_FLOAT",
    "totalRevenue": "TYPE_CURRENCY"
  },
  "rows": [
    {
      "sessionDefaultChannelGroup": "Organic Search",
      "sessions": 18234,
      "activeUsers": 14102,
      "keyEvents": 512.0,
      "totalRevenue": 23110.4
    },
    {
      "sessionDefaultChannelGroup": "Direct",
      "sessions": 9120,
      "activeUsers": 7311,
      "keyEvents": 301.0,
      "totalRevenue": 15820.0
    },
    {
      "sessionDefaultChannelGroup": "Paid Search",
      "sessions": 4410,
      "activeUsers": 3890,
      "keyEvents": 188.0,
      "totalRevenue": 9312.75
    }
  ],
  "totals": [
    {
      "sessionDefaultChannelGroup": "RESERVED_TOTAL",
      "sessions": 36650,
      "activeUsers": 28140,
      "keyEvents": 1102.0,
      "totalRevenue": 54020.15
    }
  ],
  "currencyCode": "EUR",
  "timeZone": "Europe/Paris"
}
```

## runRealtimeReport

Request: active users by country in the last 30 minutes.

```json
{
  "property": "Acme Shop",
  "dimensions": [
    "country"
  ],
  "metrics": [
    "activeUsers"
  ],
  "orderBy": [
    "-activeUsers"
  ],
  "limit": 3
}
```

Response:

```json
{
  "propertyId": "123456789",
  "rowCount": 12,
  "metricTypes": {
    "activeUsers": "TYPE_INTEGER"
  },
  "rows": [
    {
      "country": "France",
      "activeUsers": 41
    },
    {
      "country": "Belgium",
      "activeUsers": 9
    },
    {
      "country": "Germany",
      "activeUsers": 6
    }
  ]
}
```

## listFields

Request: the property's revenue metrics.

```json
{
  "property": "Acme Shop",
  "search": "revenue",
  "kind": "metrics"
}
```

Response:

```json
{
  "propertyId": "123456789",
  "dimensions": [],
  "metrics": [
    {
      "apiName": "totalRevenue",
      "uiName": "Total revenue",
      "category": "Revenue",
      "type": "TYPE_CURRENCY"
    },
    {
      "apiName": "purchaseRevenue",
      "uiName": "Purchase revenue",
      "category": "Ecommerce",
      "type": "TYPE_CURRENCY"
    },
    {
      "apiName": "averagePurchaseRevenue",
      "uiName": "Average purchase revenue",
      "category": "Ecommerce",
      "type": "TYPE_CURRENCY",
      "expression": "purchaseRevenue/totalPurchasers"
    }
  ]
}
```

Request: the item metrics a page report with sessions can still take.

```json
{
  "property": "Acme Shop",
  "dimensions": [
    "pagePath"
  ],
  "metrics": [
    "sessions"
  ],
  "search": "item",
  "compatibleOnly": true
}
```

Response:

```json
{
  "propertyId": "123456789",
  "dimensions": [],
  "metrics": [
    {
      "apiName": "itemsViewed",
      "uiName": "Items viewed",
      "category": "Ecommerce",
      "type": "TYPE_INTEGER",
      "compatible": true
    }
  ]
}
```

## createProperty

Request: a property for the blog, with its web stream.

```json
{
  "account": "Acme",
  "displayName": "Acme Blog",
  "timeZone": "Europe/Paris",
  "currencyCode": "EUR",
  "industryCategory": "SHOPPING",
  "websiteUrl": "https://blog.acme.example"
}
```

Response:

```json
{
  "propertyId": "555000111",
  "displayName": "Acme Blog",
  "timeZone": "Europe/Paris",
  "currencyCode": "EUR",
  "industryCategory": "SHOPPING",
  "serviceLevel": "GOOGLE_ANALYTICS_STANDARD",
  "propertyType": "PROPERTY_TYPE_ORDINARY",
  "parent": "accounts/1000",
  "createTime": "2026-12-19T06:00:00Z",
  "updateTime": "2026-12-19T06:00:00Z",
  "accountId": "1000",
  "dataStream": {
    "streamId": "7788",
    "type": "WEB_DATA_STREAM",
    "displayName": "blog.acme.example",
    "measurementId": "G-9Z8YXW765V",
    "defaultUri": "https://blog.acme.example",
    "createTime": "2026-12-19T06:00:01Z"
  }
}
```

## updateProperty

Request: keep data 14 months and add the shop's site as a stream.

```json
{
  "property": "Acme Shop",
  "eventDataRetention": "FOURTEEN_MONTHS",
  "userDataRetention": "FOURTEEN_MONTHS",
  "addWebStream": {
    "url": "https://shop.acme.example",
    "name": "Shop"
  }
}
```

Response:

```json
{
  "propertyId": "123456789",
  "dataRetention": {
    "eventDataRetention": "FOURTEEN_MONTHS",
    "userDataRetention": "FOURTEEN_MONTHS",
    "resetUserDataOnNewActivity": true
  },
  "dataStream": {
    "streamId": "4590",
    "type": "WEB_DATA_STREAM",
    "displayName": "Shop",
    "measurementId": "G-5K4J3H2G1F",
    "defaultUri": "https://shop.acme.example",
    "createTime": "2026-12-19T06:05:00Z"
  }
}
```

## manageKeyEvents

Request: count leads once per session at 20 EUR, stop counting sign_up and newsletter.

```json
{
  "property": "Acme Shop",
  "add": [
    {
      "eventName": "generate_lead",
      "countingMethod": "ONCE_PER_SESSION",
      "defaultValue": 20,
      "currencyCode": "EUR"
    }
  ],
  "remove": [
    "sign_up",
    "newsletter"
  ]
}
```

Response:

```json
{
  "propertyId": "123456789",
  "results": [
    {
      "action": "add",
      "eventName": "generate_lead",
      "keyEvent": {
        "eventName": "generate_lead",
        "countingMethod": "ONCE_PER_SESSION",
        "defaultValue": 20,
        "currencyCode": "EUR",
        "custom": true,
        "deletable": true,
        "createTime": "2026-12-19T06:10:00Z"
      }
    },
    {
      "action": "remove",
      "eventName": "sign_up"
    },
    {
      "action": "remove",
      "eventName": "newsletter",
      "error": "newsletter is not a key event"
    }
  ],
  "failed": 1
}
```

## manageCustomDefinitions

Request: an author dimension, a discount money metric, and archive the plan user dimension.

```json
{
  "property": "Acme Shop",
  "dimensions": {
    "create": [
      {
        "parameterName": "author",
        "displayName": "Author",
        "scope": "EVENT",
        "description": "Blog post author"
      }
    ],
    "archive": [
      "customUser:plan"
    ]
  },
  "metrics": {
    "create": [
      {
        "parameterName": "discount",
        "displayName": "Discount",
        "measurementUnit": "CURRENCY",
        "restrictedMetricType": [
          "REVENUE_DATA"
        ]
      }
    ]
  }
}
```

Response:

```json
{
  "propertyId": "123456789",
  "results": [
    {
      "action": "create",
      "kind": "custom dimension",
      "name": "author",
      "definition": {
        "parameterName": "author",
        "displayName": "Author",
        "scope": "EVENT",
        "description": "Blog post author",
        "apiName": "customEvent:author",
        "id": "3010"
      }
    },
    {
      "action": "create",
      "kind": "custom metric",
      "name": "discount",
      "definition": {
        "parameterName": "discount",
        "displayName": "Discount",
        "scope": "EVENT",
        "measurementUnit": "CURRENCY",
        "restrictedMetricType": [
          "REVENUE_DATA"
        ],
        "apiName": "customEvent:discount",
        "id": "3011"
      }
    },
    {
      "action": "archive",
      "kind": "custom dimension",
      "name": "customUser:plan"
    }
  ],
  "failed": 0
}
```
