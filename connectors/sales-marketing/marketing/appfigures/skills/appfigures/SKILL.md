---
name: appfigures
description: "How to use the appfigures connector: find your apps and any app in the stores, report sales, downloads, revenue, subscriptions, ad revenue and spend, payments, estimates, usage and ratings by product, country and date, read and answer store reviews, follow category and keyword ranks, top charts and featured placements, track or hide products and mark events on the charts, with worked request/response examples for getAccount, listProducts, findProducts, updateProduct, getReport, listReviews, replyToReview, getRanks, getTopCharts, getKeywordRanks, getFeatured and manageEvents. Use before working on Appfigures through mesher, or when chaining its results in a workflow."
---

# Appfigures

| You want | Call | Read from the answer |
|---|---|---|
| Who the token is, requests left today, currency, plan, linked store accounts | `getAccount` | `usage`, `settings.currency`, `storeAccounts[]` |
| Your apps and their Appfigures product ids | `listProducts` | `products[].productId`, `store`, `storeId` |
| Any app by Appfigures id, Apple id or package name, or by name | `findProducts` | `products[]` (`details`, `categories`, `sdks` when asked) |
| A competitor's listing, categories and installed SDKs | `findProducts` with `details` and `includeSdks` | `products[0].details`, `sdks[]` |
| Downloads, updates, revenue, returns, uninstalls by day, app or country | `getReport` `sales` | `rows[].group`, `rows[].metrics.downloads`, `revenue` |
| Revenue by source (app sales, in-app, subscriptions, ads) | `getReport` `revenue` | `metrics.total`, `iap`, `subscriptions`, `ads` |
| Active subscriptions, MRR, churn, trials and conversions | `getReport` `subscriptions` | `metrics.mrr`, `churn`, `active_subscriptions` |
| Ad revenue from the networks you publish on (AdMob…) | `getReport` `adRevenue`, `groupBy` `network` | `metrics.revenue`, `impressions`, `ecpm` |
| What your campaigns cost (installs, CPI, CTR) | `getReport` `adSpend` | `metrics.cost`, `installs`, `cpa` |
| What the stores will pay you | `getReport` `payments` | `metrics.revenue`, `estimated_revenue` |
| Any app's estimated downloads and revenue | `getReport` `estimates` with `products` | `metrics.downloads`, `revenue` |
| Sessions, active devices, crashes from analytics networks | `getReport` `usage` | `rows[].group.network`, `metrics` |
| Average rating and new ratings by star over a period | `getReport` `ratings` | `metrics.average`, `new`, `breakdown` |
| Recent (bad) reviews, unanswered ones, reviews of a version | `listReviews` with `stars`, `responded`, `versions` | `reviews[]`, `total` |
| How reviews split by stars, version, country | `listReviews` with `includeCounts` | `counts` |
| To answer a review, or take the answer back | `replyToReview` | `queued` |
| Where apps rank in their category charts, by day or hour | `getRanks` | `series[].position`, `delta`, `positions` |
| Who tops a category chart now | `getTopCharts` | `apps[].rank`, `name`, `productId` |
| Where your app ranks for its tracked search keywords | `getKeywordRanks` | `keywords[]`, `summary` |
| Where an app was featured by the stores | `getFeatured` with `productId` | `placements[]` |
| To stop importing an app, or hide it | `updateProduct` | `active`, `hidden` |
| To mark a launch, sale or outage on the charts | `manageEvents` `create` | `event.eventId` |

- **Products.** Appfigures gives every app and in-app purchase its own
  product id (a number such as `280402920612`), the same for every
  Appfigures user; the store's id (Apple id, package name) is `storeId`.
  One app on iOS and Android is two products. `listProducts` lists yours;
  `findProducts` finds any (`storeId` with `store`, or `query`). Reports
  and reviews default to all your active apps.
- **Dates.** `YYYY-MM-DD`, `today`, `yesterday`, `NdaysAgo` or `-N` (N days
  ago), counted in UTC. `getReport` and `listReviews` also pass Appfigures'
  own offsets through (`-2w` two weeks ago, `w` last week, `-1m`, `-1y`).
  Without `start` and `end`, a report covers all the data there is
  (all-time totals). Ranks are in US Eastern Time unless `timeZone` says
  otherwise; money is in the user's currency (`getAccount`).
- **Reports.** `getReport` returns `rows`, one per leaf of the breakdown:
  `group` names its product (with `productName`), country (with
  `countryName`), date, store or network, and `metrics` holds the figures
  under Appfigures' names (money as numbers). With no `groupBy` there is one
  row of totals. `groupBy` lists breakdowns outermost first; `granularity`
  groups dates by week, month or year. `rowCount` counts every row and
  `maxRows` (default 1000) caps what comes back. Daily sales cover at most
  30 days per request, weekly 365. `financial` sales are monthly and may
  be grouped by `state` (US and Canada, Apple only).
