---
name: chartbeat
description: "How to use the chartbeat connector: see who is reading a site right now and which pages they are on, run historical traffic and engagement queries, set up, read and cancel recurring reports, read headline and image tests, and find the articles that drive subscriptions, with worked request/response examples for getLiveOverview, getLiveTopPages, runHistoricalQuery, listRecurringReports, getRecurringReport, createRecurringReport, cancelRecurringReport, getHeadlineTests, getTopConvertingArticles. Use before working on Chartbeat through mesher, or when chaining its results in a workflow."
---

# Chartbeat

| You want | Call | Read from the answer |
|---|---|---|
| How many people are on the site now, engaged or idle, from which sources, on which devices | `getLiveOverview` | `overview.people`, `read`, `idle`, `search`, `social`, `platform` |
| The top referrers and the countries, regions and cities of today's readers | `getLiveOverview` with `referrers`, `geo` | `referrers[]`, `geo.countries[]` |
| How one live article is doing | `getLiveOverview` with `path` | `overview`, `referrers[]` |
| The pages with the most readers now, in a section or by an author | `getLiveTopPages` with `sections`, `authors` | `pages[].concurrents`, `title`, `path` |
| The most engaging pages now, or those social or search is sending | `getLiveTopPages` with `sortBy` | `pages[].stats.engaged_time`, `stats.social` |
| Page views, uniques or engaged time over past days, by page, section, author, day, referrer, device or country | `runHistoricalQuery` | `rows[]` |
| A daily (hourly) series | `runHistoricalQuery` with `dimensions: ["tz_day"]` (and `tz_hour`) | `rows[]` |
| A query that took longer than the wait | `runHistoricalQuery` with its `queryId` | `status`, `rows[]` |
| The recurring reports set up for a site | `listRecurringReports` | `reports[].queryId`, `dateRange`, `nextReportTime` |
| A recurring report's latest numbers, or an earlier run's | `getRecurringReport` (with `runId` from `runs`) | `rows[]`, `runs[]` |
| To have a report run every day, week or month | `createRecurringReport` | `queryId` |
| To stop a recurring report | `cancelRecurringReport` | `cancelled` |
| Which headline won a test and by how much, or how each variant did | `getHeadlineTests` (`report: "variants"`) | `tests[].winning_variant`, `ctr_mean` |
| Tests running now | `getHeadlineTests` with `report: "raw"`, `status: "active"` | `tests[]` |
| The articles that drove subscriptions, registrations or signups | `getTopConvertingArticles` | `articles[].path`, `count` |

- **Sites.** Chartbeat calls a site by its site ID, `host`: usually the
  root domain, as in the tracking code's `domain` setting
  (`example.com`). Every tool takes `host`, else the connector's `host`
  input (in the connector's settings); a URL is cut to its host. There is
  no call that lists a key's sites. Video data uses the host with
  `video@` in front, which the tools add for `endpoint: "video"`.
- **Real time.** Chartbeat refreshes live data every few seconds. Counts
  are concurrents, people on the site at this moment: `people` in all;
  `read`, `write` and `idle` by what they do; `direct`, `internal`, `links`, `search` and `social` by
  where they came from; `new` for first-time visitors; `article` on
  article pages; `recirc` for those who moved on from another article.
  `platform` counts them by Chartbeat's platform codes (d desktop, m
  mobile, t tablet, a app). Each histogram (`engaged_time` in seconds,
  `engaged_visit` and `visit` in minutes, `scroll`, `domload`) comes as
  `median`, `avg`, `sum` and `count`. Paths are written with the host
  (`example.com/2026/12/19/news/storm-warning.html`).
