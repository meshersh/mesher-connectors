---
name: google-adsense
description: "How to use the google-adsense connector: find your AdSense accounts, see what needs attention (alerts, policy issues, unpaid balance and payments, sites not ready), report earnings and traffic by date, site, ad unit, country or device with date presets, filters and comparisons with the period or year before, run saved reports, and list sites, ad units and channels and get the ad code to paste, with worked request/response examples for listAccounts, getAccountStatus, listSites, listAdUnits, listChannels, getAdCode, runReport and runSavedReport. Use before working on Google AdSense (publisher earnings, ad units, policy and payments) through mesher, or when chaining its results in a workflow."
---
# Google AdSense

| You want | Call | Read from the answer |
|---|---|---|
| Your AdSense accounts (publisher IDs) | `listAccounts` | `accounts[].publisherId`, `state` |
| Whether anything is wrong: alerts, policy issues, sites not ready; the unpaid balance and last payments | `getAccountStatus` | `alerts[]`, `policyIssues[]`, `unpaid[]`, `payments[]`, `sites.notReady[]` |
| Earnings, page views, RPM, clicks by day, site, ad unit, country, device… | `runReport` | `rows[]`, `totals` |
| What went up or down since last week, month or year | `runReport` with `compareTo` | `rows[].change`, `totals.change` |
| A report saved in AdSense | `runSavedReport` (no `report` lists them) | `savedReports[]`, then `rows[]` |
| The sites AdSense knows and their review state | `listSites` | `sites[].state` |
| The ad units, their type and size | `listAdUnits` | `adUnits[]` |
| Custom and URL channels | `listChannels` | `customChannels[]`, `urlChannels[]` |
| The code to paste into a site or for one ad unit | `getAdCode` | `adCode` |

- **Accounts.** `account` takes a publisher ID (`pub-1234567890123456`,
  also `accounts/pub-…` or the ad client `ca-pub-…`) or the account's
  display name. Left out, the `account` input is used, and without that a
  user with a single AdSense account (Google allows one per person) gets
  it. When several match, the error lists them.
- **Read only.** Creating and changing ad units and custom channels is
  open only to AdSense for Platforms projects, so this connector reads:
  change ad units, sites and payments in the AdSense web interface.
- **Status.** `getAccountStatus` makes five requests: the account,
  alerts, policy issues (only reported once an AdSense for Content client
  is ready), payments and sites. `unpaid[]` is the current balance
  (`kind: adsense`, or `youtube` for YouTube earnings); `payments[]` the
  paid ones, newest first (`payments: 0` leaves them out). Amounts are
  formatted text with their currency (`€412.58`).
- **Dates.** `dateRange` is one of `TODAY`, `YESTERDAY`, `LAST_7_DAYS`,
  `LAST_30_DAYS` (default), `LAST_90_DAYS`, `MONTH_TO_DATE`,
  `LAST_MONTH`, `YEAR_TO_DATE`, `LAST_YEAR`; or give `startDate` and
  `endDate` (`YYYY-MM-DD`, `today`, `yesterday`, `NdaysAgo`; relative
  words count from today in UTC). Days follow the account's time zone
  unless `reportingTimeZone: GOOGLE_TIME_ZONE`. The answer's `startDate`
  and `endDate` say which days it covers. Today's numbers are estimates
  and still change.
- **Metrics.** Default: `ESTIMATED_EARNINGS`, `PAGE_VIEWS`,
  `PAGE_VIEWS_RPM` (earnings per 1000 page views), `IMPRESSIONS`,
  `IMPRESSIONS_RPM`, `CLICKS`, `COST_PER_CLICK`. Ratios such as
  `IMPRESSIONS_CTR` are fractions (0.0123 is 1.23 %); earnings are in the
  account's currency unless `currencyCode` says otherwise; `headers[]`
  give each column's type and currency.
