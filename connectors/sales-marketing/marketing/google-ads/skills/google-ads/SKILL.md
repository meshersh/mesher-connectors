---
name: google-ads
description: "How to use the google-ads connector: find the accounts you can reach, report on campaigns, ad groups, ads, keywords and search terms, run GAQL, pause, enable, rename or rebudget campaigns, add, pause, rebid or remove keywords and negatives, get keyword ideas, create a paused search campaign and send any other mutate, with worked request/response examples for listAccounts, query, performanceReport, updateCampaign, manageKeywords, keywordIdeas, createSearchCampaign and mutate. Use before working on Google Ads through mesher, or when chaining its results in a workflow."
---

# Google Ads

| You want | Call | Read from the answer |
|---|---|---|
| The accounts you can work on | `listAccounts` | `accounts[].customerId`, `currencyCode`, `loginCustomerId` |
| Spend, clicks and conversions by campaign, ad group, ad, keyword or search term | `performanceReport` | `rows[]`, `totals`, `currencyCode` |
| Any other data (settings, bids, policy status, assets...) | `query` with GAQL | `rows[]` |
| To pause, enable, remove, rename or rebudget a campaign | `updateCampaign` | `before`, `after` |
| To add, pause, rebid or remove keywords, or exclude search terms | `manageKeywords` | `results[]`, `failed` |
| New keywords with search volumes and bids | `keywordIdeas` | `ideas[]` |
| A new search campaign, ready to enable | `createSearchCampaign`, then `updateCampaign` `status: ENABLED` | `campaignId` |
| Any other change (ads, ad groups, bids, assets) | `mutate` | `resourceNames`, `errors` |

- **Accounts.** Every tool but `listAccounts` works on one account: `customerId`
  (digits, dashes are fine), else the `customer_id` input. A manager account
  (`manager: true`) holds no campaigns: work on its clients. An account
  `listAccounts` found below a manager has `loginCustomerId`: pass it with
  the call (or set the `login_customer_id` input). `listAccounts` goes one
  level below each manager by default; `depth` goes deeper.
- **Money.** `performanceReport`, `updateCampaign`, `manageKeywords`,
  `keywordIdeas` and `createSearchCampaign` take and give amounts in the
  account's currency (`currencyCode`): `dailyBudget: 50` is 50 EUR in a EUR
  account. `query` and `mutate` speak the API's micros: 1,000,000 micros are
  one unit (`costMicros: "251340000"` is 251.34).
- **Check first.** Every change takes `validateOnly: true`: the API checks it
  and changes nothing. Changes are atomic (all or nothing) unless
  `partialFailure: true` (`manageKeywords`, `mutate`), which makes the valid
  ones and reports each failure.
- **Spending money.** `status: ENABLED` and a higher `dailyBudget` spend the
  user's money; `status: REMOVED` and keyword `remove` cannot be undone
  (pause instead when unsure). Confirm such changes with the user.
  `createSearchCampaign` always creates the campaign paused.
- **Reports.** `level` picks the rows; `dateRange` takes TODAY, YESTERDAY,
  LAST_7_DAYS, LAST_14_DAYS, LAST_30_DAYS (the default), LAST_BUSINESS_WEEK,
  LAST_WEEK_MON_SUN, LAST_WEEK_SUN_SAT, THIS_WEEK_MON_TODAY,
  THIS_WEEK_SUN_TODAY, THIS_MONTH or LAST_MONTH; or give `startDate` and
  `endDate`. Dates are in the account's time zone. `campaignIds`,
  `adGroupIds` and `status` filter; `segmentByDate` adds a row per day.
  With `segmentByDate` the API leaves out days whose metrics are all zero;
  without it, a campaign with no traffic can come back with zeros. The
  answer's `query` is the GAQL it ran: start from it to write your own.
- **GAQL.** `SELECT` fields `FROM` one resource, `WHERE` conditions joined by
  `AND`, `ORDER BY`, `LIMIT`. Field names are snake_case in the query and
  come back camelCase in `rows` (`metrics.cost_micros` is
  `metrics.costMicros`); int64 values come as strings and fields at their
  default (0, false) are left out. Strings take single quotes:
  `campaign.status = 'ENABLED'`. Google's Query Builder lists the fields of
  each resource: https://developers.google.com/google-ads/api/fields/v26/overview_query_builder