- **Reviews.** `listReviews` pages with `page` and `count` (up to 500);
  `stars` are numbers. `hasResponse` only counts replies sent through
  Appfigures. A reply is public on the store: show the user the text and
  get a yes before `replyToReview`. Google Play replies are at most 350
  characters.
- **Public data.** Reviews, ranks, ratings, featured, top charts, searches
  and estimates of apps you do not own need the Public Data add-on and cost
  credits (ranks 10, reviews 3, `details` 5 more); a free account needs it
  even for its own apps. A 403 says when it is missing.
- **Limits.** 1,000 requests a day per account (100 on free and trial
  plans), reset at 00:00 UTC; `getAccount` shows `usedToday`. Each tool
  call is one request, except `getAccount` (three), `listReviews` with
  `includeCounts` (two), `findProducts` with `includeSdks` (one more per
  app), `getTopCharts` with a category name (one more), `updateProduct`
  with only one setting and `manageEvents` `update` (one more read each).
  Over the limit Appfigures answers 420.
- **Errors.** Every refusal quotes Appfigures: `Appfigures answered 401:
  AccessToken invalid` (sign in again), `403: …` (a scope the token's API
  client lacks, viewer permissions, or no Public Data add-on), `404` (an id
  that is not there, or an app you cannot see), `420: Chill Out!: used 1000
  of 1000 daily requests`.

## Tools

## getAccount

Who the token signs in as, today's API requests against the daily limit, the user's currency, time zone and role, the account's plan, and the linked store accounts.

Check who the token is, how many of the day's requests are left, and which store accounts feed the data:

```json
{}
```

Answer:

```json
{
  "user": {
    "userId": 1980123,
    "name": "Marshal E.",
    "email": "marshal@example.com"
  },
  "usage": {
    "usedToday": 125,
    "dailyLimit": 1000
  },
  "settings": {
    "role": "admin",
    "isOwner": true,
    "currency": "USD",
    "timezone": "Eastern Standard Time",
    "region": "US",
    "dateFormat": "MM/dd/yy"
  },
  "account": {
    "accountId": 42,
    "company": "Consolidated Fob",
    "plan": "premium"
  },
  "storeAccounts": [
    {
      "storeAccountId": 50956,
      "nickname": "Main App Store Connect",
      "username": "dev@example.com",
      "store": "apple",
      "autoImport": true
    },
    {
      "storeAccountId": 31174,
      "nickname": "Android apps",
      "username": "android@example.com",
      "store": "google_play",
      "autoImport": true
    }
  ]
}
```

## listProducts

The apps your Appfigures account tracks, its own and those shared with it, with their Appfigures product ids; optionally one store's, matching text, inactive ones or in-app purchases too.

List the apps the account tracks, to get their product ids:

```json
{}
```

Answer:

```json
{
  "count": 2,
  "products": [
    {
      "productId": 280402920612,
      "name": "Fob Finder Pro",
      "developer": "Consolidated Fob",
      "store": "apple",
      "type": "app",
      "storeId": "300101010",
      "version": "4.2",
      "releaseDate": "2019-11-15T05:00:00",
      "updatedDate": "2026-12-02T09:02:44",
      "devices": [
        "Handheld",
        "Tablet"
      ],
      "price": {
        "currency": "USD",
        "price": "0.00"
      },
      "icon": "https://is1-ssl.mzstatic.com/image/thumb/fob.png",
      "features": [],
      "inAppCount": 2,
      "active": true,
      "hidden": false,
      "ownership": "own",
      "storeAccountId": 50956
    },
    {
      "productId": 41259149022,
      "name": "Fob Finder Pro",
      "developer": "Consolidated Fob",
      "store": "google_play",
      "type": "app",
      "storeId": "com.consolidatedfob.finder",
      "version": "4.2.1",
      "releaseDate": "2020-02-03T00:00:00",
      "updatedDate": "2026-12-10T03:00:00",
      "devices": [
        "Handheld"
      ],
      "price": {
        "currency": "USD",
        "price": "0.00"
      },
      "icon": "https://play-lh.googleusercontent.com/fob",
      "features": [
        "admob"
      ],
      "inAppCount": 0,
      "active": true,
      "hidden": false,
      "ownership": "own",
      "storeAccountId": 31174
    }
  ]
}
```

## findProducts

