---
name: statuscake
description: "How to use the statuscake connector: see which uptime, pagespeed, SSL and heartbeat checks are down or expiring, open, create, change, pause and delete checks, read an uptime check's up and down periods, uptime percent, alerts and test results or a pagespeed check's runs, hold alerts with maintenance windows, manage contact groups and look up monitoring locations, with worked request/response examples for listChecks, getCheck, createCheck, updateCheck, pauseChecks, deleteChecks, getCheckHistory, listMaintenanceWindows, saveMaintenanceWindow, deleteMaintenanceWindows, listContactGroups, saveContactGroup, deleteContactGroups and listLocations. Use before working on StatusCake through mesher, or when chaining its results in a workflow."
---

# StatusCake

| You want | Call | Read from the answer |
|---|---|---|
| What is down right now | `listChecks` with `status: "down"` | `checks[]`, `byStatus` |
| Every check, or those with a tag or a name | `listChecks` with `kinds`, `tags`, `search` | `checks[].kind`, `id`, `status` |
| Certificates that expire soon | `listChecks` with `kinds: ["ssl"]` | `checks[].daysLeft`, `certificateStatus` |
| Jobs that stopped pinging | `listChecks` with `kinds: ["heartbeat"]` | `checks[].status` |
| One check's settings, servers, certificate | `getCheck` with `kind` and `checkId` | `check` |
| To monitor a site, port, DNS answer or server | `createCheck` with `kind: "uptime"` | `check.id` |
| To watch a page's load time and size | `createCheck` with `kind: "pagespeed"` | `check.id` |
| To watch a certificate's expiry | `createCheck` with `kind: "ssl"` | `check.id`, `check.validUntil` |
| To know when a cron job or backup stops running | `createCheck` with `kind: "heartbeat"` | `check.url` (the job requests it) |
| To change how often a check runs, its alerts, tags, text to find | `updateCheck` (only what you give changes) | `check` |
| To silence checks during a deploy, and turn them back on | `pauseChecks` with `paused` and `checks` or `tags` | `results[]` |
| To remove checks for good | `deleteChecks` (confirm first) | `results[]` |
| Uptime percent, downtime and outages of a period | `getCheckHistory` | `uptimePercent`, `downSeconds`, `periods[]` |
| Which alerts were sent, and why a check failed | `getCheckHistory` with `include: ["alerts", "results"]` | `alerts[]`, `results[].statusCode`, `location` |
| A page's load times over a period | `getCheckHistory` with `kind: "pagespeed"` | `results[]`, `aggregates` |
| Planned maintenance, and what is in it now | `listMaintenanceWindows` (`state: "active"`) | `windows[]` |
| To hold alerts during planned work | `saveMaintenanceWindow` | `window.id` |
| To move, extend or repeat a window | `saveMaintenanceWindow` with `windowId` | `window` |
| To cancel windows | `deleteMaintenanceWindows` | `results[]` |
| Who gets alerts | `listContactGroups` | `groups[]` |
| To add or change who gets alerts | `saveContactGroup` | `group.id` |
| To remove contact groups | `deleteContactGroups` (confirm first) | `results[]` |
| Region codes for an uptime check, IPs to allow | `listLocations` | `regionCodes`, `locations[].ipv4` |

- **Four kinds of check**, each with its own ids: `uptime` (HTTP, HEAD, DNS,
  PING, SMTP, SSH or TCP, tested every 30 seconds to a day from servers
  around the world), `pagespeed` (a page loaded in a browser from one
  region, timed and weighed), `ssl` (a certificate's expiry, errors and
  mixed content) and `heartbeat` (a job requests the check's ping `url`
  each time it runs; no ping within `period` seconds and it is down). Every
  tool that takes a check takes its `kind` with its id.
- **Status.** Uptime and heartbeat checks are `up` or `down` and have tags.
  Pagespeed and SSL checks have neither: `latestStats.hasIssue` and
  `certificateStatus` (`CERT_OK`, ...) tell their state, and `daysLeft` an
  SSL certificate's days until it expires. `byStatus` counts paused checks
  as `paused`, the others by status.
- **Settings.** `createCheck` and `updateCheck` take the same camelCase
  settings `getCheck` shows, and refuse a setting the kind does not take
  before anything is sent (an SSL check has no `name`; only uptime checks
  have `regions`). A new check gets sensible defaults: uptime `HTTP` every
  300 seconds, pagespeed every 1800, ssl daily alerting 1, 7 and 30 days
  before expiry, heartbeat a 1800-second period. `updateCheck` changes only
  what you give; a list given replaces the old one and `[]` clears it. A
  check's `testType` never changes: create a new one.
- **Alerts** go to the check's `contactGroups` (`listContactGroups`): email
  addresses, mobile numbers, integrations (Slack, PagerDuty, ... set up in
  StatusCake) and a `pingUrl` webhook. An uptime check alerts once
  `confirmation` other servers agree it is down and it has stayed down
  `triggerRate` minutes.