- **Keywords.** A keyword's id is `criterionId` (the `keyword` level of
  `performanceReport` gives it, with `adGroupId`). Text is at most 80
  characters and 10 words. Negative keywords exclude search terms: from the
  `search_term` report, add the wasteful ones with `addNegatives`.
- **Keyword ideas.** Seed with `keywords` (up to 20), a `url`, both, or a
  whole `site`. `language` and `geoTargets` take ids: 1000 English, 1001
  German, 1002 French, 1003 Spanish; 2840 United States, 2826 United
  Kingdom, 2276 Germany, 2250 France (query `geo_target_constant` and
  `language_constant` for others). A project with Explorer access cannot
  use it.
- **Access.** A project with Test access reaches only test accounts; with
  Explorer access, production accounts but not keyword ideas. A refusal
  quotes each error the API gives, with its code and field, such as
  `Too low. (rangeError.TOO_LOW at operations[0].create.amount_micros)`.

## listAccounts

Request:

```json
{}
```

Response:

```json
{
  "accounts": [
    { "customerId": "9876543210", "descriptiveName": "Acme Agency MCC", "currencyCode": "USD", "timeZone": "America/New_York",
      "manager": true, "testAccount": false, "status": "ENABLED", "hidden": false, "level": 0 },
    { "customerId": "1234567890", "descriptiveName": "Acme Shoes", "currencyCode": "EUR", "timeZone": "Europe/Berlin",
      "manager": false, "testAccount": false, "status": "ENABLED", "hidden": false, "level": 1, "loginCustomerId": "9876543210" },
    { "customerId": "5555555555",
      "error": "Google Ads answered 403: The customer account can't be accessed because it is not yet enabled or has been deactivated. (authorizationError.CUSTOMER_NOT_ENABLED)" }
  ]
}
```

Work on Acme Shoes with `"customerId": "1234567890", "loginCustomerId": "9876543210"`.

## performanceReport

Request: the enabled keywords of one campaign in November, by conversions.

```json
{
  "customerId": "1234567890", "loginCustomerId": "9876543210",
  "level": "keyword", "startDate": "2026-11-01", "endDate": "2026-11-30",
  "campaignIds": ["111222333"], "status": ["ENABLED"], "orderBy": "conversions", "limit": 2
}
```

Response:

```json
{
  "customerId": "1234567890",
  "currencyCode": "EUR",
  "level": "keyword",
  "dateRange": "2026-11-01 to 2026-11-30",
  "rows": [
    { "campaignId": "111222333", "campaignName": "Shoes - Search", "adGroupId": "555666777", "adGroupName": "Trail",
      "criterionId": "9988776655", "keyword": "trail running shoes", "matchType": "PHRASE", "keywordStatus": "ENABLED",
      "impressions": 5210, "clicks": 188, "ctr": 0.036084, "averageCpc": 0.54, "cost": 101.52,
      "conversions": 14.0, "conversionsValue": 1120.0, "costPerConversion": 7.251429 },
    { "campaignId": "111222333", "campaignName": "Shoes - Search", "adGroupId": "555666777", "adGroupName": "Trail",
      "criterionId": "9988770000", "keyword": "running shoes", "matchType": "BROAD", "keywordStatus": "ENABLED",
      "impressions": 9120, "clicks": 160, "ctr": 0.017544, "averageCpc": 0.71, "cost": 113.6,
      "conversions": 2.0, "conversionsValue": 140.0, "costPerConversion": 56.8 }
  ],
  "rowCount": 2,
  "totalRows": 14,
  "truncated": true,
  "totals": { "impressions": 18342, "clicks": 412, "ctr": 0.02246, "averageCpc": 0.61, "cost": 251.34,
              "conversions": 23.0, "conversionsValue": 1840.5, "costPerConversion": 10.927826 },
  "query": "SELECT campaign.id, campaign.name, ad_group.id, ad_group.name, ad_group_criterion.criterion_id, ad_group_criterion.keyword.text, ad_group_criterion.keyword.match_type, ad_group_criterion.status, customer.currency_code, metrics.impressions, metrics.clicks, metrics.ctr, metrics.average_cpc, metrics.cost_micros, metrics.conversions, metrics.conversions_value, metrics.cost_per_conversion FROM keyword_view WHERE segments.date BETWEEN '2026-11-01' AND '2026-11-30' AND campaign.id IN (111222333) AND ad_group_criterion.status IN ('ENABLED') ORDER BY metrics.conversions DESC LIMIT 2"
}
```

