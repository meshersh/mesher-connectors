---
name: linkedin-ads
description: "How to use the linkedin-ads connector: find your LinkedIn ad accounts, list campaigns, campaign groups and ads, create a campaign group, a campaign (budget, bid, schedule, targeting) and ads (sponsored posts or text ads), change budgets, bids, end dates and targeting, pause, resume, archive or delete, report impressions, clicks, spend and conversions by campaign, ad or demographic, find targeting values and estimate audiences and bids, with worked request/response examples for listAdAccounts, listCampaigns, listCreatives, createCampaignGroup, createCampaign, updateCampaign, setStatus, createCreative, getAdAnalytics, findTargeting and estimateAudience. Use before working on LinkedIn Ads through mesher, or when chaining its results in a workflow."
---

# LinkedIn Ads

| You want | Call | Read from the answer |
|---|---|---|
| The ad accounts you can reach, your role in each | `listAdAccounts` | `accounts[].id`, `currency`, `role` |
| An account's campaigns and campaign groups | `listCampaigns` | `campaigns[]`, `campaignGroups[]`, `nextPageToken` |
| An account's ads, their review and serving | `listCreatives` | `creatives[]` |
| A new campaign group | `createCampaignGroup` | `id` |
| A new campaign (budget, bid, schedule, targeting) | `createCampaign` | `id`, `currency` |
| To change a campaign's budget, bid, end or targeting | `updateCampaign` | `changed` |
| To pause, resume, archive or delete groups, campaigns or ads | `setStatus` | `results[]`, `failed` |
| A new ad: sponsor a post or a text ad | `createCreative` | `id` |
| Impressions, clicks, spend, conversions by campaign, ad or demographic | `getAdAnalytics` | `rows[]`, `totals`, `currency` |
| Targeting facets and their values (locations, titles...) | `findTargeting` | `facets[]` or `values[].urn` |
| Audience size and suggested bids for a targeting | `estimateAudience` | `total`, `runnable`, `suggestedBid` |

- **Accounts.** Every tool but `listAdAccounts` and `findTargeting` works on one ad
  account: `accountId` (digits or a `urn:li:sponsoredAccount` URN). Leave it out when
  you reach one account; with several, the error lists them. `role` says what you may
  do: VIEWER only reads; CREATIVE_MANAGER changes ads; CAMPAIGN_MANAGER and above
  change campaigns too.
- **Access.** The connector needs a LinkedIn app with the Advertising API. On its
  Development tier it reads every account you have a role on, but creates and
  changes only in the (at most 5) ad accounts added to the app in the Developer
  Portal: a refusal there means the account is not mapped, not that the call is
  wrong. Tokens last 60 days: on 401 `INVALID_ACCESS_TOKEN` or `EXPIRED_ACCESS_TOKEN`
  the user signs in again (or pastes a new token).
- **Structure.** Account > campaign group > campaign > creative (ad). A campaign
  needs a group; its ads must match its format (the first ad sets it for campaigns
  without one). Ids are digits; the tools take digits or URNs.
- **Money.** Amounts are in the account's currency (`currency` of
  `listAdAccounts`): `dailyBudget: 50` is 50 USD in a USD account. The tools read
  the currency themselves. Budgets and dates can sit on the account, the group and
  the campaign: the strictest wins.
- **Spending money.** `createCampaign` and `createCampaignGroup` create DRAFTs by
  default. `setStatus` `ACTIVE`, a higher budget or bid spend the user's money, and
  `PENDING_DELETION` cannot be undone: confirm these
  with the user. A campaign serves only when its group and account serve too: read
  `servingStatuses` (`RUNNABLE` serves; `BILLING_HOLD`, `CAMPAIGN_GROUP_STATUS_HOLD`,
  `CAMPAIGN_AUDIENCE_COUNT_HOLD`... say why not).
- **Targeting.** `include` is a list of groups the member must all match; inside a
  group, any value of any facet matches. `exclude` removes members matching any
  value. Keys are facet names (`locations`, `profileLocations`, `seniorities`,
  `industries`, `titles`, `skills`, `employers`, `staffCountRanges`, `jobFunctions`,
  `ageRanges`, `genders`, `degrees`, `fieldsOfStudy`, `schools`, `memberBehaviors`,
  `interfaceLocales`...) or their `urn:li:adTargetingFacet:` URNs; values are URNs
  from `findTargeting`. Use `locations` or `profileLocations`, not both. Campaigns
  need an `interfaceLocales` group: the tools add one from `locale` when it is
  missing. An audience needs at least 300 members (`estimateAudience` `runnable`).
  Show users LinkedIn's notice: LinkedIn tools may not be used to discriminate
  based on personal characteristics such as gender, age, race or ethnicity.
