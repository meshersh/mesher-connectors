---
name: google-search-console
description: "How to use the google-search-console connector: find your Search Console properties, see how a site does in Google Search (clicks, impressions, CTR and position by query, page, country, device and date, filtered, with totals and comparisons with the period or year before), read, submit and delete sitemaps, check whether pages are indexed and why, and add or remove properties, with worked request/response examples for listSites, manageSites, querySearchAnalytics, listSitemaps, manageSitemaps and inspectUrls. Use before working on Google Search Console (SEO performance, indexing, sitemaps) through mesher, or when chaining its results in a workflow."
---
# Google Search Console

| You want | Call | Read from the answer |
|---|---|---|
| The sites (properties) you can reach, and your access | `listSites` | `sites[].siteUrl`, `permissionLevel` |
| Top queries, pages, countries or devices; clicks and impressions over time | `querySearchAnalytics` | `rows[]`, `totals`, `nextStartRow` |
| What went up or down since last month, or last year | `querySearchAnalytics` with `compareTo` | `rows[].change`, `totals.change` |
| Whether a page is indexed, and why not | `inspectUrls` | `results[].verdict`, `coverageState`, `googleCanonical` |
| The sitemaps Google has, and their errors | `listSitemaps` | `sitemaps[]` |
| To submit a new or changed sitemap, or delete one | `manageSitemaps` | `results[]`, `sitemaps[]` |
| To add a site to Search Console, or remove one | `manageSites` | `results[]`, `sites[]` |

- **Properties.** Every tool but `listSites` and `manageSites` works on one
  property. `site` takes it as Search Console writes it
  (`sc-domain:example.com` for a Domain property, which covers every
  protocol and subdomain; `https://www.example.com/` for a URL-prefix
  property, with its trailing slash) or loosely (`example.com`,
  `www.example.com`, `https://www.example.com`): the tool finds it among
  your properties. Without it the `site` input is used, and without that a
  user with a single property gets it. When several match, the error
  lists them: pass one exactly.
- **Search performance.** Metrics are `clicks`, `impressions`, `ctr`
  (0.0773 is 7.73 %) and `position` (average, 1 is the top; lower is
  better, so a negative `change.position` is an improvement). Dates are
  `YYYY-MM-DD`, `today`, `yesterday` or `NdaysAgo` in Pacific Time, default
  `28daysAgo` to `yesterday`; Google keeps 16 months. The last 2-3 days are
  partial: they come only with `dataState: "all"` (then
  `firstIncompleteDate` says where final data ends). `dimensions` group the
  rows, in order: `query`, `page`, `country` (ISO 3166-1 alpha-3, lower
  case: `usa`, `fra`), `device` (`DESKTOP`, `MOBILE`, `TABLET`), `date`,
  `searchAppearance`, `hour` (last 10 days; sets `dataState: hourlyAll`)
  and `brandedClassification` (`BRANDED`, `NON_BRANDED`). Each row holds
  its dimension values by name and the metrics. No dimensions gives one
  row: the totals.
- **Totals.** Rows grouped by `query` leave out anonymized (rare) queries,
  so they do not add up to the site's real numbers: `totals` (one more
  request, on by default when grouping, first page only) gives the whole
  period with the same filters. Set `totals: false` to skip it.
- **Filters.** Every filter must hold (AND). `operator` is `equals`
  (default), `notEquals`, `contains`, `notContains`, `includingRegex` or
  `excludingRegex` (RE2), case ignored. `values` (a list) keeps any of
  several countries or devices. Filter by `page` with a full URL. A
  dimension can be filtered without grouping by it. Dates are not filters:
  narrow `startDate` and `endDate`.
- **Paging.** `rowLimit` is 1000 by default and at most 25,000; rows are
  ordered by clicks. When a page is full, `nextStartRow` is the `startRow`
  of the next one.
- **Comparisons.** `compareTo: "previousPeriod"` runs the same report for
  as many days just before; `"previousYear"` for the same dates a year
  before. Rows and totals get `previous` and `change` (this period minus
  the previous one); a row with no `previous` had no data there (among
  the top 25,000 rows). `comparedWith` gives those dates. It cannot be used
  with `date` or `hour`: query each period on its own instead.
- **Other searches.** `searchType` picks `web` (default), `image`,
  `video`, `news` (the News tab), `discover`, `googleNews` or
  `webMultimodal`. `scope: "generativeAi"` gives performance in generative AI features
  only. `aggregationType: "byPage"` counts each page of a site that showed
  in a search; `byProperty` counts the site once and cannot group or
  filter by page.
