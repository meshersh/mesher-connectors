---
name: sendgrid-email
description: "How to use the sendgrid connector: send transactional email from text, HTML or a dynamic template with its data (one message or one per recipient), find templates and the variables they need, add or update Marketing contacts into lists, find and remove contacts, create, send, schedule and list Single Sends (campaigns) with their stats, read email stats by day, week, month or category, and check or lift bounces, blocks, spam reports and unsubscribes, with worked request/response examples for sendEmail, findTemplates, getMarketingSetup, saveContacts, findContacts, removeContacts, getContactJob, createSingleSend, scheduleSingleSend, listSingleSends, getEmailStats, findSuppressions and removeSuppression. Use before sending email or running campaigns with Twilio SendGrid through mesher, or when asking why an address gets no email."
---

# SendGrid

| You want | Call | Read from the answer |
|---|---|---|
| To send an email (receipt, alert, reply) | `sendEmail` | `accepted`, `messageId` |
| The dynamic template to use, and the data it needs | `findTemplates` (then with `templateId`) | `templates[].id`, `activeVersion.variables` |
| Lists, segments, senders, unsubscribe groups, custom fields | `getMarketingSetup` | `lists[]`, `senders[]`, `unsubscribeGroups[]`, `customFields[]` |
| To add or update contacts, into a list | `saveContacts` | `jobId`, `lists[].created` |
| A contact by email, or everyone matching a filter | `findContacts` | `contacts[]`, `notFound` |
| To take contacts off a list, or delete them | `removeContacts` | `jobId`, `action` |
| Whether a contacts job finished | `getContactJob` | `status`, `results` |
| To create (and send or schedule) a campaign | `createSingleSend` | `singleSend.id`, `singleSend.status` |
| To send, reschedule or unschedule a campaign | `scheduleSingleSend` | `status`, `sendAt` |
| Campaigns and how they did | `listSingleSends` | `singleSends[].status`, `singleSends[].stats` |
| Delivery, open and click numbers over time | `getEmailStats` | `totals`, `rates`, `periods[]` |
| Why an address gets no email; recent bounces | `findSuppressions` | `suppressed`, `bounces[]`, `groupUnsubscribes[]`, `entries[]` |
| To let an address get email again | `removeSuppression` | `removed`, `notListed` |

- **Setup.** The API key is created in SendGrid under Settings > API Keys.
  A Restricted Access key needs a permission per area: Mail Send,
  Template Engine, Marketing, Stats and Suppressions. A tool that hits a
  missing permission gets `SendGrid answered 403: access forbidden`.
  `getMarketingSetup` names such sections in `unavailable` and still
  answers the rest. An EU regional subuser sets the `region` input to
  `eu` in the connector's settings. SendGrid documents the Marketing Campaigns endpoints (contacts,
  lists, segments, Single Sends) on the global host only.
- **Sending.** `from` must be a verified sender: a Single Sender, or an
  address on an authenticated domain. Recipients are emails or
  `{email, name}`. One call takes up to 1000 (to, cc and bcc), and an
  address may appear only once. By default everyone gets one message and
  sees the other `to` recipients. With `separately: true`, each `to`
  recipient gets their own message, which a newsletter or personal note
  wants. Give `text` and/or `html` with a `subject`, or a `templateId`.
  `sendAt` schedules up to 72 hours ahead. `sandbox: true` only checks the
  request. `accepted: true` means SendGrid queued the email, not that it
  was delivered. Use `findSuppressions` and `getEmailStats` to see what
  happened.
- **Dynamic templates.** Their ids start with `d-`. `findTemplates` with a
  `templateId` lists in `variables` the handlebars names the active
  version uses. Pass those names in `dynamicData`, which goes to every
  recipient, or in a recipient's own `data` (with `separately`), which is
  merged over `dynamicData`. `{{#each items}}` wants a list; the template's
  subject comes from the template.
- **Unsubscribes.** Marketing-style email should carry
  `unsubscribeGroupId` (from `getMarketingSetup`). Members of that group
  are skipped, and the email gets the group's unsubscribe link. A
  Single Send needs `unsubscribeGroup` or `customUnsubscribeUrl` before it
  can go out. Its HTML can place the link with `{{{unsubscribe}}}`.
