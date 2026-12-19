---
name: matomo
description: "How to use the matomo connector: find a site, compare a period's visits, conversions and revenue with the period before, pull any report (pages, channels, campaigns, countries, devices, events, products, custom reports and dimensions) with segments, read the visitor log and real-time counters, see goals and ecommerce orders, and manage goals, segments, sites (with tracking code) and annotations, with worked request/response examples for listSites, getOverview, getReport, listReports, getVisitorLog, getGoals, manageGoals, manageSegments, manageSites and manageAnnotations. Use before working on Matomo through mesher, or when chaining its results in a workflow."
---

# Matomo

| You want | Call | Read from the answer |
|---|---|---|
| The sites your token sees, and their ids | `listSites` | `sites[].siteId`, `ecommerce`, `currency` |
| How a period went: visits, pageviews, bounce rate, conversions, revenue, orders, against the period before | `getOverview` | `current`, `previous`, `change` |
| Top pages, entry or exit pages, downloads, outlinks, site search | `getReport` with `pages`, `entryPages`, `exitPages`, `downloads`, `outlinks`, `siteSearchKeywords` | `rows[]` |
| Where visits come from: channels, websites, search engines, campaigns, social networks | `getReport` with `channels`, `referrers`, `websites`, `searchEngines`, `campaigns`, `socials` | `rows[]`, `rows[].segment` |
| Countries, cities, devices, browsers, languages, hours, new vs returning | `getReport` with `countries`, `cities`, `deviceTypes`, `browsers`, `languages`, `visitsByHour`, `newVsReturning` | `rows[]` |
| Events (clicks, video plays, form steps) | `getReport` with `eventCategories`, `eventActions`, `eventNames` | `rows[].nb_events` |
| Product sales, or what is left in abandoned carts | `getReport` with `products`, `productSkus`, `productCategories`, `abandonedCartProducts` | `rows[].revenue`, `quantity`, `orders` |
| A day-by-day (or week, month) series | `getReport` with `visitsSummary` (or any report), period `day`, date `last30` | `rows[].period` |
| A custom report, a custom dimension, a goal's own report, anything else | `listReports`, then `getReport` with its `report` and `parameters` | `reports[].report`, `parameters` |
| Who is on the site now, and what the latest visitors did | `getVisitorLog` | `realtime`, `visits[].actionDetails` |
| One visitor's whole history | `getVisitorLog` with `visitorId` | `profile` |
| Goals and their conversions, the shop's orders and abandoned carts | `getGoals` | `goals[]`, `ecommerce` |
| To track a new conversion, or change or remove one | `manageGoals` | `goal.goalId` |
| To save a visitor filter for reports | `manageSegments` | `segment.definition` |
| A new site with its tracking code, or to change a site's URLs, exclusions, currency | `manageSites` | `siteId`, `trackingCode` |
| To mark a launch, campaign or outage on the graphs | `manageAnnotations` | `annotation.annotationId` |

- **Sites.** Every tool but `listSites` works on one site, `siteId` (Matomo's
  idSite). Without it the `site` input is used, and without that a token
  that sees a single site gets it; otherwise the error lists `id (name)`
  choices. `ecommerce: true` marks a shop (orders, products, carts).
- **Dates.** `period` is `day` (default), `week`, `month`, `year` or
  `range`; `date` is `YYYY-MM-DD`, `today` or `yesterday` (default), in the
  site's time zone. A week, month or year is the one holding the date. For
  one total over several days use period `range` with `last30`,
  `previous7` (the 7 days before today) or `2026-11-01,2026-11-30`.
  `getReport` also takes a series: period `day` (or `week`, `month`) with
  date `last30` or `2026-11-01,2026-11-30` gives each period's rows, each
  tagged with its `period`. `getOverview` and `getGoals` take one period:
  `getOverview` answers with explicit dates (`date`, `previousDate`) and
  compares with the period just before (the previous day, week, month or
  year, or as many days before a range).