- **Historical queries.** `runHistoricalQuery` submits an Advanced Query,
  checks it every few seconds and returns its `rows` as soon as Chartbeat
  completes it, waiting up to `waitSeconds` (default 60). A query still
  `submitted` or `running` then answers its `queryId`: call again with
  just `queryId` (and `host`) to keep waiting. Days run from `start` to
  `end` inclusive (`YYYY-MM-DD`, `today`, `yesterday` or `NdaysAgo`,
  counted in UTC), read in `timezone` (default UTC). Page metrics are
  `page_views`, `page_uniques`, `page_avg_time` and `page_total_time`
  (engaged seconds), `page_views_quality` (at least 15 engaged seconds),
  `page_views_loyal`, `page_avg_scroll` and `page_scroll_starts`; video
  metrics `video_plays`, `video_loads`, `video_play_rate`,
  `video_avg_time`. Each combination of `dimensions` is a row; `limit`
  caps them (default 100; Chartbeat advises at most 10,000, as bigger
  queries can time out). `filters` keep only matching traffic, such as
  `{"section": "news", "device": ["mobile", "tablet"]}`;
  `publish_date: "match_query_range"` keeps articles published in the
  range. `sortColumn` must be one of the query's metrics or dimensions.
- **Recurring reports.** A daily report covers the previous calendar
  day, a weekly one Monday to Sunday, a monthly one the previous month, in
  its time zone; each run starts just after midnight and is ready by
  about 4 AM. A new report has no rows until its first run
  (`runStatus` null or queued). `getRecurringReport` returns the latest
  run's rows once it completed and lists earlier `runs` (`through` is
  where their data ends); give `runId` to read one of them.
  `cancelRecurringReport` cannot be undone: confirm with the user first.
- **Headline tests.** `tests` and `variants` cover finished tests only;
  `raw` covers active ones too. Rows keep Chartbeat's field names
  (`ctr_mean`, `winning_variant`, `views`, `clicks`, `engaged_clicks`).
- **Conversions.** `eventType` is a category and an action,
  `paywall_complete`, `registration_start`, `newsletter_signup_shown`.
  An article is credited by last touch for categories that record a
  `shown` event; otherwise all conversions come in one row with a null
  `path`. Counts are grouped by hour, and `end` is exclusive.
- **Plans.** Real-time data comes with every plan; historical queries and
  recurring reports need Advanced Queries (a Premium feature), headline
  tests and conversions their products, and video data the Video add-on.
  Without them Chartbeat refuses the call.
- **Errors and limits.** A refusal quotes Chartbeat, such as
  `Chartbeat answered 401: This key or session does not have access to
  this domain.` (a wrong key or host) or `Chartbeat answered 403: No
  Access` (a key without access to that call or site). Chartbeat limits
  requests per minute for each site (its docs say 200; it answered a
  test key with a limit of 50) and caches live data for 3 seconds, so
  calling more often gains nothing. Its API terms ask that data you keep
  be refreshed within 24 hours.

## getLiveOverview

Request: the whole site now, two referrers and locations of each kind.

```json
{
  "host": "example.com",
  "limit": 2
}
```

Response:

```json
{
  "host": "example.com",
  "overview": {
    "people": 180292,
    "read": 41159,
    "write": 1180,
    "idle": 137953,
    "article": 128057,
    "pages": 4085,
    "direct": 17373,
    "internal": 84490,
    "links": 7286,
    "search": 36358,
    "social": 34785,
    "new": 27214,
    "recirc": 21402,
    "platform": {
      "a": 0,
      "d": 143512,
      "m": 34354,
      "t": 0
    },
    "engaged_time": {
      "median": 30,
      "avg": 61.403,
      "sum": 11070442,
      "count": 180292
    },
    "scroll": {
      "median": 2,
      "avg": 3.067,
      "sum": 1184617,
      "count": 386281
    },
    "toppages": [
      {
        "path": "example.com/",
        "visitors": 43984
      },
      {
        "path": "example.com/2026/12/19/news/storm-warning.html",
        "visitors": 6523
      }
    ]
  },
  "referrers": [
    {
      "referrer": "Google Search",
      "concurrents": 3120
    },
    {
      "referrer": "Facebook",
      "concurrents": 1240
    }
  ],
  "geo": {
    "countries": [
      {
        "name": "US",
        "concurrents": 1696
      },
      {
        "name": "ES",
        "concurrents": 265
      }
    ],
    "regions": [
      {
        "name": "US-NY",
        "concurrents": 288
      },
      {
        "name": "ES-29",
        "concurrents": 188
      }
    ],
    "cities": [
      {
        "name": "London",
        "concurrents": 175
      },
      {
        "name": "Madrid",
        "concurrents": 162
      }
    ],
    "metroCodes": [
      {
        "name": "501",
        "concurrents": 334
      },
      {
        "name": "511",
        "concurrents": 157
      }
    ]
  }
}
```