- **Contacts.** Contacts use SendGrid's snake_case fields (`first_name`,
  `state_province_region`, …). A contact is matched by email, which
  SendGrid stores in lower case. Fields left out keep their values.
  `custom_fields` take a field's name or id; the field must exist (see
  `customFields`). `lists` take names or ids, and a name that is not a
  list yet is created. Saving and removing are jobs: the contacts show up
  in `findContacts` (and lists' `contact_count`) a little later.
  `getContactJob` tells you when a job is `completed`, or `errored` with an
  `errors_url`. `findContacts` with `query` takes SGQL: `email LIKE
  'ada%'`, `CONTAINS(list_ids, '<id>')`, `first_name = 'Ada'`,
  `created_at > TIMESTAMP '2026-12-01T00:00:00Z'`. It answers the first 50
  matches, and `total` counts them all.
- **Single Sends.** `createSingleSend` without `sendAt` saves a draft,
  which may be incomplete. With `sendAt` (`"now"` or a time) it also needs
  content, recipients (`lists`, `segments` or `allContacts`), a `sender`
  and an unsubscribe option, and is checked before anything is created.
  Lists, segments, sender (id, from email or nickname) and unsubscribe
  group are matched by name or id. If scheduling fails after the draft
  was made, the error names the draft's id for `scheduleSingleSend`.
  `scheduleSingleSend` with `cancel: true` turns a scheduled send back
  into a draft. A send that has started (`triggered`) cannot be stopped.
- **Stats.** `listSingleSends` adds each campaign's totals: `requests`,
  `delivered`, `opens`, `unique_opens`, `clicks`, `unique_clicks`,
  `bounces`, `spam_reports`, `unsubscribes`. A draft's stats are `null`.
  `getEmailStats` covers all email (API and campaigns) between two dates.
  Its `rates` are fractions: `delivery` and `bounce` are of requests, and
  `uniqueOpen`, `uniqueClick`, `spamReport` and `unsubscribe` are of
  delivered. Apple Mail Privacy Protection inflates opens, so clicks are
  the firmer signal. With `categories` (up to 10, as set on the email),
  `byCategory` gives each one's totals.
- **Suppressions.** `findSuppressions` with `email` checks bounces,
  blocks, invalid emails, spam reports, the global unsubscribe and the
  unsubscribe groups. `suppressed: true` means SendGrid drops email to
  that address (or to those groups). With `kind`, it lists one list,
  newest first, by `since`/`until`, `search` (prefix) and
  `limit`/`offset` (`more: true`: raise `offset`).
  `removeSuppression` lifts the address off the lists in `from` and the
  `groups` named. Lift a spam report or an unsubscribe only when the
  recipient asked to get email again. Lifting a hard bounce without
  fixing the address only bounces again.
- **Limits.** SendGrid limits each endpoint separately and answers 429
  when one is exceeded; wait and retry. Times go in as ISO 8601 or Unix
  seconds. Suppression entries' `created` is Unix seconds; Single Sends,
  contacts and jobs answer ISO 8601.

## Worked examples

### sendEmail

Sends an email through Mail Send: text or HTML, or a dynamic template filled from data, to up to 1000 recipients at once or one message each, now or at a time up to 72 hours ahead.

Request:

```json
{
  "from": {
    "email": "orders@example.com",
    "name": "Example Store"
  },
  "to": [
    "ada@example.com"
  ],
  "templateId": "d-13b8f94fbcae4ec6b75270d6cb59f932",
  "dynamicData": {
    "first_name": "Ada",
    "order_id": "1042",
    "total": "$84.00"
  }
}
```

Also: `{"from": "news@example.com", "to": [{"email": "ada@example.com", "name": "Ada", "data": {"first_name": "Ada"}}, {"email": "alan@example.com", "data": {"first_name": "Alan"}}], "templateId": "d-13b8f94fbcae4ec6b75270d6cb59f932", "dynamicData": {"month": "December"}, "separately": true, "categories": ["newsletter"]}`

Also: `{"from": "support@example.com", "to": ["ada@example.com"], "cc": ["team@example.com"], "replyTo": "help@example.com", "subject": "Your ticket #311", "text": "Hi Ada, we fixed it.", "html": "<p>Hi Ada, we fixed it.</p>", "sendAt": "2026-12-22T09:00:00Z", "sandbox": true}`

Response:

```json
{
  "accepted": true,
  "messageId": "QMvR3bxYQ8-n2V-6m1gQyQ",
  "messages": 1,
  "recipients": 1,
  "sandbox": false,
  "sendAt": null
}
```

### findTemplates

Lists transactional templates (dynamic by default) with their versions, or reads one with its active version's subject, HTML, text and the variables its data needs.

Request:

```json
{}
```

Also: `{"templateId": "d-13b8f94fbcae4ec6b75270d6cb59f932"}`

Also: `{"generation": "all", "pageSize": 100}`

Response:

```json
{
  "templates": [
    {
      "id": "d-13b8f94fbcae4ec6b75270d6cb59f932",
      "name": "Order confirmation",
      "generation": "dynamic",
      "updatedAt": "2026-11-30 10:12:44",
      "activeVersion": {
        "id": "8c5d1e2f-3a4b-4c5d-8e9f-0a1b2c3d4e5f",
        "name": "v2",
        "subject": "Order {{order_id}} confirmed",
        "editor": "code",
        "updatedAt": "2026-11-30 10:12:44",
        "html": "<p>Hi {{first_name}}, your total is {{total}}.</p>{{#each items}}<p>{{this.name}}</p>{{/each}}",
        "text": "",
        "variables": [
          "order_id",
          "first_name",
          "total",
          "items"
        ]
      },
      "versions": [
        {
          "id": "8c5d1e2f-3a4b-4c5d-8e9f-0a1b2c3d4e5f",
          "name": "v2",
          "active": true,
          "subject": "Order {{order_id}} confirmed",
          "updatedAt": "2026-11-30 10:12:44"
        },
        {
          "id": "1b2c3d4e-5f60-4718-9a0b-c1d2e3f4a5b6",
          "name": "v1",
          "active": false,
          "subject": "Thanks for your order",
          "updatedAt": "2026-10-02 08:00:00"
        }
      ]
    }
  ],
  "nextPageToken": null
}
```

### getMarketingSetup

The contact lists, segments, verified senders, unsubscribe groups and custom contact fields, for targeting and sending.

Request:

```json
{}
```

Also: `{"include": ["lists", "senders"]}`

Response:

```json
{
  "lists": [
    {
      "id": "ca7a3796-e8a8-4029-9ccb-df8937940562",
      "name": "Newsletter",
      "contact_count": 1840
    }
  ],
  "segments": [
    {
      "id": "c8c2b9b2-8f4c-4c3a-9e1a-2b6c7c4d5e6f",
      "name": "Opened last 30 days",
      "contacts_count": 612,
      "parent_list_ids": [
        "ca7a3796-e8a8-4029-9ccb-df8937940562"
      ],
      "query_version": "2",
      "status": {
        "query_validation": "VALID"
      }
    }
  ],
  "senders": [
    {
      "id": 1234,
      "nickname": "Example News",
      "from_email": "news@example.com",
      "from_name": "Example News",
      "reply_to": "hello@example.com",
      "verified": true,
      "locked": false
    }
  ],
  "unsubscribeGroups": [
    {
      "id": 4521,
      "name": "Newsletter",
      "description": "Monthly news",
      "is_default": true,
      "unsubscribes": 87
    }
  ],
  "customFields": [
    {
      "id": "e1_T",
      "name": "plan",
      "field_type": "Text"
    }
  ]
}
```

### saveContacts

Adds or updates Marketing contacts (matched by email), into lists by name or id (a new name becomes a list), with custom fields by name; SendGrid applies it as a job.

Request:

```json
{
  "contacts": [
    {
      "email": "ada@example.com",
      "first_name": "Ada",
      "last_name": "Lovelace",
      "custom_fields": {
        "plan": "pro"
      }
    }
  ],
  "lists": [
    "Newsletter"
  ]
}
```

Also: `{"contacts": [{"email": "alan@example.com", "city": "Manchester"}, {"email": "grace@example.com", "first_name": "Grace"}], "lists": ["ca7a3796-e8a8-4029-9ccb-df8937940562", "Webinar 2027"]}`

Response:

```json
{
  "jobId": "3f2a1b0c-9d8e-4f7a-b6c5-d4e3f2a1b0c9",
  "contacts": 1,
  "lists": [
    {
      "id": "ca7a3796-e8a8-4029-9ccb-df8937940562",
      "name": "Newsletter",
      "created": false
    }
  ]
}
```

### findContacts

Finds Marketing contacts by email (primary or alternate, up to 100) or by an SGQL query (the first 50 matches).

Request:

```json
{
  "emails": [
    "ada@example.com",
    "nobody@example.com"
  ]
}
```

Also: `{"query": "email LIKE '%@example.com' AND CONTAINS(list_ids, 'ca7a3796-e8a8-4029-9ccb-df8937940562')"}`

Response:

```json
{
  "contacts": [
    {
      "id": "7f3c9e2a-41d8-4b6a-9c0e-5d2f8a1b3c4d",
      "email": "ada@example.com",
      "first_name": "Ada",
      "last_name": "Lovelace",
      "alternate_emails": [],
      "city": "London",
      "country": "UK",
      "list_ids": [
        "ca7a3796-e8a8-4029-9ccb-df8937940562"
      ],
      "segment_ids": [],
      "custom_fields": {
        "plan": "pro"
      },
      "created_at": "2026-11-02T15:25:47Z",
      "updated_at": "2026-12-18T09:02:11Z"
    }
  ],
  "total": 1,
  "notFound": [
    "nobody@example.com"
  ]
}
```

### removeContacts

Takes contacts (by email or id) off one list, or with no list deletes them from Marketing Campaigns; SendGrid applies it as a job.

Request:

```json
{
  "emails": [
    "ada@example.com"
  ],
  "list": "Newsletter"
}
```

Also: `{"contactIds": ["7f3c9e2a-41d8-4b6a-9c0e-5d2f8a1b3c4d"]}`

Response:

```json
{
  "jobId": "3f2a1b0c-9d8e-4f7a-b6c5-d4e3f2a1b0c9",
  "action": "removedFromList",
  "list": {
    "id": "ca7a3796-e8a8-4029-9ccb-df8937940562",
    "name": "Newsletter"
  },
  "contactIds": [
    "7f3c9e2a-41d8-4b6a-9c0e-5d2f8a1b3c4d"
  ],
  "notFound": []
}
```

### getContactJob

How a contacts upsert or deletion job went: pending, completed, errored or failed, with its counts.

Request:

```json
{
  "jobId": "3f2a1b0c-9d8e-4f7a-b6c5-d4e3f2a1b0c9"
}
```

Response:

```json
{
  "id": "3f2a1b0c-9d8e-4f7a-b6c5-d4e3f2a1b0c9",
  "status": "completed",
  "job_type": "upsert",
  "results": {
    "requested_count": 1,
    "created_count": 0,
    "updated_count": 1,
    "errored_count": 0
  },
  "started_at": "2026-12-19T03:30:00Z",
  "finished_at": "2026-12-19T03:30:41Z"
}
```

### createSingleSend

Creates a Marketing Single Send (a campaign) with lists, segments, sender and unsubscribe group by name, and with sendAt sends it now or schedules it.

Request:

```json
{
  "name": "December newsletter",
  "subject": "What's new in December",
  "html": "<h1>Hello {{first_name}}</h1><p>…</p><a href=\"{{{unsubscribe}}}\">Unsubscribe</a>",
  "sender": "news@example.com",
  "lists": [
    "Newsletter"
  ],
  "unsubscribeGroup": "Newsletter",
  "categories": [
    "newsletter"
  ],
  "sendAt": "2026-12-22T09:00:00Z"
}
```

Also: `{"name": "Webinar invite (draft)", "designId": "e8a5b2c1-0d9e-4f3a-8b7c-6d5e4f3a2b1c", "segments": ["Opened last 30 days"]}`

Response:

```json
{
  "singleSend": {
    "id": "27c21bbf-a12c-440b-b8bf-c526975328ca",
    "name": "December newsletter",
    "status": "scheduled",
    "categories": [
      "newsletter"
    ],
    "send_at": "2026-12-22T09:00:00Z",
    "send_to": {
      "list_ids": [
        "ca7a3796-e8a8-4029-9ccb-df8937940562"
      ],
      "segment_ids": [],
      "all": false
    },
    "updated_at": "2026-12-19T03:40:00Z",
    "created_at": "2026-12-19T03:40:00Z",
    "email_config": {
      "subject": "What's new in December",
      "html_content": "<h1>Hello {{first_name}}</h1><p>…</p><a href=\"{{{unsubscribe}}}\">Unsubscribe</a>",
      "plain_content": "",
      "generate_plain_content": true,
      "editor": "code",
      "suppression_group_id": 4521,
      "custom_unsubscribe_url": null,
      "sender_id": 1234,
      "ip_pool": null
    }
  },
  "scheduled": true
}
```

### scheduleSingleSend

Sends a Single Send now, schedules it for a time, or with cancel takes a scheduled one back to a draft.

Request:

```json
{
  "id": "27c21bbf-a12c-440b-b8bf-c526975328ca",
  "sendAt": "now"
}
```

Also: `{"id": "27c21bbf-a12c-440b-b8bf-c526975328ca", "sendAt": "2026-12-22T09:00:00-05:00"}`

Also: `{"id": "27c21bbf-a12c-440b-b8bf-c526975328ca", "cancel": true}`

Response:

```json
{
  "id": "27c21bbf-a12c-440b-b8bf-c526975328ca",
  "status": "scheduled",
  "sendAt": "2026-12-22T14:00:00Z"
}
```

### listSingleSends

Lists Single Sends (campaigns) with their status and, once sent, their stats: requests, delivered, opens, clicks, bounces, spam reports and unsubscribes.

Request:

```json
{}
```

Also: `{"pageSize": 10, "stats": false}`

Response:

```json
{
  "singleSends": [
    {
      "id": "27c21bbf-a12c-440b-b8bf-c526975328ca",
      "name": "December newsletter",
      "abtest": null,
      "status": "triggered",
      "categories": [
        "newsletter"
      ],
      "send_at": "2026-12-01T09:00:00Z",
      "is_abtest": false,
      "updated_at": "2026-12-01T09:00:05Z",
      "created_at": "2026-11-28T16:20:00Z",
      "stats": {
        "bounce_drops": 0,
        "bounces": 12,
        "clicks": 640,
        "delivered": 9810,
        "invalid_emails": 3,
        "opens": 5210,
        "requests": 9840,
        "spam_report_drops": 0,
        "spam_reports": 2,
        "unique_clicks": 512,
        "unique_opens": 4021,
        "unsubscribes": 18
      }
    }
  ],
  "nextPageToken": null
}
```

### getEmailStats

The account's email stats (requests, delivered, opens, clicks, bounces, spam reports, unsubscribes) per day, week or month, with totals and rates; per category when categories are given.

Request:

```json
{
  "startDate": "2026-12-01",
  "endDate": "2026-12-02"
}
```

Also: `{"startDate": "2026-10-01", "aggregatedBy": "month", "categories": ["newsletter", "receipts"]}`

Response:

```json
{
  "startDate": "2026-12-01",
  "endDate": "2026-12-02",
  "aggregatedBy": "day",
  "totals": {
    "blocks": 2,
    "bounce_drops": 0,
    "bounces": 4,
    "clicks": 180,
    "deferred": 8,
    "delivered": 2550,
    "invalid_emails": 0,
    "opens": 1220,
    "processed": 2556,
    "requests": 2556,
    "spam_report_drops": 0,
    "spam_reports": 0,
    "unique_clicks": 142,
    "unique_opens": 804,
    "unsubscribe_drops": 0,
    "unsubscribes": 2
  },
  "rates": {
    "delivery": 0.9977,
    "bounce": 0.0016,
    "uniqueOpen": 0.3153,
    "uniqueClick": 0.0557,
    "spamReport": 0.0,
    "unsubscribe": 0.0008
  },
  "periods": [
    {
      "date": "2026-12-01",
      "metrics": {
        "blocks": 1,
        "bounce_drops": 0,
        "bounces": 2,
        "clicks": 90,
        "deferred": 4,
        "delivered": 1200,
        "invalid_emails": 0,
        "opens": 610,
        "processed": 1203,
        "requests": 1203,
        "spam_report_drops": 0,
        "spam_reports": 0,
        "unique_clicks": 71,
        "unique_opens": 402,
        "unsubscribe_drops": 0,
        "unsubscribes": 1
      }
    },
    {
      "date": "2026-12-02",
      "metrics": {
        "blocks": 1,
        "bounce_drops": 0,
        "bounces": 2,
        "clicks": 90,
        "deferred": 4,
        "delivered": 1350,
        "invalid_emails": 0,
        "opens": 610,
        "processed": 1353,
        "requests": 1353,
        "spam_report_drops": 0,
        "spam_reports": 0,
        "unique_clicks": 71,
        "unique_opens": 402,
        "unsubscribe_drops": 0,
        "unsubscribes": 1
      }
    }
  ]
}
```

### findSuppressions

Why an address gets no email (bounces, blocks, invalid, spam reports, global and group unsubscribes), or the entries of one suppression list.

Request:

```json
{
  "email": "ada@example.com"
}
```

Also: `{"kind": "bounces", "since": "2026-12-01", "limit": 100}`

Response:

```json
{
  "email": "ada@example.com",
  "suppressed": true,
  "bounces": [
    {
      "created": 1766130000,
      "email": "ada@example.com",
      "reason": "550 5.1.1 The email account that you tried to reach does not exist.",
      "status": "5.1.1"
    }
  ],
  "blocks": [],
  "invalidEmails": [],
  "spamReports": [],
  "globalUnsubscribe": false,
  "groupUnsubscribes": [
    {
      "id": 4521,
      "name": "Newsletter"
    }
  ]
}
```

### removeSuppression

Lets email reach an address again by taking it off the suppression lists and unsubscribe groups named; only when the recipient asked for it.

Request:

```json
{
  "email": "ada@example.com",
  "from": [
    "bounces",
    "blocks"
  ]
}
```

Also: `{"email": "alan@example.com", "groups": ["Newsletter"]}`

Response:

```json
{
  "email": "ada@example.com",
  "removed": [
    "bounces"
  ],
  "notListed": [
    "blocks"
  ]
}
```