- **History.** `getCheckHistory` reads an uptime check's periods (each time
  it went up or down), the alerts it sent and its results (each test: when,
  from where, how fast, which status code), newest first, from `from` to
  `to` (default the last 7 days). `uptimePercent` is the share of the time
  known that was not in a down period, counting the period going on at
  `from`. `more` names the sections with more records than `limit`: raise
  it or narrow the period. SSL and heartbeat checks keep no history here.
- **Times.** Inputs take `now`, Unix seconds, an ISO 8601 date or date-time,
  `today`, `yesterday`, `NdaysAgo` (midnight UTC) or `NhoursAgo`. A
  maintenance window's `startAt` and `endAt` are local date-times in its
  `timezone` (`2026-12-20T01:00:00`): StatusCake reads no offset. Answers
  give StatusCake's RFC 3339 times.
- **Bulk changes.** `pauseChecks`, `deleteChecks`, `deleteMaintenanceWindows`
  and `deleteContactGroups` report each item in `results[]`: `done`, or
  StatusCake's `error`. One refusal does not stop the others.
- **Limits.** Free plans may make 60 requests a minute, and every plan 5 a
  second; StatusCake answers 429 past them. `listChecks` makes one request
  per kind (per 100 checks), `getCheckHistory` one per section and page.
- **Errors** quote StatusCake: `StatusCake answered 400: The request could
  not be processed (check_rate: must be one of 0, 30, 60, ...)`. A token
  StatusCake does not know gets `StatusCake answered 403: the API token was
  refused ...`: make a new one at https://app.statuscake.com/User.php.

# Tools

## listChecks

Every uptime, pagespeed, SSL and heartbeat check with its status (what is down now), filtered by kind, status, tag or text and counted by kind and status.

Request: every check of every kind.

```json
{}
```

StatusCake calls: `GET /v1/uptime?page=1&limit=100`, `GET /v1/pagespeed?page=1&limit=100`, `GET /v1/ssl?page=1&limit=100`, `GET /v1/heartbeat?page=1&limit=100`.

Response:

```json
{
  "total": 6,
  "byKind": {
    "uptime": 3,
    "pagespeed": 1,
    "ssl": 1,
    "heartbeat": 1
  },
  "byStatus": {
    "down": 1,
    "up": 2,
    "paused": 1
  },
  "checks": [
    {
      "kind": "uptime",
      "id": "6841290",
      "name": "Storefront",
      "websiteUrl": "https://shop.example.com",
      "testType": "HTTP",
      "checkRate": 60,
      "contactGroups": [
        "310215"
      ],
      "paused": false,
      "status": "down",
      "tags": [
        "production",
        "web"
      ],
      "uptime": 99.12
    },
    {
      "kind": "uptime",
      "id": "6841291",
      "name": "API health",
      "websiteUrl": "https://api.example.com/health",
      "testType": "HTTP",
      "checkRate": 300,
      "contactGroups": [
        "310215"
      ],
      "paused": false,
      "status": "up",
      "tags": [
        "production",
        "api"
      ],
      "uptime": 99.98
    },
    {
      "kind": "uptime",
      "id": "6841292",
      "name": "Staging",
      "websiteUrl": "https://staging.example.com",
      "testType": "HTTP",
      "checkRate": 900,
      "contactGroups": [],
      "paused": true,
      "status": "up",
      "tags": [
        "staging"
      ],
      "uptime": 100
    },
    {
      "kind": "pagespeed",
      "id": "412870",
      "name": "Homepage speed",
      "websiteUrl": "https://www.example.com",
      "checkRate": 1800,
      "alertBigger": 0,
      "alertSlower": 3000,
      "alertSmaller": 0,
      "contactGroups": [
        "310215"
      ],
      "latestStats": {
        "loadtime": 1840,
        "filesize": 2310.5,
        "requests": 64,
        "hasIssue": false,
        "latestIssue": ""
      },
      "location": "PAGESPD-UK5",
      "paused": false
    },
    {
      "kind": "ssl",
      "id": "6841377",
      "websiteUrl": "https://shop.example.com",
      "checkRate": 86400,
      "alertAt": [
        1,
        7,
        30
      ],
      "alertBroken": true,
      "alertExpiry": true,
      "alertMixed": false,
      "alertReminder": true,
      "certificateScore": 95,
      "certificateStatus": "CERT_OK",
      "cipher": "TLS_AES_256_GCM_SHA384",
      "cipherScore": 100,
      "contactGroups": [
        "310215"
      ],
      "issuerCommonName": "R11",
      "flags": {
        "followRedirects": false,
        "hasMixed": true,
        "hasPfs": true,
        "isBroken": false,
        "isExpired": false,
        "isExtended": false,
        "isMissing": false,
        "isRevoked": false
      },
      "followRedirects": false,
      "hostname": "shop.example.com",
      "lastReminder": 0,
      "validUntil": "2027-01-28T23:59:59+00:00",
      "paused": false,
      "updatedAt": "2026-12-18T06:00:00+00:00",
      "userAgent": "",
      "validFrom": "2026-10-30T00:00:00+00:00",
      "daysLeft": 40
    },
    {
      "kind": "heartbeat",
      "id": "7781042",
      "name": "Nightly backup",
      "url": "https://push.statuscake.com/?PK=3f9a1c2b7d4e5f6&TestID=7781042&time=0",
      "period": 90000,
      "contactGroups": [
        "310215"
      ],
      "paused": false,
      "status": "up",
      "tags": [
        "jobs"
      ],
      "uptime": 100
    }
  ]
}
```