Any app in the stores Appfigures follows: one by its Appfigures id or its store id (Apple id, package name), or a search by name or developer; optionally its listing, categories and installed SDKs. Apps you do not own need the Public Data add-on and use credits.

Look up a competitor by its Apple id, with its listing and SDKs:

```json
{
  "store": "apple",
  "storeId": "335060889",
  "details": true,
  "includeSdks": true
}
```

Answer:

```json
{
  "count": 1,
  "products": [
    {
      "productId": 335060889012,
      "name": "Key Tracker",
      "developer": "Tracker Labs",
      "store": "apple",
      "type": "app",
      "storeId": "335060889",
      "version": "7.1",
      "releaseDate": "2016-12-17T00:00:00",
      "updatedDate": "2026-11-22T14:00:00",
      "devices": [
        "Handheld",
        "Tablet"
      ],
      "price": {
        "currency": "USD",
        "price": "2.99"
      },
      "icon": "https://is1-ssl.mzstatic.com/image/thumb/keytracker.png",
      "categories": [
        {
          "categoryId": 6007,
          "name": "Productivity",
          "store": "apple",
          "device": "handheld",
          "main": true
        }
      ],
      "details": {
        "description": "Never lose your keys again…",
        "rating": "4.6",
        "view_url": "https://apps.apple.com/app/id335060889"
      },
      "languages": [
        "en",
        "fr"
      ],
      "sdks": [
        {
          "sdkId": "firebase",
          "active": true,
          "foundOn": "2021-03-04T07:35:45",
          "lastUpdated": "2026-10-01T01:01:54"
        }
      ]
    }
  ]
}
```

## updateProduct

Turns importing of one of your products on or off (active) or hides it from your product list (hidden); the setting left out stays as it was.

Hide an app you no longer sell:

```json
{
  "productId": 41259149022,
  "active": false,
  "hidden": true
}
```

Answer:

```json
{
  "productId": 41259149022,
  "name": "Fob Finder Pro",
  "store": "google_play",
  "active": false,
  "hidden": true,
  "ownership": "own"
}
```

## getReport

One Appfigures report over a period, broken down by product, country, date, store, network…: sales and downloads, revenue, subscriptions (MRR, churn, trials), ad revenue, ad spend, payments, download and revenue estimates, usage, or ratings.

Daily downloads and revenue for two days:

```json
{
  "report": "sales",
  "start": "2026-12-16",
  "end": "2026-12-17",
  "groupBy": [
    "date"
  ]
}
```

Answer:

```json
{
  "report": "sales",
  "groupBy": [
    "date"
  ],
  "rowCount": 2,
  "truncated": false,
  "start": "2026-12-16",
  "end": "2026-12-17",
  "granularity": "daily",
  "rows": [
    {
      "group": {
        "date": "2026-12-16"
      },
      "metrics": {
        "downloads": 233,
        "re_downloads": 150,
        "updates": 2,
        "returns": 0,
        "net_downloads": 233,
        "revenue": 246.97,
        "gross_revenue": 341.21,
        "uninstalls": 11
      }
    },
    {
      "group": {
        "date": "2026-12-17"
      },
      "metrics": {
        "downloads": 264,
        "re_downloads": 145,
        "updates": 0,
        "returns": 1,
        "net_downloads": 263,
        "revenue": 299.48,
        "gross_revenue": 412.48,
        "uninstalls": 8
      }
    }
  ]
}
```

Revenue by app over the last 30 days:

```json
{
  "report": "revenue",
  "start": "-30",
  "groupBy": [
    "product"
  ]
}
```

Answer:

```json
{
  "report": "revenue",
  "groupBy": [
    "product"
  ],
  "rowCount": 2,
  "truncated": false,
  "start": "-30",
  "rows": [
    {
      "group": {
        "product": "280402920612",
        "productName": "Fob Finder Pro"
      },
      "metrics": {
        "sales": 512.1,
        "iap": 2047.11,
        "subscriptions": 11661.84,
        "ads": 1023.01,
        "edu": 0,
        "returns": 19.2,
        "total": 15224.86,
        "gross_total": 21310.4
      }
    },
    {
      "group": {
        "product": "41259149022",
        "productName": "Fob Finder Pro"
      },
      "metrics": {
        "sales": 0,
        "iap": 810.4,
        "subscriptions": 4120.5,
        "ads": 2304.75,
        "edu": 0,
        "returns": 3.1,
        "total": 7232.55,
        "gross_total": 9876.1
      }
    }
  ]
}
```

## listReviews

Store reviews of your apps (or any app, with the Public Data add-on), newest first, filtered by app, country, stars, version, text, author, dates and whether you replied; optionally translated, and counted by stars, version, country and app.