- **URL inspection** reports Google's indexed version, not a live test.
  `verdict` `PASS` is indexed, `NEUTRAL` excluded (a redirect, a
  duplicate, noindex: `coverageState` says which), `FAIL` an error. Up to 20
  URLs a call; each counts against a quota of 2,000 a day and 600 a minute
  per property. A URL no verified property covers is reported with an
  `error` and the rest go on. Requesting indexing is not in the API.
- **Sitemaps.** `manageSitemaps` `submit` tells Google about a sitemap (or
  that it changed): it is read later, so it shows `isPending: true` at
  first. `delete` removes it from Search Console only. A sitemap index
  lists its sitemaps: pass it as `sitemapIndex` to `listSitemaps`.
- **Properties.** `manageSites` `add` puts a property in your account
  unverified (`SITE_UNVERIFIED_USER`) unless you already own it: verify
  ownership in Search Console (DNS record for a Domain property) before it
  shows data. `remove` takes a property out of your account and keeps
  its data; confirm with the user first. Writes need Owner or Full
  permission.
- **Errors.** A refusal quotes Google: `Google Search Console answered 403: User does not have sufficient permission for site 'https://www.example.com/'. See also: https://support.google.com/webmasters/answer/2451999.`
  means the signed-in account lacks access to that property (check
  `listSites`); `400` names the bad field; `429` means a quota ran out
  (search analytics: 1,200 queries a minute per site and per user): wait.
  `manageSites`, `manageSitemaps` and `inspectUrls` handle each item on its
  own and report its `error`; `failed` counts them.

## listSites

Request: the properties whose address contains example.com.

```json
{
  "search": "example.com"
}
```

Response:

```json
{
  "sites": [
    {
      "siteUrl": "sc-domain:example.com",
      "permissionLevel": "SITE_OWNER",
      "kind": "domain"
    },
    {
      "siteUrl": "https://shop.example.com/",
      "permissionLevel": "SITE_FULL_USER",
      "kind": "urlPrefix"
    }
  ]
}
```

## manageSites

Request: add the Domain property example.org and remove an old URL-prefix property.

```json
{
  "add": [
    "example.org"
  ],
  "remove": [
    "https://old.example.com/"
  ]
}
```

Response:

```json
{
  "results": [
    {
      "siteUrl": "sc-domain:example.org",
      "action": "added",
      "ok": true,
      "permissionLevel": "SITE_OWNER"
    },
    {
      "siteUrl": "https://old.example.com/",
      "action": "removed",
      "ok": true
    }
  ],
  "failed": 0,
  "sites": [
    {
      "siteUrl": "sc-domain:example.com",
      "permissionLevel": "SITE_OWNER",
      "kind": "domain"
    },
    {
      "siteUrl": "sc-domain:example.org",
      "permissionLevel": "SITE_OWNER",
      "kind": "domain"
    },
    {
      "siteUrl": "https://shop.example.com/",
      "permissionLevel": "SITE_FULL_USER",
      "kind": "urlPrefix"
    }
  ]
}
```

## querySearchAnalytics

Request: the top 3 queries that brought people to the pricing page in the last 28 days, compared with the 28 days before.

```json
{
  "site": "example.com",
  "dimensions": [
    "query"
  ],
  "filters": [
    {
      "dimension": "page",
      "expression": "https://www.example.com/pricing"
    }
  ],
  "startDate": "28daysAgo",
  "endDate": "yesterday",
  "rowLimit": 3,
  "compareTo": "previousPeriod"
}
```

Response:

```json
{
  "site": "sc-domain:example.com",
  "startDate": "2026-11-21",
  "endDate": "2026-12-18",
  "dimensions": [
    "query"
  ],
  "rowCount": 3,
  "rows": [
    {
      "query": "example pricing",
      "clicks": 412,
      "impressions": 3180,
      "ctr": 0.12956,
      "position": 2.4,
      "previous": {
        "clicks": 380,
        "impressions": 3010,
        "ctr": 0.126246,
        "position": 2.6
      },
      "change": {
        "clicks": 32,
        "impressions": 170,
        "ctr": 0.003314,
        "position": -0.2
      }
    },
    {
      "query": "example plans",
      "clicks": 95,
      "impressions": 1220,
      "ctr": 0.077869,
      "position": 4.1,
      "previous": {
        "clicks": 101,
        "impressions": 1180,
        "ctr": 0.085593,
        "position": 3.9
      },
      "change": {
        "clicks": -6,
        "impressions": 40,
        "ctr": -0.007724,
        "position": 0.2
      }
    },
    {
      "query": "example enterprise price",
      "clicks": 22,
      "impressions": 640,
      "ctr": 0.034375,
      "position": 7.8
    }
  ],
  "nextStartRow": 3,
  "totals": {
    "clicks": 1204,
    "impressions": 15830,
    "ctr": 0.076058,
    "position": 5.3,
    "previous": {
      "clicks": 1150,
      "impressions": 15010,
      "ctr": 0.076616,
      "position": 5.6
    },
    "change": {
      "clicks": 54,
      "impressions": 820,
      "ctr": -0.000558,
      "position": -0.3
    }
  },
  "comparedWith": {
    "startDate": "2026-10-24",
    "endDate": "2026-11-20"
  },
  "aggregation": "byProperty"
}
```