- **Rows and numbers.** A report row has `label` and Matomo's metric
  names (`nb_visits`, `nb_hits` (pageviews), `nb_uniq_visitors`,
  `nb_actions`, `bounce_rate`, `avg_time_on_site`, `nb_conversions`,
  `revenue`, `nb_events`, `quantity`, `orders`…); `columns` names each and
  `metricTypes` says which are money, durations in seconds, or percents.
  Rates come as fractions: `bounce_rate` 0.66 is 66 %. Unique visitors are
  only counted for days unless the instance enables them for other
  periods. `limit` is 100 by default; `nextOffset` is the next page's
  `offset`. Sort with `sortBy` (a metric) and `sortOrder`; `search` keeps
  rows whose label matches a regular expression. Nested reports (page URLs
  by folder, events by category then action) give the top level: `flat:
  true` lists every row, or open one row with `parameters.idSubtable` set
  to its `idSubtable`. `totals` are the report's totals (with per-goal
  figures under `goals`).
- **Segments.** `segment` filters any report, the overview, goals or the
  visitor log: `dimension==value`, joined with `;` (AND) or `,` (OR);
  operators `==`, `!=`, `<=`, `>=`, `<`, `>`, `=@` (contains), `!@`, `=^`
  (starts with), `=$` (ends with). Common dimensions: `deviceType`,
  `countryCode`, `referrerType` (direct, search, website, campaign,
  social), `referrerName`, `pageUrl`, `pageTitle`, `eventCategory`,
  `eventAction`, `visitConverted`, `visitEcommerceStatus` (ordered,
  abandonedCart), `visitorType` (new, returning), `userId`. A report row's
  `segment` drills into that row. A segment not pre-processed is computed
  on the fly when the instance allows it (browser archiving), else Matomo
  refuses: store it with `manageSegments` and `autoArchive: true`.
- **Custom reports and dimensions.** `listReports` shows each with its
  `parameters` (`idCustomReport`, `idDimension`, `idGoal`): pass them as
  `getReport`'s `parameters`. Custom reports need the Custom Reports
  plugin (included on Matomo Cloud).
- **Visitor log.** `getVisitorLog` gives the latest visits (20 by default,
  at most 100) with each action (pages, events, site searches, goals,
  ecommerce orders with items) and the real-time counters over the last
  30 minutes (`realtimeMinutes`, 0 for none). Filter with `segment` (such
  as `visitEcommerceStatus==ordered`), a day (`period` and `date`) or
  `minTimestamp`. A visit's `visitorId` opens that visitor's profile.
  The visitor log may be off on the instance (privacy settings): Matomo
  then refuses.
