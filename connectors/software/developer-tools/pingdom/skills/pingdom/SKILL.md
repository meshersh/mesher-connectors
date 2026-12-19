---
name: pingdom
description: "How to use the pingdom connector: see which uptime and transaction checks are down, open, create, edit, pause and delete checks, report a period's uptime, outages and response times, read raw test results and the alerts sent, schedule maintenance windows, manage alert contacts and teams, and test a URL from a probe now, with worked request/response examples for listChecks, getCheck, createCheck, updateCheck, pauseChecks, deleteChecks, getCheckReport, getCheckResults, listAlerts, listMaintenance, scheduleMaintenance, updateMaintenance, deleteMaintenance, listContacts, saveContact, saveTeam, deleteContacts, runTest and getAccount. Use before working on Pingdom through mesher, or when chaining its results in a workflow."
---

# Pingdom

| You want | Call | Read from the answer |
|---|---|---|
| What is down right now | `listChecks` with `status: ["down", "unconfirmed_down"]` | `checks[]`, `byStatus` |
| Every check, or those with a tag or a name | `listChecks` with `tags`, `search`, `kind` | `checks[].id`, `kind`, `status` |
| One check's settings, alert recipients, last test | `getCheck` (`kind: "transaction"` for a browser flow) | `check` |
| To monitor a URL, port, mail server or DNS answer | `createCheck` with `type` and `url` or `host` | `check.id` |
| To monitor a login or checkout flow in a browser | `createCheck` with `type: "transaction"` and `steps` | `check.id` |
| To change how often a check runs, its tags, alerts, text to find | `updateCheck` (only what you give changes) | `check` |
| To silence checks during a deploy, and turn them back on | `pauseChecks` with `paused` and ids or `tags` | `results[]` |
| To remove checks for good | `deleteChecks` (confirm first) | `results[]` |
| Uptime percent, downtime and outages of a period | `getCheckReport` | `uptimePercent`, `outages[]`, `downSeconds` |
| Response times by hour, day or week | `getCheckReport` with `resolution` | `intervals[].averageResponseMs` |
| Why a check failed: which probe, which error | `getCheckResults` with `status: ["down"]` | `results[].statusDescLong`, `probe` |
| Who was alerted, how, and whether it arrived | `listAlerts` | `alerts[]` |
| Is a site down for everyone? A route to it | `runTest` (or `type: "traceroute"`) | `status`, `statusDesc`, `traceroute` |
| Planned maintenance, and what is due | `listMaintenance` | `windows[].occurrences[]` |
| To mute checks during planned work | `scheduleMaintenance` | `window.id` |
| To extend or move a window, or one occurrence | `updateMaintenance` | `changed` |
| To cancel a window or an occurrence | `deleteMaintenance` | `results[]` |
| Who gets alerts, and the teams | `listContacts` | `contacts[]`, `teams[]` |
| To add or change an alert contact (email, SMS) | `saveContact` | `contact` |
| To make a team or change its members | `saveTeam` | `team` |
| To remove contacts or teams | `deleteContacts` (confirm first) | `results[]` |
| Free check slots, SMS credits, probe IPs to allowlist | `getAccount` | `credits`, `probes[]` |

- **Two kinds of check.** Uptime checks (`/checks`: http, httpcustom, tcp,
  ping, dns, udp, smtp, pop3, imap) test a target every 1 to 60 minutes
  from probes around the world. Transaction checks (`/tms/check`) run a
  browser flow every 5 minutes to a day from one region. Their ids are
  separate: `getCheck`, `updateCheck` and `getCheckReport` take
  `kind: "transaction"` for a transaction check (default `uptime`), and
  the bulk tools take `checkIds` and `transactionCheckIds`. `listChecks`
  says each check's `kind`.
- **Status.** `up`, `down`, `unconfirmed_down` (one probe failed, Pingdom is
  confirming from another), `unknown` (not tested yet) or `paused`. A
  transaction check's `successful` is shown as `up`, `failing` as `down`,
  and an inactive one as `paused`. `byStatus` counts every match, even past
  `limit`.
- **Settings.** `createCheck` and `updateCheck` take the same camelCase
  settings `getCheck` shows. For http, `url` may be a full URL: the
  connector sets `host`, the path, `port` and `encryption` from it.
  Settings that a type does not take are refused before anything is sent
  (a tcp check has no `shouldContain`; a transaction check has no `host`).
  `updateCheck` changes only what you give: `tags` replaces the tags,
  `addTags` adds to them. A transaction check is read first and written
  back whole, since Pingdom's PUT takes the whole check. A check's type
  never changes: create a new one.
- **Alerts.** A check alerts `contactIds` and `teamIds` (listContacts) after
  `notifyAfterFailures` failed tests in a row. Contacts have email and SMS
  targets, each for `high` (urgent) alerts, `low` ones or `both` (the
  default, which makes two targets). A contact's targets given to
  `saveContact` replace those of that medium; the rest stay.