## listSitemaps

Request: the sitemaps of example.com.

```json
{
  "site": "example.com"
}
```

Response:

```json
{
  "site": "sc-domain:example.com",
  "sitemaps": [
    {
      "path": "https://www.example.com/sitemap.xml",
      "type": "SITEMAP",
      "isSitemapsIndex": true,
      "isPending": false,
      "lastSubmitted": "2026-12-01T09:12:00.000Z",
      "lastDownloaded": "2026-12-18T02:40:11.000Z",
      "errors": 0,
      "warnings": 2,
      "contents": [
        {
          "type": "WEB",
          "submitted": 1840
        },
        {
          "type": "IMAGE",
          "submitted": 512
        }
      ]
    },
    {
      "path": "https://www.example.com/news-sitemap.xml",
      "type": "SITEMAP",
      "isSitemapsIndex": false,
      "isPending": true,
      "lastSubmitted": "2026-12-19T06:20:00.000Z",
      "errors": 0,
      "warnings": 0
    }
  ]
}
```

## manageSitemaps

Request: submit the news sitemap and delete an old one.

```json
{
  "site": "example.com",
  "submit": [
    "https://www.example.com/news-sitemap.xml"
  ],
  "delete": [
    "https://www.example.com/old-sitemap.xml"
  ]
}
```

Response:

```json
{
  "site": "sc-domain:example.com",
  "results": [
    {
      "sitemap": "https://www.example.com/news-sitemap.xml",
      "action": "submitted",
      "ok": true
    },
    {
      "sitemap": "https://www.example.com/old-sitemap.xml",
      "action": "deleted",
      "ok": true
    }
  ],
  "failed": 0,
  "sitemaps": [
    {
      "path": "https://www.example.com/sitemap.xml",
      "type": "SITEMAP",
      "isSitemapsIndex": true,
      "isPending": false,
      "lastSubmitted": "2026-12-01T09:12:00.000Z",
      "lastDownloaded": "2026-12-18T02:40:11.000Z",
      "errors": 0,
      "warnings": 2,
      "contents": [
        {
          "type": "WEB",
          "submitted": 1840
        },
        {
          "type": "IMAGE",
          "submitted": 512
        }
      ]
    },
    {
      "path": "https://www.example.com/news-sitemap.xml",
      "type": "SITEMAP",
      "isSitemapsIndex": false,
      "isPending": true,
      "lastSubmitted": "2026-12-19T06:20:00.000Z",
      "errors": 0,
      "warnings": 0
    }
  ]
}
```

## inspectUrls

Request: is the pricing page indexed, and where does an old page go?

```json
{
  "urls": [
    "https://www.example.com/pricing",
    "https://www.example.com/old-page"
  ]
}
```

Response:

```json
{
  "results": [
    {
      "url": "https://www.example.com/pricing",
      "site": "sc-domain:example.com",
      "verdict": "PASS",
      "coverageState": "Submitted and indexed",
      "indexingState": "INDEXING_ALLOWED",
      "pageFetchState": "SUCCESSFUL",
      "robotsTxtState": "ALLOWED",
      "crawledAs": "MOBILE",
      "lastCrawlTime": "2026-12-16T11:02:45Z",
      "googleCanonical": "https://www.example.com/pricing",
      "userCanonical": "https://www.example.com/pricing",
      "sitemaps": [
        "https://www.example.com/sitemap.xml"
      ],
      "richResults": {
        "verdict": "PASS",
        "detectedItems": [
          {
            "richResultType": "Breadcrumbs",
            "items": [
              {
                "name": "Unnamed item",
                "issues": []
              }
            ]
          }
        ]
      },
      "link": "https://search.google.com/search-console/inspect?resource_id=sc-domain:example.com&id=abc"
    },
    {
      "url": "https://www.example.com/old-page",
      "site": "sc-domain:example.com",
      "verdict": "NEUTRAL",
      "coverageState": "Page with redirect",
      "indexingState": "INDEXING_ALLOWED",
      "pageFetchState": "SUCCESSFUL",
      "robotsTxtState": "ALLOWED",
      "crawledAs": "MOBILE",
      "lastCrawlTime": "2026-12-02T08:15:00Z",
      "googleCanonical": "https://www.example.com/new-page",
      "link": "https://search.google.com/search-console/inspect?resource_id=sc-domain:example.com&id=def"
    }
  ],
  "failed": 0
}
```