This week's one- and two-star reviews of an app, with counts:

```json
{
  "products": [
    280402920612
  ],
  "stars": [
    1,
    2
  ],
  "start": "-7",
  "includeCounts": true
}
```

Answer:

```json
{
  "total": 140,
  "pages": 70,
  "page": 1,
  "count": 2,
  "reviews": [
    {
      "reviewId": "5561747L7xnbsMRu8UbPvy7A71Dv6A==",
      "productId": 280402920612,
      "date": "2026-12-18T17:05:00",
      "stars": 1,
      "title": "Crashes on launch",
      "review": "Since the last update the app closes right away.",
      "author": "keyless",
      "version": "4.2",
      "country": "US",
      "hasResponse": false,
      "languages": [
        "en"
      ]
    },
    {
      "reviewId": "008bVy7L7xnbsMRu8UbPvy7xx1Dv6A==",
      "productId": 280402920612,
      "date": "2026-12-17T21:15:56",
      "stars": 2,
      "title": "Lost my tags",
      "review": "My saved tags disappeared after updating.",
      "author": "Dito",
      "version": "4.2",
      "country": "GB",
      "hasResponse": true,
      "languages": [
        "en"
      ]
    }
  ],
  "counts": {
    "stars": {
      "1": 98,
      "2": 42
    },
    "versions": {
      "4.2": 120,
      "4.1": 20
    },
    "countries": {
      "US": 101,
      "GB": 39
    },
    "products": {
      "280402920612": 140
    }
  }
}
```

## replyToReview

Posts a developer reply to a review on the App Store or Google Play (replacing an earlier one), or withdraws the reply; Appfigures queues it and posts it shortly after. Needs a plan with review replies.

Answer a one-star review (ask the user to approve the text first: it is public):

```json
{
  "reviewId": "5561747L7xnbsMRu8UbPvy7A71Dv6A==",
  "content": "Sorry about that! Version 4.2.1, out today, fixes the crash. Thanks for letting us know."
}
```

Answer:

```json
{
  "reviewId": "5561747L7xnbsMRu8UbPvy7A71Dv6A==",
  "action": "reply",
  "status": 202,
  "queued": true,
  "content": "Sorry about that! Version 4.2.1, out today, fixes the crash. Thanks for letting us know."
}
```

## getRanks

Where apps stood in their store category charts each day or hour of a period, by country: one series per app, country and chart, with the latest position, change and best. Apps you do not own need the Public Data add-on.

How an app ranked in the US over three days:

```json
{
  "products": [
    280402920612
  ],
  "countries": [
    "US"
  ],
  "start": "2026-12-15",
  "end": "2026-12-17"
}
```

Answer:

```json
{
  "start": "2026-12-15",
  "end": "2026-12-17",
  "granularity": "daily",
  "dates": [
    "2026-12-15T00:00:00",
    "2026-12-16T00:00:00",
    "2026-12-17T00:00:00"
  ],
  "count": 1,
  "series": [
    {
      "productId": 280402920612,
      "country": "US",
      "category": {
        "categoryId": 6007,
        "name": "Productivity",
        "store": "apple",
        "device": "handheld",
        "subtype": "free",
        "parentId": 25204
      },
      "position": 31,
      "delta": 4,
      "best": 31,
      "positions": [
        42,
        35,
        31
      ],
      "deltas": [
        -3,
        7,
        4
      ]
    }
  ]
}
```

## getTopCharts

The apps at the top of a store category's free, paid or top-grossing chart in a country, now or at an hour of the last day; a category named by name is looked up first. Needs the Public Data add-on.

The top two free iPhone productivity apps in the US:

```json
{
  "country": "US",
  "category": "Productivity",
  "store": "apple",
  "device": "handheld",
  "count": 2
}
```

Answer:

```json
{
  "country": "US",
  "timestamp": "2026-12-19T07:00:00",
  "total": 400,
  "category": {
    "categoryId": 6007,
    "name": "Productivity",
    "store": "apple",
    "device": "handheld",
    "subtype": "free"
  },
  "chart": "free",
  "count": 2,
  "apps": [
    {
      "rank": 1,
      "productId": 336744124021,
      "name": "ChatGPT",
      "developer": "OpenAI",
      "store": "apple",
      "type": "app",
      "storeId": "6448311069",
      "version": "1.2026.346",
      "price": {
        "currency": "USD",
        "price": "0.00"
      }
    },
    {
      "rank": 2,
      "productId": 40373226012,
      "name": "Gmail - Email by Google",
      "developer": "Google",
      "store": "apple",
      "type": "app",
      "storeId": "422689480",
      "version": "6.0.251201",
      "price": {
        "currency": "USD",
        "price": "0.00"
      }
    }
  ]
}
```