- **Times.** Inputs take `now`, Unix seconds, an ISO 8601 date or date-time,
  `today`, `yesterday`, `NdaysAgo` (midnight UTC) or `NhoursAgo`. Answers
  give ISO 8601 UTC. Reports default to the last 7 days, results to the
  last day. Maintenance takes only future times, or `now`.
- **Reports.** `uptimePercent` is up time over the time known (up plus
  down); `unknownSeconds` is time paused, unmonitored or before the check
  existed. A transaction check's `averageResponseMs` is the mean of its
  intervals. Pingdom keeps raw results for about a month: older periods
  have summaries only.
- **Bulk changes.** `pauseChecks`, `deleteChecks`, `deleteMaintenance` and
  `deleteContacts` report each item in `results[]`: done, or Pingdom's
  `error`. One refusal does not stop the others.
- **Limits.** Pingdom counts requests per hour and per month and answers
  429 past them; most tools make one to three requests. The API token's
  access level decides what it may change: a Read access token reads only.
- **Errors** quote Pingdom: `Pingdom answered 401: Please provide a valid
  API token`, `Pingdom answered 403: …` (a Read access token writing).

# Tools

## listChecks

Every uptime and transaction check with its status (what is down now), filtered by status, tag or text and counted by status.

Request: the checks tagged production, of both kinds.

```json
{
  "tags": [
    "production"
  ]
}
```

Pingdom calls: `GET /checks?include_tags=true&include_severity=true&tags=production`, then `GET /tms/check?limit=1000&tags=production`.

Response:

```json
{
  "count": 4,
  "byStatus": {
    "up": 2,
    "down": 1,
    "paused": 1
  },
  "truncated": false,
  "checks": [
    {
      "id": 85975,
      "kind": "uptime",
      "name": "API health",
      "type": "http",
      "host": "api.example.com",
      "status": "up",
      "paused": false,
      "intervalMinutes": 1,
      "tags": [
        "production"
      ],
      "severity": "high",
      "ipv6": false,
      "createdAt": "2023-12-12T16:53:20Z",
      "lastTestAt": "2026-12-19T07:59:00Z",
      "lastResponseMs": 212,
      "lastErrorAt": "2026-12-19T06:00:00Z",
      "lastDownStart": "2026-12-19T05:57:00Z",
      "lastDownEnd": "2026-12-19T06:05:00Z"
    },
    {
      "id": 85976,
      "kind": "uptime",
      "name": "Checkout",
      "type": "http",
      "host": "shop.example.com",
      "status": "down",
      "paused": false,
      "intervalMinutes": 5,
      "tags": [
        "production"
      ],
      "severity": "high",
      "ipv6": false,
      "createdAt": "2023-12-12T16:55:00Z",
      "lastTestAt": "2026-12-19T07:57:00Z",
      "lastResponseMs": 0,
      "lastErrorAt": "2026-12-19T07:57:00Z",
      "lastDownStart": "2026-12-19T07:52:00Z",
      "lastDownEnd": "2026-12-19T07:57:00Z"
    },
    {
      "id": 85977,
      "kind": "uptime",
      "name": "Mail relay",
      "type": "smtp",
      "host": "mx.example.com",
      "status": "paused",
      "paused": true,
      "intervalMinutes": 15,
      "tags": [
        "production"
      ],
      "severity": "low",
      "ipv6": false,
      "createdAt": "2023-12-12T16:56:40Z",
      "lastTestAt": "2026-12-19T07:45:00Z",
      "lastResponseMs": 48
    },
    {
      "id": 3,
      "kind": "transaction",
      "name": "Login flow",
      "type": "script",
      "status": "up",
      "paused": false,
      "intervalMinutes": 10,
      "region": "eu",
      "tags": [
        "production"
      ],
      "createdAt": "2025-12-06T05:46:40Z",
      "modifiedAt": "2026-11-30T00:53:20Z",
      "lastDownStart": "2026-12-11T14:40:00Z",
      "lastDownEnd": "2026-12-11T14:50:00Z"
    }
  ]
}
```

## getCheck

One uptime or transaction check with every setting, its alert recipients and its last test, error and outage.

Request: an HTTP check.

```json
{
  "checkId": 85975
}
```

Pingdom calls: `GET /checks/85975?include_teams=true`.

Response:

```json
{
  "check": {
    "id": 85975,
    "kind": "uptime",
    "name": "API health",
    "type": "http",
    "host": "api.example.com",
    "status": "up",
    "paused": false,
    "intervalMinutes": 1,
    "tags": [
      "production"
    ],
    "regions": [
      "EU",
      "NA"
    ],
    "ipv6": false,
    "contactIds": [
      111250
    ],
    "teamIds": [
      123456
    ],
    "teams": [
      {
        "id": 123456,
        "name": "On-call"
      }
    ],
    "integrationIds": [],
    "notifyAfterFailures": 2,
    "notifyAgainEvery": 0,
    "notifyWhenBackUp": true,
    "responseTimeThresholdMs": 30000,
    "customMessage": "Page the on-call engineer",
    "url": "/health",
    "encryption": true,
    "port": 443,
    "shouldContain": "ok",
    "requestHeaders": {
      "User-Agent": "Pingdom.com_bot_version_1.4_(http://www.pingdom.com/)"
    },
    "verifyCertificate": true,
    "sslDownDaysBefore": 7,
    "createdAt": "2023-12-12T16:53:20Z",
    "lastTestAt": "2026-12-19T07:59:00Z",
    "lastResponseMs": 212,
    "lastErrorAt": "2026-12-19T06:00:00Z",
    "lastDownStart": "2026-12-19T05:57:00Z",
    "lastDownEnd": "2026-12-19T06:05:00Z"
  }
}
```

Request: a transaction check (passwords in its steps are hidden).

```json
{
  "checkId": 3,
  "kind": "transaction"
}
```

Pingdom calls: `GET /tms/check/3`.

Response:

```json
{
  "check": {
    "id": 3,
    "kind": "transaction",
    "name": "Login flow",
    "type": "script",
    "status": "up",
    "paused": false,
    "intervalMinutes": 10,
    "region": "eu",
    "tags": [
      "production"
    ],
    "severity": "high",
    "contactIds": [
      111250
    ],
    "teamIds": [
      123456
    ],
    "integrationIds": [],
    "notifyAfterFailures": 1,
    "customMessage": "Login is broken",
    "steps": [
      {
        "fn": "go_to",
        "args": {
          "url": "https://app.example.com/login"
        }
      },
      {
        "fn": "fill",
        "args": {
          "input": "#email",
          "value": "monitor@example.com"
        }
      },
      {
        "fn": "fill",
        "args": {
          "input": "#password",
          "value": "********"
        }
      },
      {
        "fn": "basic_auth",
        "args": {
          "username": "staging",
          "password": "********"
        }
      },
      {
        "fn": "click",
        "args": {
          "element": "Sign in"
        }
      },
      {
        "fn": "url",
        "args": {
          "url": "https://app.example.com/dashboard"
        }
      }
    ],
    "createdAt": "2025-12-06T05:46:40Z",
    "modifiedAt": "2026-11-30T00:53:20Z",
    "lastDownStart": "2026-12-11T14:40:00Z",
    "lastDownEnd": "2026-12-11T14:50:00Z"
  }
}
```

## createCheck

A new uptime check (http, httpcustom, tcp, ping, dns, udp, smtp, pop3, imap) or transaction check, answered as getCheck shows it.

Request: an HTTPS check from European probes that alerts a team.

```json
{
  "type": "http",
  "name": "API health (EU)",
  "url": "https://api.example.com/health",
  "shouldContain": "ok",
  "intervalMinutes": 1,
  "tags": [
    "production"
  ],
  "regions": [
    "EU"
  ],
  "teamIds": [
    123456
  ]
}
```

Pingdom calls: `POST /checks`, then `GET /checks/138631?include_teams=true`.

Response:

```json
{
  "check": {
    "id": 138631,
    "kind": "uptime",
    "name": "API health (EU)",
    "type": "http",
    "host": "api.example.com",
    "status": "unknown",
    "paused": false,
    "intervalMinutes": 1,
    "tags": [
      "production"
    ],
    "regions": [
      "EU"
    ],
    "ipv6": false,
    "contactIds": [],
    "teamIds": [
      123456
    ],
    "teams": [
      {
        "id": 123456,
        "name": "On-call"
      }
    ],
    "integrationIds": [],
    "notifyAfterFailures": 2,
    "notifyAgainEvery": 0,
    "notifyWhenBackUp": true,
    "responseTimeThresholdMs": 30000,
    "url": "/health",
    "encryption": true,
    "port": 443,
    "shouldContain": "ok",
    "requestHeaders": {},
    "verifyCertificate": true,
    "sslDownDaysBefore": 0,
    "createdAt": "2026-12-19T08:00:00Z"
  }
}
```

Request: a transaction check that adds to a cart.

```json
{
  "type": "transaction",
  "name": "Checkout flow",
  "steps": [
    {
      "fn": "go_to",
      "args": {
        "url": "https://shop.example.com/"
      }
    },
    {
      "fn": "click",
      "args": {
        "element": "Add to cart"
      }
    },
    {
      "fn": "exists",
      "args": {
        "element": "#cart-count"
      }
    }
  ],
  "intervalMinutes": 20,
  "region": "us-east",
  "contactIds": [
    111250
  ],
  "tags": [
    "production"
  ]
}
```

Pingdom calls: `POST /tms/check`, then `GET /tms/check/4`.

Response:

```json
{
  "check": {
    "id": 4,
    "kind": "transaction",
    "name": "Checkout flow",
    "type": "script",
    "status": "unknown",
    "paused": false,
    "intervalMinutes": 20,
    "region": "us-east",
    "tags": [
      "production"
    ],
    "severity": "high",
    "contactIds": [
      111250
    ],
    "teamIds": [],
    "integrationIds": [],
    "notifyAfterFailures": 1,
    "customMessage": "",
    "steps": [
      {
        "fn": "go_to",
        "args": {
          "url": "https://shop.example.com/"
        }
      },
      {
        "fn": "click",
        "args": {
          "element": "Add to cart"
        }
      },
      {
        "fn": "exists",
        "args": {
          "element": "#cart-count"
        }
      }
    ],
    "createdAt": "2026-12-19T08:00:00Z",
    "modifiedAt": "2026-12-19T08:00:00Z"
  }
}
```

## updateCheck

Changes the settings given of an uptime or transaction check, keeping the rest, and answers the check as it is now.

Request: test every 5 minutes, add a tag and a request header.

```json
{
  "checkId": 85975,
  "intervalMinutes": 5,
  "addTags": [
    "critical"
  ],
  "requestHeaders": {
    "X-Health-Probe": "pingdom"
  }
}
```

Pingdom calls: `PUT /checks/85975`, then `GET /checks/85975?include_teams=true`.

Response:

```json
{
  "check": {
    "id": 85975,
    "kind": "uptime",
    "name": "API health",
    "type": "http",
    "host": "api.example.com",
    "status": "up",
    "paused": false,
    "intervalMinutes": 5,
    "tags": [
      "production",
      "critical"
    ],
    "regions": [
      "EU",
      "NA"
    ],
    "ipv6": false,
    "contactIds": [
      111250
    ],
    "teamIds": [
      123456
    ],
    "teams": [
      {
        "id": 123456,
        "name": "On-call"
      }
    ],
    "integrationIds": [],
    "notifyAfterFailures": 2,
    "notifyAgainEvery": 0,
    "notifyWhenBackUp": true,
    "responseTimeThresholdMs": 30000,
    "customMessage": "Page the on-call engineer",
    "url": "/health",
    "encryption": true,
    "port": 443,
    "shouldContain": "ok",
    "requestHeaders": {
      "X-Health-Probe": "pingdom"
    },
    "verifyCertificate": true,
    "sslDownDaysBefore": 7,
    "createdAt": "2023-12-12T16:53:20Z",
    "lastTestAt": "2026-12-19T07:59:00Z",
    "lastResponseMs": 212,
    "lastErrorAt": "2026-12-19T06:00:00Z",
    "lastDownStart": "2026-12-19T05:57:00Z",
    "lastDownEnd": "2026-12-19T06:05:00Z"
  }
}
```

Request: run a transaction check every 20 minutes (its other settings are written back as they are).

```json
{
  "checkId": 3,
  "kind": "transaction",
  "intervalMinutes": 20
}
```

Pingdom calls: `GET /tms/check/3`, then `PUT /tms/check/3`.

Response:

```json
{
  "check": {
    "id": 3,
    "kind": "transaction",
    "name": "Login flow",
    "type": "script",
    "status": "up",
    "paused": false,
    "intervalMinutes": 20,
    "region": "eu",
    "tags": [
      "production"
    ],
    "severity": "high",
    "contactIds": [
      111250
    ],
    "teamIds": [
      123456
    ],
    "integrationIds": [],
    "notifyAfterFailures": 1,
    "customMessage": "Login is broken",
    "steps": [
      {
        "fn": "go_to",
        "args": {
          "url": "https://app.example.com/login"
        }
      },
      {
        "fn": "fill",
        "args": {
          "input": "#email",
          "value": "monitor@example.com"
        }
      },
      {
        "fn": "fill",
        "args": {
          "input": "#password",
          "value": "********"
        }
      },
      {
        "fn": "basic_auth",
        "args": {
          "username": "staging",
          "password": "********"
        }
      },
      {
        "fn": "click",
        "args": {
          "element": "Sign in"
        }
      },
      {
        "fn": "url",
        "args": {
          "url": "https://app.example.com/dashboard"
        }
      }
    ],
    "createdAt": "2025-12-06T05:46:40Z",
    "modifiedAt": "2026-12-19T08:00:00Z",
    "lastDownStart": "2026-12-11T14:40:00Z",
    "lastDownEnd": "2026-12-11T14:50:00Z"
  }
}
```

## pauseChecks

Pauses (or resumes) uptime and transaction checks by id or tag, as before a deploy, saying for each whether it worked.

Request: pause every check tagged deploy.

```json
{
  "paused": true,
  "tags": [
    "deploy"
  ]
}
```

Pingdom calls: `GET /checks?include_tags=true&include_severity=true&tags=deploy`, then `GET /tms/check?limit=1000&tags=deploy`, then `PUT /checks`, then `GET /tms/check/3`, then `PUT /tms/check/3`.

Response:

```json
{
  "paused": true,
  "results": [
    {
      "id": 85975,
      "kind": "uptime",
      "paused": true
    },
    {
      "id": 85976,
      "kind": "uptime",
      "paused": true
    },
    {
      "id": 3,
      "kind": "transaction",
      "paused": true
    }
  ]
}
```

Request: resume one check.

```json
{
  "paused": false,
  "checkIds": [
    85976
  ]
}
```

Pingdom calls: `PUT /checks`.

Response:

```json
{
  "paused": false,
  "results": [
    {
      "id": 85976,
      "kind": "uptime",
      "paused": false
    }
  ]
}
```

## deleteChecks

Deletes uptime and transaction checks with all their results (cannot be undone), saying for each whether it worked.

Request: delete two uptime checks and a transaction check that is already gone.

```json
{
  "checkIds": [
    85976,
    85977
  ],
  "transactionCheckIds": [
    9
  ]
}
```

Pingdom calls: `DELETE /checks?delcheckids=85976%2C85977`, then `DELETE /tms/check/9`.

Response:

```json
{
  "deleted": 2,
  "results": [
    {
      "id": 85976,
      "kind": "uptime",
      "deleted": true
    },
    {
      "id": 85977,
      "kind": "uptime",
      "deleted": true
    },
    {
      "id": 9,
      "kind": "transaction",
      "error": "Pingdom answered 404: Check not found"
    }
  ]
}
```

## getCheckReport

A period's uptime percentage, downtime, outages and average response time for one check of either kind, with a series by hour, day or week.

Request: an uptime check's last week, by day (Pingdom answers each day; two shown).

```json
{
  "checkId": 85975,
  "from": "7daysAgo"
}
```

Pingdom calls: `GET /summary.average/85975?from=1797033600&to=1797667200&includeuptime=true`, then `GET /summary.outage/85975?from=1797033600&to=1797667200`, then `GET /summary.performance/85975?from=1797033600&to=1797667200&resolution=day&includeuptime=true`.

Response:

```json
{
  "checkId": 85975,
  "kind": "uptime",
  "from": "2026-12-12T00:00:00Z",
  "to": "2026-12-19T08:00:00Z",
  "resolution": "day",
  "uptimePercent": 99.924,
  "upSeconds": 633120,
  "downSeconds": 480,
  "unknownSeconds": 0,
  "averageResponseMs": 231,
  "outageCount": 1,
  "outages": [
    {
      "from": "2026-12-19T05:57:00Z",
      "to": "2026-12-19T06:05:00Z",
      "durationSeconds": 480
    }
  ],
  "intervals": [
    {
      "start": "2026-12-12T00:00:00Z",
      "averageResponseMs": 225,
      "upSeconds": 86400,
      "downSeconds": 0,
      "unmonitoredSeconds": 0
    },
    {
      "start": "2026-12-13T00:00:00Z",
      "averageResponseMs": 227,
      "upSeconds": 86400,
      "downSeconds": 0,
      "unmonitoredSeconds": 0
    },
    {
      "start": "2026-12-14T00:00:00Z",
      "averageResponseMs": 229,
      "upSeconds": 86400,
      "downSeconds": 0,
      "unmonitoredSeconds": 0
    }
  ]
}
```

Request: a transaction check's last 24 hours, by hour.

```json
{
  "checkId": 3,
  "kind": "transaction",
  "from": "24hoursAgo"
}
```

Pingdom calls: `GET /tms/check/3/report/status?from=2026-12-18T08%3A00%3A00Z&to=2026-12-19T08%3A00%3A00Z`, then `GET /tms/check/3/report/performance?from=2026-12-18T08%3A00%3A00Z&to=2026-12-19T08%3A00%3A00Z&resolution=hour&include_uptime=true`.

Response:

```json
{
  "checkId": 3,
  "kind": "transaction",
  "from": "2026-12-18T08:00:00Z",
  "to": "2026-12-19T08:00:00Z",
  "resolution": "hour",
  "name": "Login flow",
  "uptimePercent": 97.917,
  "upSeconds": 84600,
  "downSeconds": 1800,
  "unknownSeconds": 0,
  "averageResponseMs": 1946,
  "outageCount": 1,
  "outages": [
    {
      "from": "2026-12-18T21:10:00Z",
      "to": "2026-12-18T21:40:00Z",
      "durationSeconds": 1800,
      "errorInStep": 5,
      "message": "URL should be 'https://app.example.com/dashboard' but is 'https://app.example.com/login?error=1'"
    }
  ],
  "intervals": [
    {
      "start": "2026-12-18T20:00:00Z",
      "averageResponseMs": 1840,
      "upSeconds": 3600,
      "downSeconds": 0,
      "unmonitoredSeconds": 0
    },
    {
      "start": "2026-12-18T21:00:00Z",
      "averageResponseMs": 2210,
      "upSeconds": 1800,
      "downSeconds": 1800,
      "unmonitoredSeconds": 0
    },
    {
      "start": "2026-12-18T22:00:00Z",
      "averageResponseMs": 1790,
      "upSeconds": 3600,
      "downSeconds": 0,
      "unmonitoredSeconds": 0
    }
  ]
}
```

