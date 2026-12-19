---
name: gosquared
description: "How to use the gosquared connector: find a project, see who is on the site now, report a period's traffic (pages, sources, countries, devices, events, campaigns) and ecommerce sales (revenue, products, categories), search and open People CRM profiles and smart groups, set a person's properties or delete them, track events and purchases, and read and answer live chats, with worked request/response examples for listSites, getRealtime, getTrends, getEcommerce, searchPeople, getPerson, listPeopleFields, updatePerson, deletePerson, trackEvent, trackTransaction, listChats, getChat and replyToChat. Use before working on GoSquared through mesher, or when chaining its results in a workflow."
---

# GoSquared

| You want | Call | Read from the answer |
|---|---|---|
| The projects your key reaches, and their site tokens | `listSites` | `sites[].siteToken`, `timezone`, `currency` |
| Who is on the site right now, on which pages, from where | `getRealtime` | `overview.visitors`, `pages.list`, `sources`, `visitors.list` |
| Visitors every 5 minutes, time on site, devices of people online | `getRealtime` with `timeSeries`, `engagement`, `browsers`, `platforms` | that section |
| How a period went: visits, pageviews, uniques, bounce rate, engaged time | `getTrends` | `timeline[].metrics` |
| Top pages, sections, referrers, social networks, search engines | `getTrends` with `pages`, `paths`, `sources` (and `sourceType`) | `dimensions.<name>.rows` |
| Countries, languages, browsers, OS, screens, companies | `getTrends` with `countries`, `languages`, `browsers`, `os`, `screens`, `organisations` | `dimensions.<name>.rows` |
| Which campaigns (UTM) brought visits | `getTrends` with `campaignSources`, `campaignMediums`, `campaignNames`… | `dimensions.<name>.rows` |
| Custom events counted over a period | `getTrends` with `events` | `dimensions.events.rows` |
| Revenue, orders, units and buyers over a period | `getEcommerce` | `timeline[].metrics.revenue`, `transactions`, `quantity` |
| Best-selling products and categories, biggest orders, revenue by source | `getEcommerce` with `products`, `categories`, `transactions`, `sources` | `dimensions.<name>.rows[].metrics.revenue` |
| People who match a name, email, property or event | `searchPeople` with `query` or `filters` | `people[]`, `total`, `nextOffset` |
| The people in a smart group | `listPeopleFields`, then `searchPeople` with `smartGroup` | `people[]` |
| One person's profile, latest events and devices | `getPerson` | `person`, `events[]`, `devices[]` |
| The smart groups, properties and events to filter on | `listPeopleFields` | `smartGroups[].filters`, `propertyTypes`, `eventTypes` |
| To set a person's name, email, company, plan | `updatePerson` | `personId` |
| To erase a person (a GDPR request) | `deletePerson` | `deleted` |
| To record a signup, upgrade or any action | `trackEvent` | `event` |
| To record a purchase | `trackTransaction` | `revenue` |
| The open (or archived) live chats | `listChats` | `chats[]` |
| A conversation's messages | `getChat` | `chat`, `messages[]` |
| To answer a visitor, leave a note, archive or reopen | `replyToChat` | `message`, `archived` |

- **Projects.** GoSquared calls a site a project; its site token is
  `GSN-` and digits and a letter. Every tool but `listSites` works on one:
  `siteToken`, else the connector's `site_token` input, else the only
  project the key reaches. With several, the error lists `token (name)`
  choices. Every answer says which `siteToken` it is about.
- **Dates.** `from` and `to` are `YYYY-MM-DD`, `today`, `yesterday` or
  `NdaysAgo` (counted from today in UTC), or an ISO 8601 date-time
  (`2026-12-01T09:00:00Z`). GoSquared reads days in the project's time
  zone and answers with explicit times (`range`, each point's `from` and
  `to`). Without them a report covers this week. The connector refuses
  anything else, since GoSquared would answer an empty report.