- **Political ads.** `createCampaign` declares the ads are not political advertising
  (`politicalIntent: NOT_POLITICAL`) unless `political: true`. Ask the user when the
  campaign targets the EU and its content could be political.
- **Bidding.** `optimizationTargetType` NONE (the default) bids `bid` per
  `costType` unit: with a bid of 0 the campaign does not deliver. MAX_CLICK,
  MAX_IMPRESSION, MAX_CONVERSION, MAX_LEAD... bid automatically (`bid` can stay 0);
  TARGET_COST_* and CAP_COST_* use `bid` as the target or cap. `estimateAudience`
  with a `campaignType` suggests a bid and daily budget limits.
- **Reports.** `getAdAnalytics` takes 1 to 3 `pivots` (a MEMBER_ pivot only alone),
  `start`/`end` days (UTC, inclusive) and up to 18 `metrics`. Rows without activity
  are left out, and an account you cannot read answers no rows rather than an
  error. `names` resolves campaign, group and account URNs. `totals` sums additive
  metrics and adds `ctr` (clicks / impressions), `cpc` and `cpm` (in `currency`).
  Member (demographic) rows are approximate, lag 24-48 hours, drop values under 3
  events and keep 2 years; take totals from a non-member pivot.
- **Paging.** `listCampaigns` and `listCreatives` answer `nextPageToken` when more
  are left: pass it back as `pageToken` with the same filters.
- **Errors** quote LinkedIn: `LinkedIn answered 400: /Campaign/totalBudget/amount
  cannot be set to 10; it cannot be lower than /Campaign/dailyBudget/amount 50`. A
  404 on an account you can see usually means a missing role or an unmapped
  account.

## Tools

### listAdAccounts

List the LinkedIn ad accounts you can reach, with their currency, status and your role in each. Start here: every other tool works on one account. VIEWER can only read.

Request:

```json
{}
```

Response:

```json
{
  "count": 1,
  "accounts": [
    {
      "id": "512345678",
      "name": "Example Bakery Ads",
      "currency": "USD",
      "status": "ACTIVE",
      "type": "BUSINESS",
      "test": false,
      "servingStatuses": [
        "RUNNABLE"
      ],
      "reference": "urn:li:organization:2414183",
      "role": "ACCOUNT_MANAGER"
    }
  ]
}
```

Request:

```json
{
  "statuses": [
    "ACTIVE"
  ],
  "test": false
}
```

### listCampaigns

List an ad account's campaigns, with budgets, bids, schedule and serving status, and its campaign groups. Ids come back as digits: pass them to updateCampaign, setStatus, createCreative and getAdAnalytics. Times are UTC.

Request:

```json
{}
```

Response:

```json
{
  "accountId": "512345678",
  "count": 1,
  "campaigns": [
    {
      "id": "701234567",
      "name": "Winter menu - Berlin",
      "status": "ACTIVE",
      "type": "SPONSORED_UPDATES",
      "campaignGroupId": "615432109",
      "campaignGroupName": "Winter 2027",
      "objectiveType": "WEBSITE_VISIT",
      "costType": "CPM",
      "optimizationTargetType": "MAX_CLICK",
      "dailyBudget": {
        "amount": "50",
        "currency": "USD"
      },
      "bid": {
        "amount": "0",
        "currency": "USD"
      },
      "start": "2027-01-05T00:00:00Z",
      "servingStatuses": [
        "RUNNABLE"
      ],
      "format": "SINGLE_VIDEO",
      "locale": "en_US",
      "test": false
    }
  ],
  "campaignGroups": [
    {
      "id": "615432109",
      "name": "Winter 2027",
      "status": "ACTIVE",
      "totalBudget": {
        "amount": "3000",
        "currency": "USD"
      },
      "start": "2027-01-01T00:00:00Z",
      "end": "2027-03-01T00:00:00Z",
      "servingStatuses": [
        "RUNNABLE"
      ],
      "test": false
    }
  ]
}
```

Request:

```json
{
  "accountId": "512345678",
  "statuses": [
    "ACTIVE",
    "PAUSED"
  ],
  "types": [
    "SPONSORED_UPDATES"
  ]
}
```

### listCreatives

List an ad account's creatives (ads), with their status, review and why they are not serving. A creative can be ACTIVE and still not serve: read isServing, review and servingHoldReasons.

Request:

```json
{
  "campaignIds": [
    "701234567"
  ]
}
```

Response:

```json
{
  "accountId": "512345678",
  "count": 1,
  "creatives": [
    {
      "id": "801234567",
      "urn": "urn:li:sponsoredCreative:801234567",
      "name": "Stollen video",
      "campaignId": "701234567",
      "status": "ACTIVE",
      "isServing": true,
      "review": "APPROVED",
      "content": {
        "reference": "urn:li:ugcPost:7140000000000000000"
      },
      "createdAt": "2027-01-04T10:15:00Z",
      "lastModifiedAt": "2027-01-04T10:15:00Z"
    }
  ]
}
```

Request:

```json
{
  "accountId": "512345678",
  "statuses": [
    "ACTIVE"
  ]
}
```

### createCampaignGroup

Create a campaign group (DRAFT unless you say ACTIVE), with an optional total budget and schedule. Every campaign needs a group. Activate it with setStatus.

Request:

```json
{
  "name": "Winter 2027",
  "start": "2027-01-01",
  "end": "2027-03-01",
  "totalBudget": 3000
}
```

Response:

```json
{
  "id": "615432109",
  "urn": "urn:li:sponsoredCampaignGroup:615432109",
  "accountId": "512345678",
  "name": "Winter 2027",
  "status": "DRAFT"
}
```

### createCampaign

Create a campaign in a campaign group with its budget, bid, schedule and targeting, as a DRAFT unless you say otherwise. Amounts are in the account's currency, which the tool reads. Check the audience with estimateAudience first (at least 300 members). Then add ads with createCreative and activate with setStatus.

Request:

```json
{
  "campaignGroupId": "615432109",
  "name": "Winter menu - Berlin",
  "objectiveType": "WEBSITE_VISIT",
  "optimizationTargetType": "MAX_CLICK",
  "dailyBudget": 50,
  "start": "2027-01-05",
  "targeting": {
    "include": [
      {
        "locations": [
          "urn:li:geo:103035651"
        ]
      },
      {
        "seniorities": [
          "urn:li:seniority:4",
          "urn:li:seniority:5"
        ]
      }
    ],
    "exclude": {
      "seniorities": [
        "urn:li:seniority:3"
      ]
    }
  }
}
```

Response:

```json
{
  "id": "701234567",
  "urn": "urn:li:sponsoredCampaign:701234567",
  "accountId": "512345678",
  "name": "Winter menu - Berlin",
  "status": "DRAFT",
  "currency": "USD"
}
```

### updateCampaign

Change a campaign's name, daily or total budget, bid, end date or targeting. Raising a budget or bid spends more of the user's money: confirm first. Pause, resume, archive or delete with setStatus.

Request:

```json
{
  "campaignId": "701234567",
  "dailyBudget": 80,
  "bid": "6.50"
}
```

Response:

```json
{
  "id": "701234567",
  "accountId": "512345678",
  "changed": [
    "dailyBudget",
    "unitCost"
  ]
}
```

Request:

```json
{
  "campaignId": "701234567",
  "totalBudget": null,
  "end": "2027-02-28"
}
```

### setStatus

Set the status of campaign groups, campaigns or creatives: pause, resume (ACTIVE), archive or delete (PENDING_DELETION). Each item is changed on its own: one refusal does not stop the rest (read results). ACTIVE spends money; PENDING_DELETION cannot be undone. A creative in review cannot be paused.

Request:

```json
{
  "status": "PAUSED",
  "campaignIds": [
    "701234567"
  ]
}
```

Response:

```json
{
  "accountId": "512345678",
  "status": "PAUSED",
  "changed": 1,
  "failed": 0,
  "results": [
    {
      "kind": "campaign",
      "id": "701234567",
      "ok": true
    }
  ]
}
```

Request:

```json
{
  "status": "ACTIVE",
  "campaignGroupIds": [
    "615432109"
  ],
  "creativeIds": [
    "801234567"
  ]
}
```

### createCreative