Request: what is down now.

```json
{
  "status": "down"
}
```

StatusCake calls: `GET /v1/uptime?status=down&page=1&limit=100`, `GET /v1/heartbeat?status=down&page=1&limit=100`.

Response:

```json
{
  "total": 1,
  "byKind": {
    "uptime": 1,
    "heartbeat": 0
  },
  "byStatus": {
    "down": 1
  },
  "checks": [
    {
      "kind": "uptime",
      "id": "6841290",
      "name": "Storefront",
      "websiteUrl": "https://shop.example.com",
      "testType": "HTTP",
      "checkRate": 60,
      "contactGroups": [
        "310215"
      ],
      "paused": false,
      "status": "down",
      "tags": [
        "production",
        "web"
      ],
      "uptime": 99.12
    }
  ]
}
```

Request: uptime checks tagged production or api whose name or address holds "api".

```json
{
  "kinds": [
    "uptime"
  ],
  "tags": [
    "production",
    "api"
  ],
  "matchAny": true,
  "search": "api"
}
```

StatusCake calls: `GET /v1/uptime?tags=production%2Capi&matchany=true&page=1&limit=100`.

Response:

```json
{
  "total": 1,
  "byKind": {
    "uptime": 1
  },
  "byStatus": {
    "up": 1
  },
  "checks": [
    {
      "kind": "uptime",
      "id": "6841291",
      "name": "API health",
      "websiteUrl": "https://api.example.com/health",
      "testType": "HTTP",
      "checkRate": 300,
      "contactGroups": [
        "310215"
      ],
      "paused": false,
      "status": "up",
      "tags": [
        "production",
        "api"
      ],
      "uptime": 99.98
    }
  ]
}
```

## getCheck

One check with every setting: an uptime check's servers, last test and status codes; an SSL check's certificate, scores and mixed content; a heartbeat check's ping URL.

Request: an uptime check.

```json
{
  "kind": "uptime",
  "checkId": "6841290"
}
```

StatusCake calls: `GET /v1/uptime/6841290`.

Response:

```json
{
  "check": {
    "kind": "uptime",
    "id": "6841290",
    "name": "Storefront",
    "testType": "HTTP",
    "websiteUrl": "https://shop.example.com",
    "checkRate": 60,
    "confirmation": 2,
    "contactGroups": [
      "310215"
    ],
    "customHeader": {
      "X-Monitor": "statuscake"
    },
    "dnsIps": [],
    "doNotFind": false,
    "enableSslAlert": true,
    "findString": "Add to cart",
    "followRedirects": true,
    "host": "AWS",
    "includeHeader": false,
    "lastTestedAt": "2026-12-19T07:59:12+00:00",
    "nextLocation": "Frankfurt",
    "paused": false,
    "processing": false,
    "processingState": "complete",
    "servers": [
      {
        "description": "United Kingdom, London - 5",
        "ipv4": "178.62.78.199",
        "ipv6": "2a03:b0c0:1:d0::5e:f001",
        "region": "United Kingdom / London",
        "regionCode": "london",
        "status": "up"
      }
    ],
    "status": "down",
    "statusCodes": [
      "500",
      "502",
      "503",
      "504"
    ],
    "tags": [
      "production",
      "web"
    ],
    "timeout": 15,
    "triggerRate": 0,
    "uptime": 99.12,
    "useJar": false
  }
}
```

Request: an SSL check, with its certificate.

```json
{
  "kind": "ssl",
  "checkId": 6841377
}
```

StatusCake calls: `GET /v1/ssl/6841377`.

Response:

```json
{
  "check": {
    "kind": "ssl",
    "id": "6841377",
    "websiteUrl": "https://shop.example.com",
    "checkRate": 86400,
    "alertAt": [
      1,
      7,
      30
    ],
    "alertBroken": true,
    "alertExpiry": true,
    "alertMixed": false,
    "alertReminder": true,
    "certificateScore": 95,
    "certificateStatus": "CERT_OK",
    "cipher": "TLS_AES_256_GCM_SHA384",
    "cipherScore": 100,
    "contactGroups": [
      "310215"
    ],
    "issuerCommonName": "R11",
    "flags": {
      "followRedirects": false,
      "hasMixed": true,
      "hasPfs": true,
      "isBroken": false,
      "isExpired": false,
      "isExtended": false,
      "isMissing": false,
      "isRevoked": false
    },
    "followRedirects": false,
    "hostname": "shop.example.com",
    "lastReminder": 0,
    "mixedContent": [
      {
        "src": "http://shop.example.com/img/banner.png",
        "type": "img"
      }
    ],
    "paused": false,
    "updatedAt": "2026-12-18T06:00:00+00:00",
    "userAgent": "",
    "validFrom": "2026-10-30T00:00:00+00:00",
    "validUntil": "2027-01-28T23:59:59+00:00",
    "daysLeft": 40
  }
}
```