- **Reports.** `getTrends` and `getEcommerce` give a `timeline` (one point
  per `interval`: `hour`, `day` (default) or `month`, at most 1000 points)
  and the `dimensions` asked for (default: pages and sources; products and
  categories), each with `rows` and `cardinality` (rows in all). `limit`
  (default 10, at most 500) and `offset` page every dimension. One request
  fetches the timeline and every dimension, except each campaign
  dimension, which GoSquared answers alone. Metric names are GoSquared's:
  `visits`, `pageviews`, `day_uniques` (week, month… too), `bounces`,
  `bounce_rate` (a percent), `engaged_time` and `engaged_time_per_visit`
  (seconds), `new_visits`, `returning_visits`, `percent_new`, `events`,
  `transactions`, `quantity`, `revenue` (the project's currency) and
  `*_unique_transactors`. Trends rank rows by visits (products by
  transactions); Ecommerce ranks by revenue. `sources` without
  `sourceType` gives visits by type (`direct`, `site`, `social`,
  `organic`, `internal`); with one it lists those referrers.
- **Real time.** `getRealtime` answers the sections asked for (default
  overview, pages, sources, visitors) in one request, each as GoSquared
  sends it: lists as `list` and `cardinality`, counts by `key` and
  `value`. A page keeps its `path`, `href` and `title`.
- **People CRM.** A person's id is the one your app identified them with,
  or `email:` and their email when they were identified by email only
  (`updatePerson`, `trackEvent` and `trackTransaction` take `email` and do
  that for you). Profiles are GoSquared's: `id`, `email`, `name`, `last`
  (`seen`, `location`…), `totals` (`visits`, `pageviews`…), `custom`.
  `filters` are a list of `{key: "property" | "event", path, operator,
  value}`, nested as `{key: "and" | "or", filters: [...]}`; property paths
  use dots (`last.location.city`, `totals.visits`, `custom.plan`). Copy a
  smart group's `filters` from `listPeopleFields` to start. `limit` is 20
  by default, at most 250; `nextOffset` is the next page's `offset`.
  People CRM needs a plan that includes it; over its limit GoSquared
  answers 429 with code 4006.
- **Changes.** `updatePerson` sets the properties given and keeps the
  rest; a new id creates the person. `deletePerson` erases the profile and
  everything tracked for it and cannot be undone: confirm with the user
  first; `blacklist: true` also ignores the person's ids and email from
  then on. Tracked events and transactions cannot be removed from reports
  either: track to a test project first. A transaction with a
  `transactionId` GoSquared has seen is skipped. Writes to People need a
  key with Write People access.
- **Chat.** GoSquared's Chat API is in beta. A chat's id is the visitor's
  person id. `replyToChat` sends the `message` as the API key's owner,
  then the `note`, then archives (`archive: true`) or reopens (`false`).
- **Errors and limits.** A refusal quotes GoSquared, such as
  `GoSquared answered 401: This API key is not authorised`,
  `GoSquared answered 401: Project not found` (a wrong site token) or
  `GoSquared answered 409: The parameter 'interval' must be one of these
  types: hour, day, month`. Each user has 750 rate-limit units a minute,
  refilled continuously; over it GoSquared answers 429 and says when to
  retry.

## listSites

Request: every project the key reaches.

```json
{}
```

Response:

```json
{
  "count": 2,
  "sites": [
    {
      "siteToken": "GSN-106863-S",
      "name": "Example Wiki",
      "domain": "wiki.example.com",
      "url": "https://wiki.example.com/",
      "timezone": "Australia/Melbourne",
      "currency": "USD",
      "addedAt": "2012-11-14T23:24:37+00:00"
    },
    {
      "siteToken": "GSN-354414-J",
      "name": "Example Shop",
      "domain": "shop.example.com",
      "url": "https://shop.example.com/",
      "timezone": "Europe/London",
      "currency": "USD",
      "addedAt": "2014-02-11T16:41:09+00:00"
    }
  ]
}
```

## getRealtime

Request: the overview, the two busiest pages and the countries of the visitors online now.

```json
{
  "sections": [
    "overview",
    "pages",
    "countries"
  ],
  "limit": 2
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "overview": {
    "active": 85,
    "pages": 223,
    "returning": 165,
    "tagged": 0,
    "visitors": 217,
    "summary": {
      "range": {
        "from": "2026-12-12T19:05:29+11:00",
        "to": "2026-12-19T19:05:29+11:00"
      },
      "min": 130,
      "max": 1847,
      "avg": 245.0172619047619
    }
  },
  "pages": {
    "cardinality": 224,
    "list": [
      {
        "path": "/wiki/Crafting",
        "href": "https://wiki.example.com/wiki/Crafting",
        "visitors": 4,
        "title": "Crafting - Example Wiki"
      },
      {
        "path": "/wiki/Unusual",
        "href": "https://wiki.example.com/wiki/Unusual",
        "visitors": 4,
        "title": "Unusual - Example Wiki"
      }
    ]
  },
  "countries": {
    "list": [
      {
        "key": "RU",
        "value": 63
      },
      {
        "key": "US",
        "value": 36
      },
      {
        "key": "other",
        "value": 115
      }
    ],
    "cardinality": 40
  }
}
```

## getTrends

Request: two days of traffic with the top pages, countries and campaign sources.

```json
{
  "from": "2026-12-01",
  "to": "2026-12-02",
  "dimensions": [
    "pages",
    "countries",
    "campaignSources"
  ],
  "limit": 2
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "range": {
    "from": "2026-12-01T00:00:00+11:00",
    "to": "2026-12-02T23:59:59+11:00"
  },
  "interval": "day",
  "timeline": [
    {
      "from": "2026-12-01T00:00:00+11:00",
      "to": "2026-12-01T23:59:59+11:00",
      "metrics": {
        "visits": 71210,
        "pageviews": 107754,
        "day_uniques": 62497,
        "bounces": 55628,
        "bounce_rate": 78.17752543706786,
        "engaged_time_per_visit": 19.170161335656868,
        "new_visits": 55182,
        "returning_visits": 16028,
        "events": 0,
        "transactions": 0,
        "revenue": 0
      }
    },
    {
      "from": "2026-12-02T00:00:00+11:00",
      "to": "2026-12-02T23:59:59+11:00",
      "metrics": {
        "visits": 65384,
        "pageviews": 102528,
        "day_uniques": 56215,
        "bounces": 50123,
        "bounce_rate": 76.74158679609272,
        "engaged_time_per_visit": 21.43342928009309,
        "new_visits": 48179,
        "returning_visits": 17205,
        "events": 0,
        "transactions": 0,
        "revenue": 0
      }
    }
  ],
  "dimensions": {
    "pages": {
      "cardinality": 1492,
      "rows": [
        {
          "path": "/wiki/Main_Page",
          "href": "https://wiki.example.com/wiki/Main_Page",
          "title": "Example Wiki",
          "id": "75539ff5",
          "metrics": {
            "visits": 3119
          }
        },
        {
          "path": "/wiki/Smissmas",
          "href": "https://wiki.example.com/wiki/Smissmas",
          "title": "Smissmas - Example Wiki",
          "id": "39fcec62",
          "metrics": {
            "visits": 846
          }
        }
      ]
    },
    "countries": {
      "cardinality": 163,
      "rows": [
        {
          "country": "US",
          "id": "US",
          "metrics": {
            "visits": 27415
          }
        },
        {
          "country": "RU",
          "id": "RU",
          "metrics": {
            "visits": 11214
          }
        }
      ]
    },
    "campaignSources": {
      "cardinality": 2,
      "rows": [
        {
          "campaign_source": "newsletter",
          "id": "newsletter",
          "metrics": {
            "visits": 9
          }
        },
        {
          "campaign_source": "partner",
          "id": "partner",
          "metrics": {
            "visits": 5
          }
        }
      ]
    }
  }
}
```

## getEcommerce

Request: January's sales with the two best-selling products and categories.

```json
{
  "from": "2025-01-01",
  "to": "2025-01-31",
  "interval": "month",
  "dimensions": [
    "products",
    "categories"
  ],
  "limit": 2,
  "siteToken": "GSN-354414-J"
}
```

Response:

```json
{
  "siteToken": "GSN-354414-J",
  "range": {
    "from": "2025-01-01T00:00:00+00:00",
    "to": "2025-01-31T23:59:59+00:00"
  },
  "interval": "month",
  "timeline": [
    {
      "from": "2025-01-01T00:00:00+00:00",
      "to": "2025-01-31T23:59:59+00:00",
      "metrics": {
        "transactions": 2594,
        "revenue": 819367.23,
        "quantity": 9631,
        "month_unique_transactors": 1291,
        "visits": 6969,
        "pageviews": 6969
      }
    }
  ],
  "dimensions": {
    "products": {
      "cardinality": 18,
      "rows": [
        {
          "product": "Game console",
          "id": "Game console",
          "metrics": {
            "revenue": 188809
          }
        },
        {
          "product": "Robot kit",
          "id": "Robot kit",
          "metrics": {
            "revenue": 101250
          }
        }
      ]
    },
    "categories": {
      "cardinality": 13,
      "rows": [
        {
          "category": "Women's Clothes",
          "id": "Women's Clothes",
          "metrics": {
            "revenue": 250167.73
          }
        },
        {
          "category": "Women's Shoes",
          "id": "Women's Shoes",
          "metrics": {
            "revenue": 130332.83
          }
        }
      ]
    }
  }
}
```

## searchPeople

Request: the two people seen last whose email contains example.com.

```json
{
  "filters": [
    {
      "key": "property",
      "path": "email",
      "operator": "contains",
      "value": "example.com"
    }
  ],
  "sort": "last.seen:desc",
  "limit": 2
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "total": 3,
  "count": 2,
  "people": [
    {
      "id": "user-123",
      "email": "ada@example.com",
      "name": "Ada Lovelace",
      "created_at": "2026-03-02T10:15:00Z",
      "last": {
        "seen": "2026-12-18T09:41:00Z",
        "location": {
          "city": "London",
          "country": "GB"
        }
      },
      "totals": {
        "visits": 42,
        "pageviews": 310
      },
      "custom": {
        "plan": "pro"
      }
    },
    {
      "id": "user-456",
      "email": "grace@example.com",
      "name": "Grace Hopper",
      "last": {
        "seen": "2026-12-17T16:02:00Z"
      },
      "totals": {
        "visits": 7,
        "pageviews": 25
      }
    }
  ],
  "nextOffset": 2
}
```

## getPerson

Request: a profile with the two latest events and the devices.

```json
{
  "personId": "user-123",
  "events": 2,
  "devices": true
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "person": {
    "id": "user-123",
    "email": "ada@example.com",
    "name": "Ada Lovelace",
    "created_at": "2026-03-02T10:15:00Z",
    "last": {
      "seen": "2026-12-18T09:41:00Z",
      "location": {
        "city": "London",
        "country": "GB"
      }
    },
    "totals": {
      "visits": 42,
      "pageviews": 310
    },
    "custom": {
      "plan": "pro"
    }
  },
  "events": [
    {
      "type": "event",
      "name": "Upgraded plan",
      "ts": "2026-12-18T09:40:12Z",
      "data": {
        "plan": "pro"
      }
    },
    {
      "type": "sessionEvent",
      "name": "pageview",
      "ts": "2026-12-18T09:39:50Z",
      "page": {
        "url": "https://app.example.com/billing"
      }
    }
  ],
  "devices": [
    {
      "id": "d-1",
      "browser": "Chrome",
      "platform": "macOS",
      "last_seen": "2026-12-18T09:41:00Z"
    }
  ]
}
```

## listPeopleFields

Request: the smart groups, properties and events.

```json
{}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "smartGroups": [
    {
      "id": "customers",
      "name": "Customers",
      "filters": [
        {
          "key": "property",
          "path": "custom.plan",
          "operator": "exists"
        }
      ]
    }
  ],
  "propertyTypes": [
    {
      "id": "email",
      "type": "text"
    },
    {
      "id": "last.seen",
      "type": "date"
    },
    {
      "id": "custom.plan",
      "type": "text"
    }
  ],
  "eventTypes": [
    {
      "name": "Upgraded plan",
      "count": 120
    },
    {
      "name": "Signed up",
      "count": 950
    }
  ]
}
```

## updatePerson

Request: name a person known by email, with their company and plan.

```json
{
  "email": "ada@example.com",
  "properties": {
    "name": "Ada Lovelace",
    "company": {
      "name": "Analytical Engines"
    },
    "custom": {
      "plan": "pro"
    }
  }
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "personId": "email:ada@example.com",
  "properties": [
    "name",
    "company",
    "custom",
    "email"
  ]
}
```

## deletePerson

Request: erase a person and keep them out (a GDPR erasure request).

```json
{
  "personId": "user-123",
  "blacklist": true
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "personId": "user-123",
  "deleted": true,
  "blacklisted": true
}
```

## trackEvent

Request: record that a person upgraded.

```json
{
  "name": "Upgraded plan",
  "data": {
    "plan": "pro",
    "seats": 5
  },
  "personId": "user-123"
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "event": "Upgraded plan",
  "personId": "user-123"
}
```

## trackTransaction

Request: record an order of two T-shirts and a mug.

```json
{
  "transactionId": "order-1001",
  "items": [
    {
      "name": "T-shirt",
      "price": 20,
      "quantity": 2,
      "categories": [
        "Clothes"
      ]
    },
    {
      "name": "Mug",
      "price": 12
    }
  ],
  "email": "ada@example.com",
  "siteToken": "GSN-354414-J"
}
```

Response:

```json
{
  "siteToken": "GSN-354414-J",
  "transactionId": "order-1001",
  "revenue": 52.0,
  "items": 2,
  "personId": "email:ada@example.com"
}
```

## listChats

Request: the two latest active conversations.

```json
{
  "limit": 2
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "archived": false,
  "count": 2,
  "chats": [
    {
      "id": "user-123",
      "person": {
        "id": "user-123",
        "name": "Ada Lovelace",
        "email": "ada@example.com"
      },
      "last": {
        "message": {
          "content": "Can I change my plan?",
          "from": "client"
        }
      },
      "unread": 1
    },
    {
      "id": "user-456",
      "person": {
        "id": "user-456",
        "name": "Grace Hopper"
      },
      "last": {
        "message": {
          "content": "Thanks!",
          "from": "client"
        }
      },
      "unread": 0
    }
  ],
  "nextOffset": 2
}
```

## getChat

Request: a conversation with its two latest messages.

```json
{
  "chatId": "user-123",
  "messages": 2
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "chat": {
    "id": "user-123",
    "person": {
      "id": "user-123",
      "name": "Ada Lovelace",
      "email": "ada@example.com"
    },
    "last": {
      "message": {
        "content": "Can I change my plan?",
        "from": "client"
      }
    },
    "unread": 1
  },
  "messages": [
    {
      "id": "m-2",
      "content": "Can I change my plan?",
      "from": "client",
      "timestamp": 1797667612000
    },
    {
      "id": "m-1",
      "content": "Hi! How can we help?",
      "from": "agent",
      "timestamp": 1797667500000
    }
  ]
}
```

## replyToChat

Request: answer, note and archive a conversation.

```json
{
  "chatId": "user-123",
  "message": "Yes: open Billing and pick the new plan.",
  "note": "Asked about plan changes",
  "archive": true
}
```

Response:

```json
{
  "siteToken": "GSN-106863-S",
  "chatId": "user-123",
  "message": {
    "content": "Yes: open Billing and pick the new plan."
  },
  "note": {
    "content": "Asked about plan changes"
  },
  "archived": true
}
```