- **Dimensions.** Rows are grouped by `dimensions`, in order: `DATE`
  (`YYYY-MM-DD`), `WEEK`, `MONTH` (`YYYY-MM`), `OWNED_SITE_DOMAIN_NAME`
  (your site), `AD_UNIT_NAME`, `COUNTRY_NAME` / `COUNTRY_CODE`,
  `PLATFORM_TYPE_NAME` (desktop, mobile…), `AD_FORMAT_NAME`,
  `CUSTOM_CHANNEL_NAME`, `URL_CHANNEL_NAME`, `PAGE_URL`, `TRAFFIC_SOURCE_NAME`
  and more (list below). Each row holds its dimension values and metrics
  by name. No dimensions gives one row: the totals. Days without data
  have no row.
- **Filters.** Every filter must match (AND); a filter's `values` keep
  rows matching any of them (OR). `operator` is `equals` (default) or
  `contains`. Time dimensions cannot be filtered: narrow the dates.
- **Order and size.** `orderBy` names requested metrics or dimensions,
  `-` first for highest first; by default rows follow the time dimension,
  else the first metric, highest first. `limit` is 1000 by default (at
  most 100,000); `truncated: true` means more rows matched
  (`totalMatchedRows`).
- **Comparisons.** `compareTo: previousPeriod` runs the same report for
  as many days just before (the previous calendar month when the range is
  one whole month, as with `LAST_MONTH`); `previousYear` for the same dates
  a year before. Rows and totals get `previous` and `change` (this period
  minus the earlier one); a row with no `previous` had no data then.
  `comparedWith` gives those dates. It cannot be used with `DATE`, `WEEK`
  or `MONTH`.
- **Saved reports.** `runSavedReport` without `report` lists them; with a
  title (case ignored, or part of it), ID or resource name it runs that
  report over the dates given (default `LAST_30_DAYS`), with the report's
  own metrics, dimensions and filters.
- **Inventory.** Ad units belong to AdSense for Content (`AFC`) ad
  clients; `listAdUnits` lists every ad client and the units of the AFC
  ones. Auto ads need no ad unit: the site-wide code from `getAdCode`
  (in the `<head>` of every page) is enough. `reportingDimensionId` values
  are what `AD_UNIT_ID`, `CUSTOM_CHANNEL_ID`, `URL_CHANNEL_ID` and
  `OWNED_SITE_ID` hold in reports, for filters.
- **Errors.** A refusal quotes Google: `Google AdSense answered 403:
  User does not have permission…`. Input the API would refuse (an unknown
  metric, a filter on `DATE`) is refused before anything is sent.

### Metrics

`PAGE_VIEWS`, `AD_REQUESTS`, `MATCHED_AD_REQUESTS`, `TOTAL_IMPRESSIONS`, `IMPRESSIONS`, `INDIVIDUAL_AD_IMPRESSIONS`, `CLICKS`, `PAGE_VIEWS_SPAM_RATIO`, `AD_REQUESTS_SPAM_RATIO`, `MATCHED_AD_REQUESTS_SPAM_RATIO`, `IMPRESSIONS_SPAM_RATIO`, `INDIVIDUAL_AD_IMPRESSIONS_SPAM_RATIO`, `CLICKS_SPAM_RATIO`, `AD_REQUESTS_COVERAGE`, `PAGE_VIEWS_CTR`, `AD_REQUESTS_CTR`, `MATCHED_AD_REQUESTS_CTR`, `IMPRESSIONS_CTR`, `INDIVIDUAL_AD_IMPRESSIONS_CTR`, `ACTIVE_VIEW_MEASURABILITY`, `ACTIVE_VIEW_VIEWABILITY`, `ACTIVE_VIEW_TIME`, `ESTIMATED_EARNINGS`, `PAGE_VIEWS_RPM`, `AD_REQUESTS_RPM`, `MATCHED_AD_REQUESTS_RPM`, `IMPRESSIONS_RPM`, `INDIVIDUAL_AD_IMPRESSIONS_RPM`, `COST_PER_CLICK`, `ADS_PER_IMPRESSION`, `TOTAL_EARNINGS`, `WEBSEARCH_RESULT_PAGES`, `FUNNEL_REQUESTS`, `FUNNEL_IMPRESSIONS`, `FUNNEL_CLICKS`, `FUNNEL_RPM`

### Dimensions