## getKeywordRanks

Where an app ranks in App Store or Google Play search for each keyword your account tracks, in one country: position, change, popularity and competitiveness, with a summary (ranked, top 5, 25, 100, average, moved up or down).

How an app ranks for its tracked keywords in the US this week:

```json
{
  "productId": 280402920612,
  "country": "US"
}
```

Answer:

```json
{
  "total": 3,
  "pages": 1,
  "productId": 280402920612,
  "country": "US",
  "start": "2026-12-13",
  "end": "2026-12-19",
  "page": 1,
  "summary": {
    "ranked": 2,
    "unranked": 1,
    "top5": 1,
    "top25": 1,
    "top100": 2,
    "averagePosition": 22.0,
    "movedUp": 1,
    "movedDown": 1
  },
  "count": 3,
  "keywords": [
    {
      "keywordId": "00f2b1ead3a0990b818517356cb40280",
      "keyword": "key finder",
      "position": 3,
      "delta": 2,
      "startingPosition": 5,
      "lastChange": "2026-12-18T10:00:00",
      "popularity": 41,
      "competitiveness": 63,
      "appsRanking": 212
    },
    {
      "keywordId": "1a7c0e29b9f6e7f40b8e3c1d7d6a2b11",
      "keyword": "lost keys",
      "position": 41,
      "delta": -6,
      "startingPosition": 35,
      "lastChange": "2026-12-17T03:00:00",
      "popularity": 22,
      "competitiveness": 38,
      "appsRanking": 154
    },
    {
      "keywordId": "5e0b8d36a4c1f2e9d7b6a5c4e3f2a1b0",
      "keyword": "bluetooth tracker",
      "popularity": 55,
      "competitiveness": 81,
      "appsRanking": 240
    }
  ]
}
```

## getFeatured

Where apps were featured in the stores over a period: for one app every placement (country, page, positions over time); else a summary per app for the apps named or all of yours. Needs the Public Data add-on.

Where an app was featured in the last 30 days:

```json
{
  "productId": 280402920612,
  "start": "30daysAgo",
  "countries": [
    "US"
  ]
}
```

Answer:

```json
{
  "view": "placements",
  "productId": 280402920612,
  "start": "2026-11-19",
  "end": "2026-12-18",
  "count": 1,
  "placements": [
    {
      "featuredCategoryId": "187899",
      "country": "US",
      "viewedFrom": "Handheld",
      "path": [
        "Apps We Love"
      ],
      "start": "2026-12-01T00:00:00",
      "end": "2026-12-07T00:00:00",
      "highestPosition": 3,
      "lowestPosition": 9,
      "positions": [
        {
          "start": "2026-12-01T00:00:00",
          "end": "2026-12-03T00:00:00",
          "position": 3
        },
        {
          "start": "2026-12-04T00:00:00",
          "end": "2026-12-07T00:00:00",
          "position": 9
        }
      ],
      "category": {
        "categoryId": 6007,
        "name": "Productivity",
        "store": "apple",
        "device": "Handheld",
        "subtype": "Free"
      }
    }
  ]
}
```

A summary for every app of yours:

```json
{
  "start": "2026-11-19",
  "end": "2026-12-18"
}
```

Answer:

```json
{
  "view": "summary",
  "start": "2026-11-19",
  "end": "2026-12-18",
  "count": 1,
  "products": [
    {
      "productId": 280402920612,
      "start": "2026-12-01T00:00:00",
      "end": "2026-12-07T00:00:00",
      "countries": [
        "US",
        "GB"
      ],
      "paths": [
        [
          "apple",
          "Handheld",
          "Handheld",
          "Free",
          "Productivity",
          "Apps We Love"
        ]
      ]
    }
  ]
}
```

## manageEvents

The events marked on Appfigures charts (launches, campaigns, price changes, outages): list them, optionally between two days, add one for some apps or all, change one, or delete one.

Mark a sale on the charts:

```json
{
  "action": "create",
  "caption": "Winter sale",
  "date": "2026-12-18",
  "details": "20% off the Pro upgrade",
  "products": [
    280402920612
  ]
}
```

Answer:

```json
{
  "action": "create",
  "event": {
    "eventId": 28961,
    "caption": "Winter sale",
    "date": "2026-12-18T00:00:00",
    "details": "20% off the Pro upgrade",
    "products": [
      "280402920612"
    ],
    "origin": "API"
  }
}
```