## getLiveTopPages

Request: the busiest news page right now.

```json
{
  "host": "example.com",
  "limit": 1,
  "sections": [
    "news"
  ]
}
```

Response:

```json
{
  "host": "example.com",
  "pages": [
    {
      "path": "example.com/2026/12/19/news/storm-warning.html",
      "title": "Storm warning issued for the coast",
      "host": "example.com",
      "authors": [
        "kim lee"
      ],
      "sections": [
        "news",
        "weather"
      ],
      "concurrents": 6523,
      "stats": {
        "people": 6523,
        "read": 2410,
        "write": 3,
        "idle": 4110,
        "article": 6523,
        "direct": 820,
        "internal": 1710,
        "links": 260,
        "search": 2290,
        "social": 1443,
        "new": 2875,
        "recirc": 940,
        "platform": {
          "a": 0,
          "d": 2210,
          "m": 4102,
          "t": 211
        },
        "engaged_time": {
          "median": 45,
          "avg": 71.2,
          "sum": 464438,
          "count": 6523
        },
        "toprefs": [
          {
            "visitors": 2210,
            "domain": "Google Search"
          },
          {
            "visitors": 1301,
            "domain": "Facebook"
          }
        ]
      }
    }
  ]
}
```

## runHistoricalQuery

Request: last week's two most-read pages in New York time.

```json
{
  "host": "example.com",
  "start": "2026-12-12",
  "end": "2026-12-18",
  "metrics": [
    "page_views",
    "page_uniques",
    "page_avg_time"
  ],
  "dimensions": [
    "path",
    "title"
  ],
  "limit": 2,
  "timezone": "America/New_York"
}
```

Response:

```json
{
  "host": "example.com",
  "queryId": "4ed64430-9049-469b-8eee-e38d265017dc",
  "status": "completed",
  "waitedSeconds": 18,
  "rowCount": 2,
  "rows": [
    {
      "path": "example.com/2026/12/15/news/budget-vote.html",
      "title": "The budget vote, explained",
      "page_views": 184220,
      "page_uniques": 151004,
      "page_avg_time": 52.3
    },
    {
      "path": "example.com/2026/12/17/sports/final-score.html",
      "title": "Final score: 3-2",
      "page_views": 120871,
      "page_uniques": 99310,
      "page_avg_time": 38.9
    }
  ]
}
```

## listRecurringReports

Request: the recurring reports of example.com.

```json
{
  "host": "example.com"
}
```

Response:

```json
{
  "host": "example.com",
  "count": 1,
  "reports": [
    {
      "queryId": "10d92ad1-b3ae-4304-9b00-9cebe8e7e88d",
      "name": "Daily sections",
      "status": "active",
      "dateRange": "day",
      "endpoint": "page",
      "metrics": [
        "page_views",
        "page_views_quality"
      ],
      "dimensions": [
        "section"
      ],
      "filters": {
        "device": [
          "mobile"
        ]
      },
      "sortColumn": [
        "page_views desc"
      ],
      "rowLimit": 100,
      "timezone": "America/New_York",
      "emailAddresses": [],
      "nextReportTime": "2026-12-20T05:00:00Z",
      "submittedAt": "2026-11-02T14:09:11Z",
      "expiresAt": "2027-11-02T14:09:11Z"
    }
  ]
}
```