## createCheck

A new uptime, pagespeed, SSL or heartbeat check, answered as getCheck shows it (a heartbeat check with the ping URL its job must request).

Request: an HTTP check that also looks for text on the page.

```json
{
  "kind": "uptime",
  "name": "Checkout",
  "websiteUrl": "https://shop.example.com/checkout",
  "checkRate": 60,
  "regions": [
    "london",
    "frankfurt"
  ],
  "contactGroups": [
    "310215"
  ],
  "tags": [
    "production",
    "checkout"
  ],
  "confirmation": 2,
  "findString": "Place order",
  "statusCodes": [
    500,
    502,
    503,
    504
  ]
}
```

StatusCake calls: `POST /v1/uptime` with `name=Checkout&test_type=HTTP&website_url=https%3A%2F%2Fshop.example.com%2Fcheckout&check_rate=60&regions[]=london&regions[]=frankfurt&contact_groups[]=310215&tags[]=production&tags[]=checkout&confirmation=2&find_string=Place%20order&status_codes_csv=500%2C502%2C503%2C504`, `GET /v1/uptime/6841400`.

Response:

```json
{
  "check": {
    "kind": "uptime",
    "id": "6841400",
    "name": "Checkout",
    "testType": "HTTP",
    "websiteUrl": "https://shop.example.com/checkout",
    "checkRate": 60,
    "confirmation": 2,
    "contactGroups": [
      "310215"
    ],
    "dnsIps": [],
    "doNotFind": false,
    "enableSslAlert": false,
    "findString": "Place order",
    "followRedirects": false,
    "includeHeader": false,
    "paused": false,
    "processing": false,
    "servers": [
      {
        "description": "United Kingdom, London - 5",
        "ipv4": "178.62.78.199",
        "ipv6": "2a03:b0c0:1:d0::5e:f001",
        "region": "United Kingdom / London",
        "regionCode": "london",
        "status": "up"
      },
      {
        "description": "Germany, Frankfurt - 2",
        "ipv4": "46.101.240.208",
        "ipv6": "2a03:b0c0:3:d0::1f:a001",
        "region": "Germany / Frankfurt",
        "regionCode": "frankfurt",
        "status": "up"
      }
    ],
    "status": "up",
    "statusCodes": [
      "500",
      "502",
      "503",
      "504"
    ],
    "tags": [
      "production",
      "checkout"
    ],
    "timeout": 15,
    "triggerRate": 0,
    "uptime": 0,
    "useJar": false
  }
}
```

Request: a heartbeat check: the job requests the url in the answer each time it runs.

```json
{
  "kind": "heartbeat",
  "name": "Nightly backup",
  "period": 90000,
  "contactGroups": [
    "310215"
  ],
  "tags": [
    "jobs"
  ]
}
```

StatusCake calls: `POST /v1/heartbeat` with `name=Nightly%20backup&period=90000&contact_groups[]=310215&tags[]=jobs`, `GET /v1/heartbeat/7781042`.

Response:

```json
{
  "check": {
    "kind": "heartbeat",
    "id": "7781042",
    "name": "Nightly backup",
    "url": "https://push.statuscake.com/?PK=3f9a1c2b7d4e5f6&TestID=7781042&time=0",
    "period": 90000,
    "contactGroups": [
      "310215"
    ],
    "paused": false,
    "status": "up",
    "tags": [
      "jobs"
    ],
    "uptime": 100
  }
}
```

Request: an SSL check, tested daily, alerting 30, 7 and 1 days before expiry.

```json
{
  "kind": "ssl",
  "websiteUrl": "https://shop.example.com",
  "alertExpiry": true,
  "alertBroken": true,
  "contactGroups": [
    "310215"
  ]
}
```

StatusCake calls: `POST /v1/ssl` with `website_url=https%3A%2F%2Fshop.example.com&check_rate=86400&contact_groups[]=310215&alert_at[]=1&alert_at[]=7&alert_at[]=30&alert_expiry=true&alert_broken=true`, `GET /v1/ssl/6841401`.

Response:

```json
{
  "check": {
    "kind": "ssl",
    "id": "6841401",
    "websiteUrl": "https://shop.example.com",
    "checkRate": 86400,
    "alertAt": [
      1,
      7,
      30
    ],
    "alertBroken": true,
    "alertExpiry": true,
    "alertMixed": false,
    "alertReminder": false,
    "contactGroups": [
      "310215"
    ],
    "followRedirects": false,
    "mixedContent": [],
    "paused": false
  }
}
```