## getCheckResults

An uptime check's raw test results (newest first): when, from which probe, up or down, how fast and Pingdom's reason.

Request: why a check went down this morning.

```json
{
  "checkId": 85975,
  "from": "2026-12-19T05:50:00Z",
  "to": "2026-12-19T06:10:00Z",
  "status": [
    "down"
  ],
  "limit": 2
}
```

Pingdom calls: `GET /results/85975?from=1797659400&to=1797660600&limit=2&offset=0&status=down`, then `GET /probes`.

Response:

```json
{
  "checkId": 85975,
  "from": "2026-12-19T05:50:00Z",
  "to": "2026-12-19T06:10:00Z",
  "count": 2,
  "results": [
    {
      "time": "2026-12-19T06:04:00Z",
      "status": "down",
      "responseMs": 0,
      "probeId": 33,
      "probe": "Stockholm, Sweden",
      "statusDesc": "Timeout (> 30s)",
      "statusDescLong": "Timeout (> 30000 ms)"
    },
    {
      "time": "2026-12-19T06:03:00Z",
      "status": "down",
      "responseMs": 0,
      "probeId": 64,
      "probe": "Dallas 4, TX",
      "statusDesc": "HTTP Server Error 503",
      "statusDescLong": "HTTP/1.1 503 Service Unavailable"
    }
  ],
  "nextOffset": 2
}
```

## listAlerts

The alerts Pingdom sent in a period (newest first): which check, to whom, how (email, SMS, app) and whether they arrived.

Request: the alerts about one check since yesterday.

```json
{
  "from": "yesterday",
  "checkIds": [
    85975
  ]
}
```

Pingdom calls: `GET /actions?from=1797552000&to=1797667200&limit=100&offset=0&checkids=85975`, then `GET /checks`.

Response:

```json
{
  "from": "2026-12-18T00:00:00Z",
  "to": "2026-12-19T08:00:00Z",
  "count": 2,
  "alerts": [
    {
      "time": "2026-12-19T06:05:00Z",
      "checkId": 85975,
      "check": "API health",
      "user": "Jane Ops",
      "userId": 111250,
      "via": "email",
      "status": "delivered",
      "message": "up",
      "messageFull": "PingdomAlert UP: API health (api.example.com) is UP again at 2026-12-19 06:05:00 UTC, after 8m of downtime.",
      "sentTo": "jane@example.com",
      "charged": false
    },
    {
      "time": "2026-12-19T05:59:00Z",
      "checkId": 85975,
      "check": "API health",
      "user": "Jane Ops",
      "userId": 111250,
      "via": "sms",
      "status": "delivered",
      "message": "down",
      "messageFull": "PingdomAlert DOWN: API health (api.example.com) is down since 2026-12-19 05:57:00 UTC.",
      "sentTo": "46-701234567",
      "charged": true
    }
  ]
}
```

## listMaintenance

The maintenance windows (when alerts are muted), each with its checks and the occurrences due in a period.

Request: the windows and what is due in the next 30 days.

```json
{}
```

Pingdom calls: `GET /maintenance?orderby=from&order=asc`, then `GET /maintenance.occurrences?from=1797667200&to=1800259200`.

Response:

```json
{
  "from": "2026-12-19T08:00:00Z",
  "to": "2027-01-18T08:00:00Z",
  "count": 2,
  "windows": [
    {
      "id": 777,
      "description": "Database upgrade",
      "from": "2026-12-20T22:00:00Z",
      "to": "2026-12-20T23:30:00Z",
      "recurrence": "none",
      "repeatEvery": 0,
      "effectiveTo": "2026-12-20T23:30:00Z",
      "checkIds": [
        85975,
        85976
      ],
      "transactionCheckIds": [
        3
      ],
      "occurrences": [
        {
          "id": 455,
          "from": "2026-12-20T22:00:00Z",
          "to": "2026-12-20T23:30:00Z"
        }
      ]
    },
    {
      "id": 778,
      "description": "Weekly patching",
      "from": "2026-12-22T02:00:00Z",
      "to": "2026-12-22T03:00:00Z",
      "recurrence": "week",
      "repeatEvery": 1,
      "effectiveTo": "2027-06-30T00:00:00Z",
      "checkIds": [
        85977
      ],
      "transactionCheckIds": [],
      "occurrences": [
        {
          "id": 456,
          "from": "2026-12-22T02:00:00Z",
          "to": "2026-12-22T03:00:00Z"
        },
        {
          "id": 457,
          "from": "2026-12-29T02:00:00Z",
          "to": "2026-12-29T03:00:00Z"
        },
        {
          "id": 458,
          "from": "2027-01-05T02:00:00Z",
          "to": "2027-01-05T03:00:00Z"
        },
        {
          "id": 459,
          "from": "2027-01-12T02:00:00Z",
          "to": "2027-01-12T03:00:00Z"
        }
      ]
    }
  ]
}
```