`truncated` with `totalRows: 14`: raise `limit` to see them all. `totals`
cover every matching row.

## query

Request: the ad groups of a campaign and their bids.

```json
{
  "customerId": "1234567890",
  "query": "SELECT ad_group.id, ad_group.name, ad_group.status, ad_group.cpc_bid_micros FROM ad_group WHERE campaign.id = 111222333 AND ad_group.status != 'REMOVED'"
}
```

Response:

```json
{
  "customerId": "1234567890",
  "rows": [
    { "adGroup": { "resourceName": "customers/1234567890/adGroups/555666777", "id": "555666777", "name": "Trail", "status": "ENABLED", "cpcBidMicros": "700000" } },
    { "adGroup": { "resourceName": "customers/1234567890/adGroups/555666888", "id": "555666888", "name": "Road", "status": "PAUSED", "cpcBidMicros": "500000" } }
  ],
  "rowCount": 2,
  "fieldMask": "adGroup.id,adGroup.name,adGroup.status,adGroup.cpcBidMicros",
  "truncated": false
}
```

`maxRows` (default 1000, at most 50,000) caps the rows; `returnTotalResultsCount`
adds `totalResultsCount`, `returnSummaryRow` adds `summaryRow` (metrics over
every row).

## updateCampaign

Request: pause a campaign and lower its budget to 30 a day, checking first.

```json
{ "customerId": "1234567890", "campaignId": "111222333", "status": "PAUSED", "dailyBudget": 30, "validateOnly": true }
```

Response:

```json
{
  "customerId": "1234567890",
  "campaignId": "111222333",
  "resourceName": "customers/1234567890/campaigns/111222333",
  "validateOnly": true,
  "currencyCode": "EUR",
  "budgetResourceName": "customers/1234567890/campaignBudgets/777888999",
  "before": { "name": "Shoes - Search", "status": "ENABLED", "dailyBudget": 50.0 },
  "after": { "name": "Shoes - Search", "status": "PAUSED", "dailyBudget": 30.0 }
}
```

Send it again without `validateOnly` to make the change. A budget other
campaigns share is refused unless `changeSharedBudget: true` (it changes for
all of them). `status: REMOVED` takes no other change.

## manageKeywords

Request: add two keywords to an ad group, pause a third and exclude "free" in
the campaign, making whatever is valid.

```json
{
  "customerId": "1234567890",
  "adGroupId": "555666777",
  "campaignId": "111222333",
  "add": [
    { "text": "trail running shoes", "matchType": "EXACT", "cpcBid": 0.8 },
    { "text": "waterproof trail shoes", "matchType": "PHRASE" }
  ],
  "update": [{ "criterionId": "9988770000", "status": "PAUSED" }],
  "addNegatives": [{ "text": "free", "matchType": "BROAD" }],
  "partialFailure": true
}
```

Response:

```json
{
  "customerId": "1234567890",
  "validateOnly": false,
  "succeeded": 3,
  "failed": 1,
  "results": [
    { "action": "add", "text": "trail running shoes", "matchType": "EXACT", "adGroupId": "555666777",
      "error": "Keyword already exists. (criterionError.KEYWORD_ALREADY_EXISTS at mutate_operations[0].ad_group_criterion_operation.create)" },
    { "action": "add", "text": "waterproof trail shoes", "matchType": "PHRASE", "adGroupId": "555666777",
      "criterionId": "9988771111", "resourceName": "customers/1234567890/adGroupCriteria/555666777~9988771111" },
    { "action": "update", "adGroupId": "555666777", "criterionId": "9988770000",
      "resourceName": "customers/1234567890/adGroupCriteria/555666777~9988770000" },
    { "action": "addNegative", "text": "free", "matchType": "BROAD", "campaignId": "111222333",
      "criterionId": "1122334455", "resourceName": "customers/1234567890/campaignCriteria/111222333~1122334455" }
  ]
}
```

`remove: [{ "criterionId": "…" }]` removes keywords for good. Each entry may
name its own `adGroupId` (and a negative its `campaignId`, or an `adGroupId`
to exclude in that ad group only).

## keywordIdeas

Request:

```json
{ "customerId": "1234567890", "keywords": ["trail running shoes"], "language": "1000", "geoTargets": ["2840"], "limit": 2 }
```

Response:

```json
{
  "customerId": "1234567890",
  "currencyCode": "USD",
  "ideas": [
    { "text": "trail running shoes", "avgMonthlySearches": 74000, "competition": "HIGH", "competitionIndex": 100,
      "lowTopOfPageBid": 0.93, "highTopOfPageBid": 2.87, "averageCpc": 1.42 },
    { "text": "best trail running shoes", "avgMonthlySearches": 22200, "competition": "HIGH", "competitionIndex": 87,
      "lowTopOfPageBid": 0.71, "highTopOfPageBid": 2.05 }
  ],
  "totalSize": 1873
}
```

Bids are the 20th and 80th percentile of what top-of-page ads paid, in the
account's currency; a metric Google lacks is absent.

## createSearchCampaign

Request: check a whole campaign, then send it again without `validateOnly`.

```json
{
  "customerId": "1234567890",
  "name": "Trail shoes - Search",
  "dailyBudget": 40,
  "containsEuPoliticalAdvertising": false,
  "bidding": "MAXIMIZE_CLICKS",
  "maxCpc": 1.5,
  "locations": ["2840"],
  "languages": ["1000"],
  "keywords": [
    { "text": "trail running shoes", "matchType": "PHRASE" },
    { "text": "trail shoes", "matchType": "EXACT" }
  ],
  "ad": {
    "finalUrl": "https://www.example.com/shoes/trail",
    "headlines": ["Trail Running Shoes", "Grip On Any Terrain", "Free Returns"],
    "descriptions": ["Lightweight trail shoes built for mud, rock and miles.", "Order today, free delivery over $50."],
    "path1": "shoes",
    "path2": "trail"
  },
  "validateOnly": true
}
```

Response (with `validateOnly`):

```json
{ "customerId": "1234567890", "validateOnly": true, "status": "PAUSED", "keywordResourceNames": [], "operations": 8 }
```

Response (created):

```json
{
  "customerId": "1234567890",
  "validateOnly": false,
  "status": "PAUSED",
  "campaignId": "222333444",
  "campaignResourceName": "customers/1234567890/campaigns/222333444",
  "budgetResourceName": "customers/1234567890/campaignBudgets/888999000",
  "adGroupId": "666777888",
  "adGroupResourceName": "customers/1234567890/adGroups/666777888",
  "keywordResourceNames": [
    "customers/1234567890/adGroupCriteria/666777888~1112223334",
    "customers/1234567890/adGroupCriteria/666777888~1112223335"
  ],
  "adResourceName": "customers/1234567890/adGroupAds/666777888~777888999000",
  "operations": 8
}
```

The campaign is paused: when the user agrees, `updateCampaign` with
`"campaignId": "222333444", "status": "ENABLED"` starts it. `bidding` is
MAXIMIZE_CLICKS (with an optional `maxCpc` cap), MAXIMIZE_CONVERSIONS (needs
conversion tracking; optional `targetCpa`) or MANUAL_CPC (`maxCpc` is the
ad group's bid). Without `locations` and `languages` it targets everywhere.

## mutate

Request: pause an ad and raise an ad group's bid to 0.75 (micros here), in
one atomic change.

```json
{
  "customerId": "1234567890",
  "operations": [
    { "adGroupAdOperation": { "update": { "resourceName": "customers/1234567890/adGroupAds/555666777~123456789012", "status": "PAUSED" }, "updateMask": "status" } },
    { "adGroupOperation": { "update": { "resourceName": "customers/1234567890/adGroups/555666777", "cpcBidMicros": "750000" }, "updateMask": "cpcBidMicros" } }
  ]
}
```

Response:

```json
{
  "customerId": "1234567890",
  "validateOnly": false,
  "results": [
    { "adGroupAdResult": { "resourceName": "customers/1234567890/adGroupAds/555666777~123456789012" } },
    { "adGroupResult": { "resourceName": "customers/1234567890/adGroups/555666777" } }
  ],
  "resourceNames": [
    "customers/1234567890/adGroupAds/555666777~123456789012",
    "customers/1234567890/adGroups/555666777"
  ],
  "errors": []
}
```

Operations are `MutateOperation`s
(https://developers.google.com/google-ads/api/reference/rpc/v26/MutateOperation)
in REST's camelCase JSON:
`<resource>Operation` with `create`, `update` plus `updateMask` (camelCase
field names) or `remove` (a resource name). A negative id names what an
earlier operation in the same call creates (`customers/1234567890/adGroups/-1`).
With `partialFailure: true`, a failed operation's result is `{}` and its
errors are in `errors` with its `operationIndex`.