Request: a pagespeed check that alerts when the page takes over 3 seconds.

```json
{
  "kind": "pagespeed",
  "name": "Homepage speed",
  "websiteUrl": "https://www.example.com",
  "region": "UK",
  "alertSlower": 3000,
  "contactGroups": [
    "310215"
  ]
}
```

StatusCake calls: `POST /v1/pagespeed` with `name=Homepage%20speed&website_url=https%3A%2F%2Fwww.example.com&check_rate=1800&region=UK&contact_groups[]=310215&alert_slower=3000`, `GET /v1/pagespeed/412870`.

Response:

```json
{
  "check": {
    "kind": "pagespeed",
    "id": "412870",
    "name": "Homepage speed",
    "websiteUrl": "https://www.example.com",
    "checkRate": 1800,
    "alertBigger": 0,
    "alertSlower": 3000,
    "alertSmaller": 0,
    "contactGroups": [
      "310215"
    ],
    "location": "PAGESPD-UK5",
    "paused": false
  }
}
```

## updateCheck

Changes the settings given of a check, keeping the rest (a list given replaces the old one, [] clears it), and answers the check as it is now.

Request: test every 30 seconds, alert after 5 minutes down, and set the tags.

```json
{
  "kind": "uptime",
  "checkId": "6841290",
  "checkRate": 30,
  "triggerRate": 5,
  "tags": [
    "production",
    "web",
    "checkout"
  ]
}
```

StatusCake calls: `PUT /v1/uptime/6841290` with `check_rate=30&tags[]=production&tags[]=web&tags[]=checkout&trigger_rate=5`, `GET /v1/uptime/6841290`.

Response:

```json
{
  "check": {
    "kind": "uptime",
    "id": "6841290",
    "name": "Storefront",
    "testType": "HTTP",
    "websiteUrl": "https://shop.example.com",
    "checkRate": 30,
    "confirmation": 2,
    "contactGroups": [
      "310215"
    ],
    "customHeader": {
      "X-Monitor": "statuscake"
    },
    "dnsIps": [],
    "doNotFind": false,
    "enableSslAlert": true,
    "findString": "Add to cart",
    "followRedirects": true,
    "host": "AWS",
    "includeHeader": false,
    "lastTestedAt": "2026-12-19T07:59:12+00:00",
    "nextLocation": "Frankfurt",
    "paused": false,
    "processing": false,
    "processingState": "complete",
    "servers": [
      {
        "description": "United Kingdom, London - 5",
        "ipv4": "178.62.78.199",
        "ipv6": "2a03:b0c0:1:d0::5e:f001",
        "region": "United Kingdom / London",
        "regionCode": "london",
        "status": "up"
      }
    ],
    "status": "down",
    "statusCodes": [
      "500",
      "502",
      "503",
      "504"
    ],
    "tags": [
      "production",
      "web",
      "checkout"
    ],
    "timeout": 15,
    "triggerRate": 5,
    "uptime": 99.12,
    "useJar": false
  }
}
```

Request: allow 26 hours between pings and alert no one.

```json
{
  "kind": "heartbeat",
  "checkId": 7781042,
  "period": 93600,
  "contactGroups": []
}
```

StatusCake calls: `PUT /v1/heartbeat/7781042` with `period=93600&contact_groups[]=`, `GET /v1/heartbeat/7781042`.

Response:

```json
{
  "check": {
    "kind": "heartbeat",
    "id": "7781042",
    "name": "Nightly backup",
    "url": "https://push.statuscake.com/?PK=3f9a1c2b7d4e5f6&TestID=7781042&time=0",
    "period": 93600,
    "contactGroups": [],
    "paused": false,
    "status": "up",
    "tags": [
      "jobs"
    ],
    "uptime": 100,
    "lastTestedAt": "2026-12-19T02:14:05+00:00"
  }
}
```

## pauseChecks

Pauses (or resumes) checks given by kind and id, and the uptime and heartbeat checks with the tags given, as before a deploy, saying for each whether it worked.

Request: pause two checks.

```json
{
  "checks": [
    {
      "kind": "uptime",
      "id": "6841292"
    },
    {
      "kind": "pagespeed",
      "id": "412870"
    }
  ]
}
```

StatusCake calls: `PUT /v1/uptime/6841292` with `paused=true`, `PUT /v1/pagespeed/412870` with `paused=true`.

Response:

```json
{
  "paused": true,
  "changed": 2,
  "results": [
    {
      "kind": "uptime",
      "id": "6841292",
      "done": true
    },
    {
      "kind": "pagespeed",
      "id": "412870",
      "done": true
    }
  ]
}
```

Request: resume every check tagged production after a deploy.

```json
{
  "paused": false,
  "tags": [
    "production"
  ]
}
```