- **Changes.** `manageGoals`, `manageSegments` and `manageSites` updates
  keep every field they are not given (the tool reads the record first,
  since Matomo's own update clears what is left out). Lists given to
  `manageSites` update (`urls`, `excludedIps`…) replace the list. Deleting
  a goal or segment cannot be undone: confirm with the user. Writes need
  write or admin access to the site; creating a site, sharing a segment
  with all users and site groups need a superuser. Matomo has no API to
  delete a site with a token (it asks for the password).
- **Errors.** A refusal quotes Matomo:
  `Matomo answered 401: Unable to authenticate with the provided token. It is either invalid or expired.`,
  `Matomo answered 200: You can't access this resource as it requires 'view' access for the website id = 9.`
  or `Matomo answered 200: The period 'dayz' is not supported.` (Matomo
  sends some refusals with status 200). An answer that is not JSON means
  the `instance` input is not your Matomo's address. Bearer tokens need
  Matomo 5.4 or later; on older versions every call fails with 401.

## listSites

Request: every site the token can see, whose name or URL contains example.

```json
{
  "search": "example"
}
```

Response:

```json
{
  "count": 2,
  "sites": [
    {
      "siteId": 1,
      "name": "Example Shop",
      "mainUrl": "https://shop.example.com",
      "type": "website",
      "ecommerce": true,
      "siteSearch": true,
      "timezone": "Europe/Paris",
      "currency": "EUR",
      "createdAt": "2021-06-27 09:42:22",
      "excludeUnknownUrls": false
    },
    {
      "siteId": 3,
      "name": "Example Blog",
      "mainUrl": "https://blog.example.com",
      "type": "website",
      "ecommerce": false,
      "siteSearch": true,
      "timezone": "Europe/Paris",
      "currency": "EUR",
      "createdAt": "2023-02-01 10:00:00",
      "excludeUnknownUrls": false
    }
  ]
}
```

## getOverview

Request: the last 30 days of site 1 against the 30 days before.

```json
{
  "siteId": 1,
  "period": "range",
  "date": "last30"
}
```

Response:

```json
{
  "siteId": 1,
  "siteName": "Example Shop",
  "currency": "EUR",
  "period": "range",
  "date": "2026-11-20,2026-12-19",
  "previousDate": "2026-10-21,2026-11-19",
  "current": {
    "visits": 98631,
    "users": 9,
    "actions": 228743,
    "actionsPerVisit": 2.3,
    "avgTimeOnSiteSeconds": 180,
    "bounceRate": 0.67,
    "convertedVisits": 7243,
    "pageviews": 190312,
    "uniquePageviews": 160554,
    "downloads": 241,
    "outlinks": 12733,
    "siteSearches": 1702,
    "conversions": 7531,
    "conversionRate": 0.0734,
    "revenue": 521433.6,
    "ecommerceOrders": 2788,
    "ecommerceRevenue": 513620.1,
    "averageOrderValue": 184.22,
    "itemsSold": 3790,
    "ecommerceConversionRate": 0.0283
  },
  "previous": {
    "visits": 91204,
    "users": 7,
    "actions": 210115,
    "actionsPerVisit": 2.3,
    "avgTimeOnSiteSeconds": 176,
    "bounceRate": 0.68,
    "convertedVisits": 6511,
    "pageviews": 175002,
    "uniquePageviews": 148220,
    "downloads": 230,
    "outlinks": 11904,
    "siteSearches": 1544,
    "conversions": 6790,
    "conversionRate": 0.0714,
    "revenue": 470118.2,
    "ecommerceOrders": 2502,
    "ecommerceRevenue": 462930.8,
    "averageOrderValue": 185.02,
    "itemsSold": 3401,
    "ecommerceConversionRate": 0.0274
  },
  "change": {
    "visits": 0.0814,
    "users": 0.2857,
    "actions": 0.0887,
    "actionsPerVisit": 0.0,
    "avgTimeOnSiteSeconds": 0.0227,
    "bounceRate": -0.0147,
    "convertedVisits": 0.1124,
    "pageviews": 0.0875,
    "uniquePageviews": 0.0832,
    "downloads": 0.0478,
    "outlinks": 0.0696,
    "siteSearches": 0.1023,
    "conversions": 0.1091,
    "conversionRate": 0.028,
    "revenue": 0.1092,
    "ecommerceOrders": 0.1143,
    "ecommerceRevenue": 0.1095,
    "averageOrderValue": -0.0043,
    "itemsSold": 0.1144,
    "ecommerceConversionRate": 0.0328
  }
}
```

## getReport

Request: yesterday's visits by channel on site 1.

```json
{
  "siteId": 1,
  "report": "channels",
  "limit": 2
}
```

Response:

```json
{
  "siteId": 1,
  "report": "Referrers.getReferrerType",
  "name": "Channel Type",
  "period": "day",
  "date": "yesterday",
  "prettyDate": "Friday, December 18, 2026",
  "dimension": "Channel Type",
  "columns": {
    "label": "Channel Type",
    "nb_visits": "Visits",
    "nb_actions": "Actions",
    "revenue": "Revenue",
    "nb_actions_per_visit": "Actions per Visit",
    "avg_time_on_site": "Avg. Time on Website",
    "bounce_rate": "Bounce Rate"
  },
  "metricTypes": {
    "nb_visits": "number",
    "nb_actions": "number",
    "revenue": "money",
    "nb_actions_per_visit": "number",
    "avg_time_on_site": "duration_s",
    "bounce_rate": "percent"
  },
  "rowCount": 2,
  "rows": [
    {
      "label": "Search Engines",
      "nb_visits": 7081,
      "nb_actions": 12490,
      "revenue": 11312.85,
      "nb_actions_per_visit": 1.8,
      "avg_time_on_site": 112,
      "bounce_rate": 0.73,
      "segment": "referrerType==search",
      "idSubtable": 2
    },
    {
      "label": "Direct Entry",
      "nb_visits": 3102,
      "nb_actions": 9020,
      "revenue": 23030.95,
      "nb_actions_per_visit": 2.9,
      "avg_time_on_site": 251,
      "bounce_rate": 0.58,
      "segment": "referrerType==direct",
      "idSubtable": 1
    }
  ],
  "nextOffset": 2,
  "totals": {
    "nb_visits": 13303,
    "nb_actions": 32278,
    "nb_visits_converted": 1049,
    "nb_conversions": 1084,
    "revenue": 74575.8
  }
}
```

## listReports

Request: the reports on site 1 whose name, method or category mentions "e" (two shown here).

```json
{
  "siteId": 1,
  "search": "e"
}
```

Response:

```json
{
  "siteId": 1,
  "count": 2,
  "reports": [
    {
      "name": "Event Categories",
      "category": "Behaviour",
      "subcategory": "Events",
      "dimension": "Event Category",
      "report": "Events.getCategory",
      "shortcut": "eventCategories",
      "metrics": [
        "nb_events",
        "sum_event_value",
        "min_event_value",
        "max_event_value",
        "nb_events_with_value",
        "avg_event_value"
      ]
    },
    {
      "name": "Pages by New/Returning visitor",
      "category": "Custom Reports",
      "subcategory": "Pages by New/Returning visitor",
      "dimension": "Visitor type",
      "report": "CustomReports.getCustomReport",
      "metrics": [
        "nb_uniq_visitors",
        "nb_visits",
        "pageviews"
      ],
      "parameters": {
        "idCustomReport": 1
      }
    }
  ]
}
```

## getVisitorLog

Request: the last visit on site 1 and who is on the site in the last 30 minutes.

```json
{
  "siteId": 1,
  "limit": 1
}
```

Response:

```json
{
  "siteId": 1,
  "realtime": {
    "visits": 272,
    "actions": 522,
    "visitors": 240,
    "visitsConverted": 31,
    "minutes": 30
  },
  "count": 1,
  "visits": [
    {
      "visitId": 24938813,
      "visitorId": "0e57d0683cda3c6a",
      "startedAt": 1797665489,
      "lastActionAt": "2026-12-19 07:31:30",
      "durationSeconds": 95,
      "actions": 3,
      "visitorType": "returningCustomer",
      "visitCount": 4,
      "converted": true,
      "ecommerceStatus": "ordered",
      "ecommerceRevenue": 79.5,
      "referrerType": "Search Engines",
      "referrerName": "Google",
      "country": "France",
      "city": "Lyon",
      "deviceType": "Smartphone",
      "operatingSystem": "Android 15",
      "browser": "Chrome Mobile 131.0",
      "language": "fr-fr",
      "actionDetails": [
        {
          "type": "action",
          "url": "https://shop.example.com/fins/",
          "title": "Fins - Example Shop",
          "timestamp": 1797665489,
          "timeSpentSeconds": 40
        },
        {
          "type": "event",
          "url": "https://shop.example.com/fins/",
          "timestamp": 1797665529,
          "eventCategory": "Video",
          "eventAction": "Play",
          "eventName": "Fin fitting guide"
        },
        {
          "type": "ecommerceOrder",
          "timestamp": 1797665584,
          "orderId": "A-10293",
          "revenue": 79.5,
          "items": [
            {
              "itemSKU": "FIN-42",
              "itemName": "Pro fins",
              "itemCategory": "Fins",
              "price": 79.5,
              "quantity": 1
            }
          ]
        }
      ]
    }
  ]
}
```

## getGoals

Request: site 1's goals and orders in November 2026.

```json
{
  "siteId": 1,
  "period": "month",
  "date": "2026-11-01"
}
```

Response:

```json
{
  "siteId": 1,
  "period": "month",
  "date": "2026-11-01",
  "currency": "EUR",
  "overall": {
    "conversions": 7531,
    "convertedVisits": 7243,
    "conversionRate": 0.0734,
    "revenue": 521433.6
  },
  "goals": [
    {
      "goalId": 4,
      "name": "Newsletter sign-up",
      "description": "",
      "matchAttribute": "url",
      "pattern": "/newsletter/thanks",
      "patternType": "contains",
      "caseSensitive": false,
      "allowMultiple": false,
      "defaultRevenue": 1,
      "useEventValueAsRevenue": false,
      "conversions": 812,
      "convertedVisits": 812,
      "conversionRate": 0.0082,
      "revenue": 812
    }
  ],
  "ecommerce": {
    "orders": 2788,
    "revenue": 513620.1,
    "subtotal": 742120.4,
    "tax": 14802.2,
    "shipping": 0,
    "discount": 76990.5,
    "items": 3790,
    "averageOrderValue": 184.22,
    "conversionRate": 0.0283,
    "abandonedCarts": 11320,
    "abandonedCartsRevenue": 2560110.4,
    "abandonedCartsItems": 18310
  }
}
```

## manageGoals

Request: a goal on site 1 for the demo form's thank-you page, worth 50.

```json
{
  "siteId": 1,
  "action": "create",
  "name": "Demo requested",
  "description": "Thank-you page after the demo form",
  "matchAttribute": "url",
  "pattern": "/demo/thanks",
  "revenue": 50
}
```

Response:

```json
{
  "action": "create",
  "siteId": 1,
  "goal": {
    "goalId": 11,
    "name": "Demo requested",
    "description": "Thank-you page after the demo form",
    "matchAttribute": "url",
    "pattern": "/demo/thanks",
    "patternType": "contains",
    "caseSensitive": false,
    "allowMultiple": false,
    "defaultRevenue": 50,
    "useEventValueAsRevenue": false
  }
}
```

## manageSegments

Request: a segment of site 1's mobile visits that ordered.

```json
{
  "action": "create",
  "siteId": 1,
  "name": "Mobile buyers",
  "definition": "deviceType==smartphone;visitEcommerceStatus==ordered"
}
```

Response:

```json
{
  "action": "create",
  "segment": {
    "segmentId": 7,
    "name": "Mobile buyers",
    "definition": "deviceType==smartphone;visitEcommerceStatus==ordered",
    "siteId": 1,
    "autoArchive": false,
    "allUsers": false,
    "owner": "jane",
    "updatedAt": "2026-12-19 08:12:03"
  }
}
```

## manageSites

Request: a site for the docs at two addresses, not tracking the office network, with its tracking code.

```json
{
  "action": "create",
  "name": "Example Docs",
  "urls": [
    "https://docs.example.com",
    "https://help.example.com"
  ],
  "excludedIps": [
    "203.0.113.0/24"
  ],
  "timezone": "Europe/Paris",
  "currency": "EUR"
}
```

Response:

```json
{
  "siteId": 4,
  "site": {
    "siteId": 4,
    "name": "Example Docs",
    "mainUrl": "https://docs.example.com",
    "type": "website",
    "ecommerce": false,
    "siteSearch": true,
    "timezone": "Europe/Paris",
    "currency": "EUR",
    "createdAt": "2026-12-19 08:20:11",
    "excludeUnknownUrls": false,
    "urls": [
      "https://docs.example.com",
      "https://help.example.com"
    ],
    "searchKeywordParameters": [],
    "searchCategoryParameters": [],
    "excludedIps": [
      "203.0.113.0/24"
    ],
    "excludedQueryParameters": [],
    "excludedUserAgents": [],
    "excludedReferrers": []
  },
  "trackingCode": "<!-- Matomo -->\n<script>\n  var _paq = window._paq = window._paq || [];\n  _paq.push(['trackPageView']);\n  _paq.push(['enableLinkTracking']);\n  (function() {\n    var u=\"https://acme.matomo.cloud/\";\n    _paq.push(['setTrackerUrl', u+'matomo.php']);\n    _paq.push(['setSiteId', '4']);\n    var d=document, g=d.createElement('script'), s=d.getElementsByTagName('script')[0];\n    g.async=true; g.src='https://cdn.matomo.cloud/acme.matomo.cloud/matomo.js'; s.parentNode.insertBefore(g,s);\n  })();\n</script>\n<!-- End Matomo Code -->",
  "action": "create"
}
```

## manageAnnotations

Request: a starred note on site 1 for the winter sale's launch.

```json
{
  "siteId": 1,
  "action": "create",
  "date": "2026-12-18",
  "note": "Winter sale launched",
  "starred": true
}
```

Response:

```json
{
  "action": "create",
  "siteId": 1,
  "annotation": {
    "annotationId": 12,
    "date": "2026-12-18",
    "note": "Winter sale launched",
    "starred": true,
    "user": "jane",
    "canEdit": true
  }
}
```