## getRecurringReport

Request: the latest run of a daily report.

```json
{
  "host": "example.com",
  "queryId": "10d92ad1-b3ae-4304-9b00-9cebe8e7e88d"
}
```

Response:

```json
{
  "host": "example.com",
  "queryId": "10d92ad1-b3ae-4304-9b00-9cebe8e7e88d",
  "status": "active",
  "runStatus": "completed",
  "runs": [
    {
      "runId": "358a1352-8236-4435-ad53-278d0207af3d",
      "through": "2026-12-19T05:00:00Z"
    },
    {
      "runId": "3a6a5258-f3b9-4257-b073-c56cd7e4d711",
      "through": "2026-12-18T05:00:00Z"
    }
  ],
  "rowCount": 2,
  "rows": [
    {
      "section": "news",
      "page_views": 912455,
      "page_views_quality": 401230
    },
    {
      "section": "sports",
      "page_views": 640190,
      "page_views_quality": 255108
    }
  ]
}
```

## createRecurringReport

Request: page views and quality page views by section, every day.

```json
{
  "host": "example.com",
  "dateRange": "day",
  "metrics": [
    "page_views",
    "page_views_quality"
  ],
  "dimensions": [
    "section"
  ],
  "timezone": "America/New_York"
}
```

Response:

```json
{
  "host": "example.com",
  "queryId": "10d92ad1-b3ae-4304-9b00-9cebe8e7e88d",
  "dateRange": "day",
  "endpoint": "page"
}
```

## cancelRecurringReport

Request: stop the daily sections report.

```json
{
  "host": "example.com",
  "queryId": "10d92ad1-b3ae-4304-9b00-9cebe8e7e88d"
}
```

Response:

```json
{
  "host": "example.com",
  "queryId": "10d92ad1-b3ae-4304-9b00-9cebe8e7e88d",
  "cancelled": true
}
```

## getHeadlineTests

Request: finished tests in the first half of December.

```json
{
  "host": "example.com",
  "start": "2026-12-01",
  "end": "2026-12-18"
}
```

Response:

```json
{
  "host": "example.com",
  "report": "tests",
  "start": "2026-12-01",
  "end": "2026-12-18",
  "count": 1,
  "tests": [
    {
      "test_id": "8f14e45f-ea7c-4a1b-9f3b-0c7c1a2b3d4e",
      "test_type": "headline",
      "host": "example.com",
      "domain": "example.com",
      "path": "example.com/2026/12/15/news/budget-vote.html",
      "location": "homepage",
      "created_at": "2026-12-15T09:02:11Z",
      "winner_found_at": "2026-12-15T09:48:40Z",
      "stopped_at": "2026-12-15T09:48:40Z",
      "num_variants": 3,
      "winning_variant": "B",
      "variant_id": "b",
      "ctr_mean": 0.064,
      "headline": "The budget vote, explained",
      "status": "archived",
      "test_duration_sec": 2789,
      "sections": "news",
      "created_by": "kim@example.com"
    }
  ]
}
```

## getTopConvertingArticles

Request: yesterday's two articles that drove the most completed paywall subscriptions.

```json
{
  "host": "example.com",
  "eventType": "paywall_complete",
  "start": "yesterday",
  "end": "today",
  "limit": 2
}
```

Response:

```json
{
  "host": "example.com",
  "eventType": "paywall_complete",
  "start": "2026-12-18T00:00:00Z",
  "end": "2026-12-19T00:00:00Z",
  "count": 2,
  "articles": [
    {
      "path": "example.com/2026/12/15/news/budget-vote.html",
      "count": 12,
      "events": {
        "paywall_complete": 12,
        "paywall_shown": 270
      }
    },
    {
      "path": "example.com/2026/12/17/sports/final-score.html",
      "count": 7,
      "events": {
        "paywall_complete": 7,
        "paywall_shown": 198
      }
    }
  ]
}
```