## scheduleMaintenance

A new maintenance window, once or recurring, during which the checks given raise no alerts.

Request: mute three checks during tomorrow night's database upgrade.

```json
{
  "description": "Database upgrade",
  "from": "2026-12-20T22:00:00Z",
  "to": "2026-12-20T23:30:00Z",
  "checkIds": [
    85975,
    85976
  ],
  "transactionCheckIds": [
    3
  ]
}
```

Pingdom calls: `POST /maintenance`.

Response:

```json
{
  "window": {
    "id": 777,
    "description": "Database upgrade",
    "from": "2026-12-20T22:00:00Z",
    "to": "2026-12-20T23:30:00Z",
    "recurrence": "none",
    "checkIds": [
      85975,
      85976
    ],
    "transactionCheckIds": [
      3
    ]
  }
}
```

## updateMaintenance

Changes a maintenance window's settings (those given), or moves one occurrence of it.

Request: the upgrade needs another hour.

```json
{
  "windowId": 777,
  "to": "2026-12-21T00:30:00Z"
}
```

Pingdom calls: `PUT /maintenance/777`.

Response:

```json
{
  "windowId": 777,
  "changed": [
    "to"
  ],
  "message": "Maintenance window successfully modified!"
}
```

Request: start one occurrence now.

```json
{
  "occurrenceId": 456,
  "from": "now",
  "to": "2026-12-19T10:00:00Z"
}
```

Pingdom calls: `PUT /maintenance.occurrences/456`.

Response:

```json
{
  "occurrenceId": 456,
  "changed": [
    "from",
    "to"
  ],
  "message": "Occurrence successfully modified!"
}
```

## deleteMaintenance

Deletes future maintenance windows or single occurrences of them (past ones stay), saying what Pingdom answered.

Request: cancel a window.

```json
{
  "windowIds": [
    777
  ]
}
```

Pingdom calls: `DELETE /maintenance?maintenanceids=777`.

Response:

```json
{
  "results": [
    {
      "windowIds": [
        777
      ],
      "deleted": true,
      "message": "1 maintenance windows successfully deleted."
    }
  ]
}
```

## listContacts

Everyone who can get alerts, with their email, SMS and app targets and teams, and every team with its members.

Request: who gets alerts.

```json
{}
```

Pingdom calls: `GET /alerting/contacts`, then `GET /alerting/teams`.

Response:

```json
{
  "contacts": [
    {
      "id": 111250,
      "name": "Jane Ops",
      "type": "user",
      "owner": true,
      "paused": false,
      "emails": [
        {
          "address": "jane@example.com",
          "severity": "high"
        },
        {
          "address": "jane@example.com",
          "severity": "low"
        }
      ],
      "phones": [
        {
          "countryCode": "46",
          "number": "701234567",
          "provider": "nexmo",
          "severity": "high"
        }
      ],
      "devices": [],
      "teams": [
        {
          "id": 123456,
          "name": "On-call"
        }
      ]
    }
  ],
  "teams": [
    {
      "id": 123456,
      "name": "On-call",
      "members": [
        {
          "id": 111250,
          "name": "Jane Ops",
          "type": "user"
        }
      ]
    }
  ]
}
```

## saveContact

A new alert contact with email and SMS targets, or changes to one (targets given replace those of that medium), answered as listContacts shows it.

Request: a new contact who gets every alert by email and urgent ones by SMS.

```json
{
  "name": "Sam Night",
  "emails": [
    {
      "address": "sam@example.com"
    }
  ],
  "phones": [
    {
      "countryCode": "+1",
      "number": "555-123-4567",
      "severity": "high"
    }
  ]
}
```

Pingdom calls: `POST /alerting/contacts`, then `GET /alerting/contacts/12345678`.

Response:

```json
{
  "contact": {
    "id": 12345678,
    "name": "Sam Night",
    "type": "contact",
    "owner": false,
    "paused": false,
    "emails": [
      {
        "address": "sam@example.com",
        "severity": "high"
      },
      {
        "address": "sam@example.com",
        "severity": "low"
      }
    ],
    "phones": [
      {
        "countryCode": "1",
        "number": "5551234567",
        "provider": "nexmo",
        "severity": "high"
      }
    ],
    "devices": [],
    "teams": []
  }
}
```

Request: pause a contact's alerts while they are away.

```json
{
  "contactId": 12345678,
  "paused": true
}
```

Pingdom calls: `GET /alerting/contacts/12345678`, then `PUT /alerting/contacts/12345678`.

Response:

```json
{
  "contact": {
    "id": 12345678,
    "name": "Sam Night",
    "type": "contact",
    "owner": false,
    "paused": true,
    "emails": [
      {
        "address": "sam@example.com",
        "severity": "high"
      },
      {
        "address": "sam@example.com",
        "severity": "low"
      }
    ],
    "phones": [
      {
        "countryCode": "1",
        "number": "5551234567",
        "provider": "nexmo",
        "severity": "high"
      }
    ],
    "devices": [],
    "teams": []
  }
}
```

## saveTeam

A new alert team, or changes to one (its name, its members, or members added and removed), answered as listContacts shows it.

Request: a new team.

```json
{
  "name": "Database",
  "memberIds": [
    111250,
    12345678
  ]
}
```

Pingdom calls: `POST /alerting/teams`, then `GET /alerting/teams/7654321`.

Response:

```json
{
  "team": {
    "id": 7654321,
    "name": "Database",
    "members": [
      {
        "id": 111250,
        "name": "Jane Ops",
        "type": "user"
      },
      {
        "id": 12345678,
        "name": "Sam Night",
        "type": "contact"
      }
    ]
  }
}
```

Request: add someone to the on-call team.

```json
{
  "teamId": 123456,
  "addMemberIds": [
    12345678
  ]
}
```

Pingdom calls: `GET /alerting/teams/123456`, then `PUT /alerting/teams/123456`.

Response:

```json
{
  "team": {
    "id": 123456,
    "name": "On-call",
    "members": [
      {
        "id": 111250,
        "name": "Jane Ops",
        "type": "user"
      },
      {
        "id": 12345678,
        "name": "Sam Night",
        "type": "contact"
      }
    ]
  }
}
```

## deleteContacts

Deletes alert contacts and teams (cannot be undone), saying for each whether it worked.

Request: remove a contact and a team.

```json
{
  "contactIds": [
    12345678
  ],
  "teamIds": [
    7654321
  ]
}
```

Pingdom calls: `DELETE /alerting/contacts/12345678`, then `DELETE /alerting/teams/7654321`.

Response:

```json
{
  "deleted": 2,
  "results": [
    {
      "id": 12345678,
      "kind": "contact",
      "deleted": true
    },
    {
      "id": 7654321,
      "kind": "team",
      "deleted": true
    }
  ]
}
```

## runTest

Tests a URL or host once now from one Pingdom probe (or a region's), or runs a traceroute to it: is it down for everyone?

Request: is the health page up from Europe?

```json
{
  "target": "https://www.example.com/health",
  "region": "EU",
  "shouldContain": "ok"
}
```

Pingdom calls: `GET /single?host=www.example.com&type=http&probe_filters=region%3A%20EU&url=%2Fhealth&encryption=true&shouldcontain=ok`.

Response:

```json
{
  "target": "https://www.example.com/health",
  "type": "http",
  "status": "up",
  "responseMs": 73,
  "statusDesc": "OK",
  "statusDescLong": "OK",
  "probeId": 33,
  "probe": "Stockholm, Sweden"
}
```

Request: a traceroute from Dallas.

```json
{
  "target": "example.com",
  "type": "traceroute",
  "probeId": 64
}
```

Pingdom calls: `GET /traceroute?host=example.com&probeid=64`.

Response:

```json
{
  "target": "example.com",
  "type": "traceroute",
  "probeId": 64,
  "probe": "Dallas 4, TX",
  "traceroute": "traceroute to example.com (93.184.215.14), 30 hops max, 40 byte packets\n 1  10.0.0.1  0.412 ms\n 2  93.184.215.14  31.880 ms"
}
```

## getAccount

The account's check slots (used and free) and SMS credits, and Pingdom's probe servers with their region and IP addresses.

Request: how many checks are left, and the probes (two shown).

```json
{}
```

Pingdom calls: `GET /credits`, then `GET /probes?onlyactive=true`.

Response:

```json
{
  "credits": {
    "checkLimit": 50,
    "availableChecks": 12,
    "usedUptimeChecks": 36,
    "usedTransactionChecks": 2,
    "availableSms": 180,
    "availableSmsTests": 7,
    "autoFillSms": false,
    "autoFillSmsAmount": 0,
    "autoFillSmsWhenLeft": 0,
    "maxSmsOverage": 0,
    "availableRumSites": 4,
    "usedRumSites": 1
  },
  "probeCount": 2,
  "probes": [
    {
      "id": 33,
      "name": "Stockholm, Sweden",
      "city": "Stockholm",
      "country": "Sweden",
      "countryIso": "SE",
      "region": "EU",
      "active": true,
      "ip": "185.39.146.215",
      "ipv6": "2a02:6ea0:c305::4041",
      "hostname": "s433.pingdom.com"
    },
    {
      "id": 64,
      "name": "Dallas 4, TX",
      "city": "Dallas",
      "country": "United States",
      "countryIso": "US",
      "region": "NA",
      "active": true,
      "ip": "199.87.228.66",
      "ipv6": "",
      "hostname": "s463.pingdom.com"
    }
  ]
}
```