`DATE`, `WEEK`, `MONTH`, `ACCOUNT_NAME`, `AD_CLIENT_ID`, `HOSTED_AD_CLIENT_ID`, `PRODUCT_NAME`, `PRODUCT_CODE`, `AD_UNIT_NAME`, `AD_UNIT_ID`, `AD_UNIT_SIZE_NAME`, `AD_UNIT_SIZE_CODE`, `CUSTOM_CHANNEL_NAME`, `CUSTOM_CHANNEL_ID`, `OWNED_SITE_DOMAIN_NAME`, `OWNED_SITE_ID`, `PAGE_URL`, `URL_CHANNEL_NAME`, `URL_CHANNEL_ID`, `BUYER_NETWORK_NAME`, `BUYER_NETWORK_ID`, `BID_TYPE_NAME`, `BID_TYPE_CODE`, `CREATIVE_SIZE_NAME`, `CREATIVE_SIZE_CODE`, `DOMAIN_NAME`, `DOMAIN_CODE`, `COUNTRY_NAME`, `COUNTRY_CODE`, `PLATFORM_TYPE_NAME`, `PLATFORM_TYPE_CODE`, `TARGETING_TYPE_NAME`, `TARGETING_TYPE_CODE`, `TRAFFIC_SOURCE_NAME`, `TRAFFIC_SOURCE_CODE`, `CONTENT_PLATFORM_NAME`, `CONTENT_PLATFORM_CODE`, `AD_PLACEMENT_NAME`, `AD_PLACEMENT_CODE`, `REQUESTED_AD_TYPE_NAME`, `REQUESTED_AD_TYPE_CODE`, `SERVED_AD_TYPE_NAME`, `SERVED_AD_TYPE_CODE`, `AD_FORMAT_NAME`, `AD_FORMAT_CODE`, `CUSTOM_SEARCH_STYLE_NAME`, `CUSTOM_SEARCH_STYLE_ID`, `DOMAIN_REGISTRANT`, `WEBSEARCH_QUERY_STRING`, `OS_TYPE_NAME`, `OS_TYPE_CODE`, `BROWSER_TYPE_NAME`, `BROWSER_TYPE_CODE`, `WEBVIEW_TYPE_NAME`, `WEBVIEW_TYPE_CODE`

## listAccounts

Request: every account you can reach.

```json
{}
```

Response:

```json
{
  "accounts": [
    {
      "account": "accounts/pub-1234567890123456",
      "publisherId": "pub-1234567890123456",
      "displayName": "Example Media",
      "state": "READY",
      "timeZone": "Europe/Berlin",
      "premium": false,
      "pendingTasks": [],
      "createTime": "2019-04-02T09:15:00Z"
    }
  ]
}
```

## getAccountStatus

Request: the only account's status, with the last two payments.

```json
{
  "payments": 2
}
```

Response:

```json
{
  "account": {
    "account": "accounts/pub-1234567890123456",
    "publisherId": "pub-1234567890123456",
    "displayName": "Example Media",
    "state": "READY",
    "timeZone": "Europe/Berlin",
    "premium": false,
    "pendingTasks": [],
    "createTime": "2019-04-02T09:15:00Z"
  },
  "alerts": [
    {
      "type": "ads-txt-issues",
      "severity": "WARNING",
      "message": "Earnings at risk – You need to fix some ads.txt file issues to avoid severe impact to your revenue."
    }
  ],
  "policyIssues": [
    {
      "site": "blog.example.com",
      "entityType": "PAGE",
      "uri": "blog.example.com/2026/11/giveaway",
      "action": "AD_SERVING_RESTRICTED",
      "policyTopics": [
        {
          "topic": "deceptive-practices",
          "type": "POLICY"
        }
      ],
      "adRequestCount": 1840,
      "firstDetected": "2026-12-10",
      "lastDetected": "2026-12-17",
      "adClients": [
        "ca-pub-1234567890123456"
      ],
      "policyIssue": "accounts/pub-1234567890123456/policyIssues/1a2b3c"
    }
  ],
  "unpaid": [
    {
      "kind": "adsense",
      "amount": "€412.58"
    }
  ],
  "payments": [
    {
      "date": "2026-11-21",
      "amount": "€380.12"
    },
    {
      "date": "2026-10-21",
      "amount": "€355.40"
    }
  ],
  "sites": {
    "total": 3,
    "byState": {
      "READY": 2,
      "NEEDS_ATTENTION": 1
    },
    "notReady": [
      {
        "site": "accounts/pub-1234567890123456/sites/shop.example.com",
        "domain": "shop.example.com",
        "state": "NEEDS_ATTENTION",
        "autoAdsEnabled": false,
        "reportingDimensionId": "ca-pub-1234567890123456:shop.example.com"
      }
    ]
  }
}
```