StatusCake calls: `GET /v1/uptime?tags=production&page=1&limit=100`, `GET /v1/heartbeat?tags=production&page=1&limit=100`, `PUT /v1/uptime/6841290` with `paused=false`, `PUT /v1/uptime/6841291` with `paused=false`.

Response:

```json
{
  "paused": false,
  "changed": 2,
  "results": [
    {
      "kind": "uptime",
      "id": "6841290",
      "name": "Storefront",
      "done": true
    },
    {
      "kind": "uptime",
      "id": "6841291",
      "name": "API health",
      "done": true
    }
  ]
}
```

## deleteChecks

Deletes checks with all their history (cannot be undone), saying for each whether it worked.

Request: delete two checks.

```json
{
  "checks": [
    {
      "kind": "uptime",
      "id": "6841292"
    },
    {
      "kind": "heartbeat",
      "id": 7781099
    }
  ]
}
```

StatusCake calls: `DELETE /v1/uptime/6841292`, `DELETE /v1/heartbeat/7781099`.

Response:

```json
{
  "deleted": 2,
  "results": [
    {
      "kind": "uptime",
      "id": "6841292",
      "done": true
    },
    {
      "kind": "heartbeat",
      "id": "7781099",
      "done": true
    }
  ]
}
```

## getCheckHistory

What a check recorded over a period: an uptime check's up and down periods with its uptime percent and downtime, the alerts it sent and its test results; a pagespeed check's runs with averages.

Request: an uptime check's last week: down now, and once for 15 minutes on the 17th.

```json
{
  "checkId": "6841290",
  "from": "7daysAgo",
  "limit": 3
}
```

StatusCake calls: `GET /v1/uptime/6841290/periods?limit=100&after=1797033600&before=1797667200`, `GET /v1/uptime/6841290/periods?limit=1&after=0&before=1797033600`, `GET /v1/uptime/6841290/alerts?limit=3&after=1797033600&before=1797667200`, `GET /v1/uptime/6841290/history?limit=3&after=1797033600&before=1797667200`.

Response:

```json
{
  "kind": "uptime",
  "checkId": "6841290",
  "from": "2026-12-12T00:00:00Z",
  "to": "2026-12-19T08:00:00Z",
  "uptimePercent": 99.669,
  "downSeconds": 2100,
  "outages": 2,
  "periods": [
    {
      "status": "down",
      "startedAt": "2026-12-19T07:40:00Z",
      "endedAt": null,
      "durationSeconds": 1200
    },
    {
      "status": "up",
      "startedAt": "2026-12-17T10:20:00Z",
      "endedAt": "2026-12-19T07:40:00Z",
      "durationSeconds": 163200
    },
    {
      "status": "down",
      "startedAt": "2026-12-17T10:05:00Z",
      "endedAt": "2026-12-17T10:20:00Z",
      "durationSeconds": 900
    },
    {
      "status": "up",
      "startedAt": "2026-12-01T00:00:00Z",
      "endedAt": "2026-12-17T10:05:00Z",
      "durationSeconds": 1418700
    }
  ],
  "alerts": [
    {
      "id": "90551337",
      "status": "down",
      "statusCode": 503,
      "triggeredAt": "2026-12-19T07:41:00+00:00"
    },
    {
      "id": "90551201",
      "status": "up",
      "statusCode": 200,
      "triggeredAt": "2026-12-17T10:21:00+00:00"
    }
  ],
  "averageResponseMs": 30012,
  "results": [
    {
      "createdAt": "2026-12-19T07:59:12+00:00",
      "location": "DE-FRA2",
      "performance": 0,
      "statusCode": 503
    },
    {
      "createdAt": "2026-12-19T07:58:12+00:00",
      "location": "UK-LON5",
      "performance": 0,
      "statusCode": 503
    },
    {
      "createdAt": "2026-12-19T07:57:12+00:00",
      "location": "US-NYC4",
      "performance": 30012,
      "statusCode": 503
    }
  ],
  "more": [
    "results"
  ]
}
```

Request: a pagespeed check's runs since yesterday, with the aggregates of the whole period.

```json
{
  "kind": "pagespeed",
  "checkId": 412870,
  "from": "1daysAgo",
  "limit": 2
}
```

StatusCake calls: `GET /v1/pagespeed/412870/history?limit=2&after=1797552000&before=1797667200`.

Response:

```json
{
  "kind": "pagespeed",
  "checkId": "412870",
  "from": "2026-12-18T00:00:00Z",
  "to": "2026-12-19T08:00:00Z",
  "averageLoadMs": 1973,
  "aggregates": {
    "filesize": {
      "min": 2280.4,
      "max": 2331.9,
      "avg": 2306.2
    },
    "loadtime": {
      "min": 1602,
      "max": 3420,
      "avg": 1985.4
    },
    "requests": {
      "min": 62,
      "max": 66,
      "avg": 63.8
    }
  },
  "results": [
    {
      "createdAt": "2026-12-19T07:30:00+00:00",
      "filesize": 2310.5,
      "harLocation": "https://har.statuscake.com/412870/1797665400.json",
      "loadtime": 1840,
      "requests": 64,
      "throttling": "NONE"
    },
    {
      "createdAt": "2026-12-19T07:00:00+00:00",
      "filesize": 2298.1,
      "harLocation": "https://har.statuscake.com/412870/1797663600.json",
      "loadtime": 2105,
      "requests": 63,
      "throttling": "NONE"
    }
  ],
  "more": [
    "results"
  ]
}
```

## listMaintenanceWindows

The maintenance windows (when uptime checks send no alerts), with their times, repeat, state and the checks and tags they cover.

Request: every window.

```json
{}
```

StatusCake calls: `GET /v1/maintenance-windows?page=1&limit=100`.

Response:

```json
{
  "total": 2,
  "windows": [
    {
      "id": "98420",
      "name": "Weekly patching",
      "endAt": "2026-12-20T04:00:00+00:00",
      "repeatInterval": "1w",
      "startAt": "2026-12-20T02:00:00+00:00",
      "state": "pending",
      "tags": [
        "production"
      ],
      "checkIds": [],
      "timezone": "Europe/London"
    },
    {
      "id": "98377",
      "name": "Storefront migration",
      "endAt": "2026-12-19T09:00:00+00:00",
      "repeatInterval": "never",
      "startAt": "2026-12-19T07:00:00+00:00",
      "state": "active",
      "tags": [],
      "checkIds": [
        "6841290"
      ],
      "timezone": "UTC"
    }
  ]
}
```

Request: what is in maintenance now.

```json
{
  "state": "active"
}
```

StatusCake calls: `GET /v1/maintenance-windows?state=active&page=1&limit=100`.

Response:

```json
{
  "total": 1,
  "windows": [
    {
      "id": "98377",
      "name": "Storefront migration",
      "endAt": "2026-12-19T09:00:00+00:00",
      "repeatInterval": "never",
      "startAt": "2026-12-19T07:00:00+00:00",
      "state": "active",
      "tags": [],
      "checkIds": [
        "6841290"
      ],
      "timezone": "UTC"
    }
  ]
}
```

## saveMaintenanceWindow

A new maintenance window (no windowId), once or repeating, during which the uptime checks given (by id or tag) send no alerts, or changes to one; answered as listMaintenanceWindows shows it.

Request: hold the alerts of two checks for two hours tonight.

```json
{
  "name": "Database upgrade",
  "startAt": "2026-12-20T01:00:00",
  "endAt": "2026-12-20T03:00:00",
  "timezone": "Europe/London",
  "checkIds": [
    "6841290",
    "6841291"
  ]
}
```

StatusCake calls: `POST /v1/maintenance-windows` with `name=Database%20upgrade&start_at=2026-12-20T01%3A00%3A00Z&end_at=2026-12-20T03%3A00%3A00Z&timezone=Europe%2FLondon&tests[]=6841290&tests[]=6841291`, `GET /v1/maintenance-windows/98431`.

Response:

```json
{
  "window": {
    "id": "98431",
    "name": "Database upgrade",
    "endAt": "2026-12-20T03:00:00+00:00",
    "repeatInterval": "never",
    "startAt": "2026-12-20T01:00:00+00:00",
    "state": "pending",
    "tags": [],
    "checkIds": [
      "6841290",
      "6841291"
    ],
    "timezone": "Europe/London"
  }
}
```

Request: give it an hour more.

```json
{
  "windowId": "98431",
  "endAt": "2026-12-20T04:00:00"
}
```

StatusCake calls: `PUT /v1/maintenance-windows/98431` with `end_at=2026-12-20T04%3A00%3A00Z`, `GET /v1/maintenance-windows/98431`.

Response:

```json
{
  "window": {
    "id": "98431",
    "name": "Database upgrade",
    "endAt": "2026-12-20T04:00:00+00:00",
    "repeatInterval": "never",
    "startAt": "2026-12-20T01:00:00+00:00",
    "state": "pending",
    "tags": [],
    "checkIds": [
      "6841290",
      "6841291"
    ],
    "timezone": "Europe/London"
  }
}
```

## deleteMaintenanceWindows

Deletes maintenance windows (cannot be undone), saying for each whether it worked.

Request: cancel a window.

```json
{
  "windowIds": [
    "98431"
  ]
}
```

StatusCake calls: `DELETE /v1/maintenance-windows/98431`.

Response:

```json
{
  "deleted": 1,
  "results": [
    {
      "id": "98431",
      "done": true
    }
  ]
}
```

## listContactGroups

The contact groups checks alert, with their email addresses, mobile numbers, integration ids and webhook URL.

Request: every group.

```json
{}
```

StatusCake calls: `GET /v1/contact-groups?page=1&limit=100`.

Response:

```json
{
  "total": 2,
  "groups": [
    {
      "id": "310215",
      "name": "Operations",
      "emailAddresses": [
        "ops@example.com"
      ],
      "integrations": [
        "5512"
      ],
      "mobileNumbers": [
        "447712345678"
      ],
      "pingUrl": "https://hooks.example.com/statuscake"
    },
    {
      "id": "310216",
      "name": "Web team",
      "emailAddresses": [
        "web@example.com",
        "lead@example.com"
      ],
      "integrations": [],
      "mobileNumbers": []
    }
  ]
}
```

Request: a group by name.

```json
{
  "search": "web"
}
```

StatusCake calls: `GET /v1/contact-groups?page=1&limit=100`.

Response:

```json
{
  "total": 1,
  "groups": [
    {
      "id": "310216",
      "name": "Web team",
      "emailAddresses": [
        "web@example.com",
        "lead@example.com"
      ],
      "integrations": [],
      "mobileNumbers": []
    }
  ]
}
```

## saveContactGroup

A new contact group (no groupId) or changes to one (a list given replaces the old one), answered as listContactGroups shows it.

Request: a new group with an email, a phone and a webhook.

```json
{
  "name": "On-call",
  "emailAddresses": [
    "oncall@example.com"
  ],
  "mobileNumbers": [
    "+44 7712 345678"
  ],
  "pingUrl": "https://hooks.example.com/statuscake"
}
```

StatusCake calls: `POST /v1/contact-groups` with `name=On-call&email_addresses[]=oncall%40example.com&mobile_numbers[]=447712345678&ping_url=https%3A%2F%2Fhooks.example.com%2Fstatuscake`, `GET /v1/contact-groups/310299`.

Response:

```json
{
  "group": {
    "id": "310299",
    "name": "On-call",
    "emailAddresses": [
      "oncall@example.com"
    ],
    "integrations": [],
    "mobileNumbers": [
      "447712345678"
    ],
    "pingUrl": "https://hooks.example.com/statuscake"
  }
}
```

Request: set a group's email addresses.

```json
{
  "groupId": "310215",
  "emailAddresses": [
    "ops@example.com",
    "sre@example.com"
  ]
}
```

StatusCake calls: `PUT /v1/contact-groups/310215` with `email_addresses[]=ops%40example.com&email_addresses[]=sre%40example.com`, `GET /v1/contact-groups/310215`.

Response:

```json
{
  "group": {
    "id": "310215",
    "name": "Operations",
    "emailAddresses": [
      "ops@example.com",
      "sre@example.com"
    ],
    "integrations": [
      "5512"
    ],
    "mobileNumbers": [
      "447712345678"
    ],
    "pingUrl": "https://hooks.example.com/statuscake"
  }
}
```

## deleteContactGroups

Deletes contact groups (checks stop alerting them; cannot be undone), saying for each whether it worked.

Request: delete a group.

```json
{
  "groupIds": [
    "310299"
  ]
}
```

StatusCake calls: `DELETE /v1/contact-groups/310299`.

Response:

```json
{
  "deleted": 1,
  "results": [
    {
      "id": "310299",
      "done": true
    }
  ]
}
```

## listLocations

The servers uptime or pagespeed checks run from: their region codes (an uptime check's regions take them) and IP addresses (to allow through a firewall).

Request: every uptime server.

```json
{}
```

StatusCake calls: `GET /v1/uptime-locations`.

Response:

```json
{
  "kind": "uptime",
  "regionCodes": [
    "frankfurt",
    "london",
    "newyork"
  ],
  "total": 3,
  "locations": [
    {
      "description": "United Kingdom, London - 5",
      "ipv4": "178.62.78.199",
      "ipv6": "2a03:b0c0:1:d0::5e:f001",
      "region": "United Kingdom / London",
      "regionCode": "london",
      "status": "up"
    },
    {
      "description": "Germany, Frankfurt - 2",
      "ipv4": "46.101.240.208",
      "ipv6": "2a03:b0c0:3:d0::1f:a001",
      "region": "Germany / Frankfurt",
      "regionCode": "frankfurt",
      "status": "up"
    },
    {
      "description": "United States, New York - 4",
      "ipv4": "104.131.248.65",
      "ipv6": "2604:a880:800:10::4b:6001",
      "region": "United States / New York",
      "regionCode": "newyork",
      "status": "up"
    }
  ]
}
```

Request: pagespeed servers in the UK.

```json
{
  "kind": "pagespeed",
  "regionCode": "UK"
}
```

StatusCake calls: `GET /v1/pagespeed-locations?location=UK`.

Response:

```json
{
  "kind": "pagespeed",
  "regionCodes": [
    "UK"
  ],
  "total": 1,
  "locations": [
    {
      "description": "United Kingdom, London - 5",
      "ipv4": "178.62.101.57",
      "region": "United Kingdom / London",
      "regionCode": "UK",
      "status": "up"
    }
  ]
}
```