Create an ad in a campaign: sponsor an existing post (postUrn) or write a text ad. Give postUrn or textAd. A campaign holds at most 15 active ads.

Request:

```json
{
  "campaignId": "701234567",
  "postUrn": "urn:li:ugcPost:7140000000000000000",
  "name": "Stollen video"
}
```

Response:

```json
{
  "id": "801234567",
  "urn": "urn:li:sponsoredCreative:801234567",
  "accountId": "512345678",
  "campaignId": "701234567",
  "status": "ACTIVE"
}
```

Request:

```json
{
  "campaignId": "701234999",
  "textAd": {
    "headline": "Fresh stollen daily",
    "description": "Order online, pick up warm in Berlin-Mitte.",
    "landingPage": "https://examplebakery.test/stollen"
  }
}
```

### getAdAnalytics

Report impressions, clicks, spend, conversions and other metrics by campaign, creative, group, account or member demographics, over a date range. Rows with no activity are left out. Member (demographic) metrics are approximate, lag 24-48 hours and drop values under 3 events. At most 15,000 rows: narrow the dates or use a coarser granularity.

Request:

```json
{
  "start": "2027-01-01",
  "end": "2027-01-31"
}
```

Response:

```json
{
  "accountId": "512345678",
  "currency": "USD",
  "start": "2027-01-01",
  "end": "2027-01-31",
  "pivots": [
    "CAMPAIGN"
  ],
  "count": 1,
  "rows": [
    {
      "start": "2027-01-05",
      "end": "2027-01-31",
      "pivotValues": [
        "urn:li:sponsoredCampaign:701234567"
      ],
      "names": [
        "Winter menu - Berlin"
      ],
      "impressions": 54494,
      "clicks": 177,
      "costInLocalCurrency": "1342.17",
      "landingPageClicks": 160,
      "totalEngagements": 412,
      "externalWebsiteConversions": 12,
      "oneClickLeads": 0
    }
  ],
  "totals": {
    "impressions": 54494,
    "clicks": 177,
    "costInLocalCurrency": 1342.17,
    "landingPageClicks": 160,
    "totalEngagements": 412,
    "externalWebsiteConversions": 12,
    "oneClickLeads": 0,
    "ctr": 0.003248,
    "cpc": 7.5829,
    "cpm": 24.6297
  }
}
```

Request:

```json
{
  "accountId": "512345678",
  "start": "2027-01-01",
  "pivots": [
    "CREATIVE"
  ],
  "timeGranularity": "DAILY",
  "campaignIds": [
    "701234567"
  ],
  "metrics": [
    "impressions",
    "clicks",
    "costInLocalCurrency",
    "videoViews"
  ]
}
```

### findTargeting

List the targeting facets, or find a facet's values (locations, titles, industries, skills...) by name. Facets whose finders lack AD_TARGETING_FACET (locations, titles, employers, skills, schools...) need a query.

Request:

```json
{}
```

Response:

```json
{
  "facet": "urn:li:adTargetingFacet:locations",
  "count": 2,
  "values": [
    {
      "urn": "urn:li:geo:103035651",
      "name": "Berlin, Germany"
    },
    {
      "urn": "urn:li:geo:106967730",
      "name": "Berlin Metropolitan Area"
    }
  ]
}
```

Request:

```json
{
  "facet": "locations",
  "query": "berlin"
}
```

Request:

```json
{
  "facet": "seniorities"
}
```

### estimateAudience

Estimate how many members a targeting reaches, and with a campaign type the suggested bid and daily budget limits. LinkedIn tools may not be used to discriminate based on personal characteristics such as gender, age, race or ethnicity.

Request:

```json
{
  "targeting": {
    "include": [
      {
        "locations": [
          "urn:li:geo:103035651"
        ]
      },
      {
        "seniorities": [
          "urn:li:seniority:4",
          "urn:li:seniority:5"
        ]
      }
    ]
  },
  "campaignType": "SPONSORED_UPDATES",
  "dailyBudget": 50
}
```

Response:

```json
{
  "total": 170000,
  "active": 0,
  "runnable": true,
  "currency": "USD",
  "suggestedBid": {
    "min": "18.20",
    "default": "24.50",
    "max": "31.75"
  },
  "bidLimits": {
    "min": "2",
    "max": "200.0"
  },
  "dailyBudgetLimits": {
    "min": "10.00",
    "default": "25.00",
    "max": "1000000.00"
  }
}
```