## listSites

Request: the sites that need attention.

```json
{
  "state": "NEEDS_ATTENTION"
}
```

Response:

```json
{
  "account": "accounts/pub-1234567890123456",
  "sites": [
    {
      "site": "accounts/pub-1234567890123456/sites/shop.example.com",
      "domain": "shop.example.com",
      "state": "NEEDS_ATTENTION",
      "autoAdsEnabled": false,
      "reportingDimensionId": "ca-pub-1234567890123456:shop.example.com"
    }
  ]
}
```

## listAdUnits

Request: the active ad units.

```json
{
  "state": "ACTIVE"
}
```

Response:

```json
{
  "account": "accounts/pub-1234567890123456",
  "adClients": [
    {
      "adClient": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456",
      "id": "ca-pub-1234567890123456",
      "productCode": "AFC",
      "state": "READY"
    }
  ],
  "adUnits": [
    {
      "adUnit": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456/adunits/1234567890",
      "displayName": "Sidebar 300x250",
      "state": "ACTIVE",
      "type": "DISPLAY",
      "size": "300x250",
      "reportingDimensionId": "ca-pub-1234567890123456:1234567890",
      "adClient": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456"
    }
  ]
}
```

## listChannels

Request: every channel, with the ad units of each custom channel.

```json
{
  "withAdUnits": true
}
```

Response:

```json
{
  "account": "accounts/pub-1234567890123456",
  "customChannels": [
    {
      "customChannel": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456/customchannels/9876543210",
      "displayName": "Homepage",
      "active": true,
      "reportingDimensionId": "ca-pub-1234567890123456:9876543210",
      "adClient": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456",
      "adUnits": [
        {
          "adUnit": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456/adunits/1234567890",
          "displayName": "Sidebar 300x250",
          "state": "ACTIVE",
          "type": "DISPLAY",
          "size": "300x250",
          "reportingDimensionId": "ca-pub-1234567890123456:1234567890",
          "adClient": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456"
        }
      ]
    }
  ],
  "urlChannels": [
    {
      "urlChannel": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456/urlchannels/5550001",
      "uriPattern": "blog.example.com/recipes",
      "reportingDimensionId": "ca-pub-1234567890123456:5550001",
      "adClient": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456"
    }
  ]
}
```

## getAdCode

Request: the code of the ad unit named Sidebar 300x250.

```json
{
  "adUnit": "Sidebar 300x250"
}
```

Response:

```json
{
  "account": "accounts/pub-1234567890123456",
  "adUnit": "accounts/pub-1234567890123456/adclients/ca-pub-1234567890123456/adunits/1234567890",
  "adCode": "<ins class=\"adsbygoogle\" style=\"display:inline-block;width:300px;height:250px\" data-ad-client=\"ca-pub-1234567890123456\" data-ad-slot=\"1234567890\"></ins>\n<script>(adsbygoogle = window.adsbygoogle || []).push({});</script>"
}
```

## runReport

Request: last week's earnings by site, compared with the week before.

```json
{
  "dateRange": "LAST_7_DAYS",
  "dimensions": [
    "OWNED_SITE_DOMAIN_NAME"
  ],
  "metrics": [
    "ESTIMATED_EARNINGS",
    "PAGE_VIEWS",
    "PAGE_VIEWS_RPM"
  ],
  "compareTo": "previousPeriod"
}
```

Response:

```json
{
  "startDate": "2026-12-12",
  "endDate": "2026-12-18",
  "headers": [
    {
      "name": "OWNED_SITE_DOMAIN_NAME",
      "type": "DIMENSION"
    },
    {
      "name": "ESTIMATED_EARNINGS",
      "type": "METRIC_CURRENCY",
      "currencyCode": "EUR"
    },
    {
      "name": "PAGE_VIEWS",
      "type": "METRIC_TALLY"
    },
    {
      "name": "PAGE_VIEWS_RPM",
      "type": "METRIC_CURRENCY",
      "currencyCode": "EUR"
    }
  ],
  "rows": [
    {
      "OWNED_SITE_DOMAIN_NAME": "blog.example.com",
      "ESTIMATED_EARNINGS": 96.41,
      "PAGE_VIEWS": 48210,
      "PAGE_VIEWS_RPM": 2,
      "previous": {
        "ESTIMATED_EARNINGS": 88.1,
        "PAGE_VIEWS": 45020,
        "PAGE_VIEWS_RPM": 1.96
      },
      "change": {
        "ESTIMATED_EARNINGS": 8.31,
        "PAGE_VIEWS": 3190,
        "PAGE_VIEWS_RPM": 0.04
      }
    },
    {
      "OWNED_SITE_DOMAIN_NAME": "shop.example.com",
      "ESTIMATED_EARNINGS": 12.07,
      "PAGE_VIEWS": 9310,
      "PAGE_VIEWS_RPM": 1.3,
      "previous": {
        "ESTIMATED_EARNINGS": 15.5,
        "PAGE_VIEWS": 10102,
        "PAGE_VIEWS_RPM": 1.53
      },
      "change": {
        "ESTIMATED_EARNINGS": -3.43,
        "PAGE_VIEWS": -792,
        "PAGE_VIEWS_RPM": -0.23
      }
    }
  ],
  "totals": {
    "ESTIMATED_EARNINGS": 108.48,
    "PAGE_VIEWS": 57520,
    "PAGE_VIEWS_RPM": 1.89,
    "previous": {
      "ESTIMATED_EARNINGS": 103.6,
      "PAGE_VIEWS": 55122,
      "PAGE_VIEWS_RPM": 1.88
    },
    "change": {
      "ESTIMATED_EARNINGS": 4.88,
      "PAGE_VIEWS": 2398,
      "PAGE_VIEWS_RPM": 0.01
    }
  },
  "averages": {
    "ESTIMATED_EARNINGS": 54.24,
    "PAGE_VIEWS": 28760,
    "PAGE_VIEWS_RPM": 1.65
  },
  "totalMatchedRows": 2,
  "truncated": false,
  "comparedWith": {
    "startDate": "2026-12-05",
    "endDate": "2026-12-11"
  },
  "account": "accounts/pub-1234567890123456"
}
```

## runSavedReport

Request: the saved reports.

```json
{}
```

Response:

```json
{
  "account": "accounts/pub-1234567890123456",
  "savedReports": [
    {
      "report": "accounts/pub-1234567890123456/reports/sr-8f2e",
      "title": "Earnings by country"
    },
    {
      "report": "accounts/pub-1234567890123456/reports/sr-91aa",
      "title": "Ad units this month"
    }
  ]
}
```

Request: run Earnings by country for this month.

```json
{
  "report": "Earnings by country",
  "dateRange": "MONTH_TO_DATE"
}
```

Response:

```json
{
  "startDate": "2026-12-01",
  "endDate": "2026-12-18",
  "headers": [
    {
      "name": "COUNTRY_NAME",
      "type": "DIMENSION"
    },
    {
      "name": "ESTIMATED_EARNINGS",
      "type": "METRIC_CURRENCY",
      "currencyCode": "EUR"
    }
  ],
  "rows": [
    {
      "COUNTRY_NAME": "Germany",
      "ESTIMATED_EARNINGS": 140.22
    },
    {
      "COUNTRY_NAME": "United States",
      "ESTIMATED_EARNINGS": 98.65
    }
  ],
  "totals": {
    "ESTIMATED_EARNINGS": 238.87
  },
  "averages": {
    "ESTIMATED_EARNINGS": 119.44
  },
  "totalMatchedRows": 2,
  "truncated": false,
  "account": "accounts/pub-1234567890123456",
  "savedReport": {
    "report": "accounts/pub-1234567890123456/reports/sr-8f2e",
    "title": "Earnings by country"
  }
}
```
