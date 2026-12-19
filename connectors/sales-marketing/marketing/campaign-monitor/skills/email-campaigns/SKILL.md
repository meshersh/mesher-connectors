---
name: email-campaigns
description: "How to use the campaign-monitor connector: find a client's lists, segments and templates, read a list's growth and custom fields, create lists and segments, look up, add, update, unsubscribe and delete subscribers, list, create, preview, send, schedule and unschedule email campaigns and read their reports (opens, clicks, bounces, unsubscribes), and send and report transactional smart and classic email, with worked request/response examples for getClient, getList, createList, createSegment, findSubscribers, saveSubscriber, removeSubscriber, listCampaigns, createCampaign, sendCampaign, getCampaignReport, sendTransactionalEmail and getTransactionalEmails. Use before managing subscribers, running email campaigns or sending transactional email with Campaign Monitor through mesher."
---

# Campaign Monitor

| You want | Call | Read from the answer |
|---|---|---|
| The client, its lists, segments and templates (ids for every other call) | `getClient` | `client.Lists[].ListID`, `Segments[].SegmentID`, `Templates[].TemplateID`, `TimeZone` |
| A list's growth, its custom fields (keys for saveSubscriber) and segments | `getList` | `stats`, `customFields[].Key`, `segments[]` |
| A new subscriber list, with custom fields | `createList` | `listId`, `customFields[].key` |
| A segment of a list (for a campaign's segmentIds) | `createSegment` | `segmentId` |
| Whether someone is subscribed, and what they opened and clicked | `findSubscribers` | `found`, `subscribers[0].State`, `history[]`, `lists[]` |
| Who unsubscribed or bounced lately; a list's or segment's members | `findSubscribers` | `subscribers[]`, `nextPage` |
| To add someone to a list, or update their details | `saveSubscriber` | `email` |
| To unsubscribe someone, or delete a bad address | `removeSubscriber` | `state` |
| Campaigns sent, drafted or scheduled | `listCampaigns` | `sent[]`, `drafts[]`, `scheduled[]`, `nextPage` |
| A new campaign, from HTML or a template | `createCampaign` | `campaignId` (a draft) |
| To preview, send now, schedule or unschedule a campaign | `sendCampaign` | `action`, `sendDate` |
| How a campaign did; who opened, clicked, bounced or unsubscribed | `getCampaignReport` | `summary`, `rates`, `details.results[]` |
| To send a receipt, alert or other one-to-one email | `sendTransactionalEmail` | `messages[].MessageID`, `Status` |
| The smart email to send and the data it needs; transactional delivery numbers | `getTransactionalEmails` | `smartEmails[].ID`, `smartEmail.Properties.Content.EmailVariables`, `statistics`, `messages[]` |

- **Sign-in.** OAuth (an app registered under Integrations > OAuth
  Registration, with mesher's redirect URI) or an API key from Account
  settings > API keys, pasted Base64-encoded with `:x` after it
  (`printf '%s:x' KEY | base64`). A refused sign-in or key answers
  `Campaign Monitor answered 401: … (code 120)` (or 100 for a key,
  121 expired, 122 revoked): sign in again.
- **Clients.** An agency account has several clients; everything that
  belongs to a client (lists, campaigns, templates) needs its `clientId`.
  An account with one client needs none: the tools find it. Lists,
  segments, campaigns and smart emails are then addressed by their ids.
- **Times.** Campaign Monitor writes dates as `YYYY-MM-DD HH:MM:SS` in the
  client's time zone (`getClient`'s `TimeZone`), and `sendAt` is read in
  that zone too. Transactional times are ISO 8601 with an offset.
- **Custom fields.** `getList` gives each field's `Key` (`[plan]`).
  `saveSubscriber` takes `customFields` as `{key: value}`: a list sets a
  multi-select's options, and `null` or `[]` clears the field. Fields
  left out keep their values. Values are at most 250 characters, and
  dates are `YYYY/MM/DD`.
- **Consent.** `consentToTrack` is required wherever Campaign Monitor
  asks for it: `Yes` or `No` as the person agreed, or `Unchanged` to keep
  an existing subscriber's answer (a new subscriber then counts as `Yes`).
- **Campaigns.** `createCampaign` makes a draft only. Preview it
  (`sendCampaign` with `action: preview`), confirm with the user, then
  send with `confirmationEmails`. Sending cannot be undone; a scheduled
  send can be unscheduled. New segments and imports need about an hour
  before a campaign goes to them.
- **Paging.** Listings take `page` (from 1) and `pageSize` (10 to 1000,
  default 100), and answer `total`, `pages` and `nextPage` (null on the
  last page).
- **Errors.** Every refusal quotes Campaign Monitor's message and code:
  `Campaign Monitor answered 400: List title must be unique within a
  client (code 250)`. Input it would refuse (a bad email or date, a page
  size out of range, options that do not go together) is refused before
  anything is sent.

## Worked examples

### getClient

With no `clientId`, an account with one client gets that client; an agency account gets its `clients` and `client: null`: call again with one's id.

Request 1:

```json
{}
```

Request 2:

```json
{
  "clientId": "4a397ccaaa55eb4e6aa1221e1e2d7122"
}
```

Response 1:

```json
{
  "clients": [
    {
      "ClientID": "4a397ccaaa55eb4e6aa1221e1e2d7122",
      "Name": "Acme Coffee"
    }
  ],
  "client": {
    "ClientID": "4a397ccaaa55eb4e6aa1221e1e2d7122",
    "CompanyName": "Acme Coffee",
    "Country": "Australia",
    "TimeZone": "(GMT+10:00) Canberra, Melbourne, Sydney",
    "PrimaryContactName": "Grace Hopper",
    "PrimaryContactEmail": "grace@acme.example",
    "Lists": [
      {
        "ListID": "a58ee1d3039b8bec838e6d1482a8a965",
        "Name": "Newsletter",
        "Segments": [
          {
            "SegmentID": "46aa5e01fd43381863d4e42cf277d3a9",
            "Title": "Pro plan"
          }
        ]
      },
      {
        "ListID": "99bc35084a5739127a8ab81eae5bd305",
        "Name": "Customers",
        "Segments": []
      }
    ],
    "Templates": [
      {
        "TemplateID": "5cac213cf061dd4e008de5a82b7a3621",
        "Name": "Monthly news",
        "PreviewURL": "https://preview.createsend.com/createsend/templates/previewTemplate.aspx?ID=01AF532CD8889B33",
        "ScreenshotURL": "https://preview.createsend.com/ts/r/14/833/263/14833263.jpg"
      }
    ]
  }
}
```

Response 2:

```json
{
  "clients": [
    {
      "ClientID": "4a397ccaaa55eb4e6aa1221e1e2d7122",
      "Name": "Acme Coffee"
    },
    {
      "ClientID": "a206def0582eec7dae47d937a4109cb2",
      "Name": "Bolt Bikes"
    }
  ],
  "client": null,
  "note": "an agency account with 2 clients: call again with one's clientId (Acme Coffee (4a397ccaaa55eb4e6aa1221e1e2d7122), Bolt Bikes (a206def0582eec7dae47d937a4109cb2))"
}
```

### getList

Four reads in one call. `customFields[].Key` is what `saveSubscriber`'s `customFields` keys are (with or without brackets).

Request:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965"
}
```

Response:

```json
{
  "list": {
    "ConfirmedOptIn": false,
    "Title": "Newsletter",
    "UnsubscribePage": "",
    "UnsubscribeSetting": "AllClientLists",
    "ListID": "a58ee1d3039b8bec838e6d1482a8a965",
    "ConfirmationSuccessPage": ""
  },
  "stats": {
    "TotalActiveSubscribers": 4210,
    "NewActiveSubscribersToday": 3,
    "NewActiveSubscribersYesterday": 12,
    "NewActiveSubscribersThisWeek": 41,
    "NewActiveSubscribersThisMonth": 160,
    "NewActiveSubscribersThisYear": 2034,
    "TotalUnsubscribes": 310,
    "UnsubscribesToday": 0,
    "UnsubscribesYesterday": 1,
    "UnsubscribesThisWeek": 4,
    "UnsubscribesThisMonth": 15,
    "UnsubscribesThisYear": 120,
    "TotalDeleted": 12,
    "DeletedToday": 0,
    "DeletedYesterday": 0,
    "DeletedThisWeek": 0,
    "DeletedThisMonth": 1,
    "DeletedThisYear": 6,
    "TotalBounces": 58,
    "BouncesToday": 0,
    "BouncesYesterday": 0,
    "BouncesThisWeek": 2,
    "BouncesThisMonth": 5,
    "BouncesThisYear": 31
  },
  "customFields": [
    {
      "FieldName": "plan",
      "Key": "[plan]",
      "DataType": "Text",
      "FieldOptions": [],
      "VisibleInPreferenceCenter": true
    },
    {
      "FieldName": "interests",
      "Key": "[interests]",
      "DataType": "MultiSelectMany",
      "FieldOptions": [
        "news",
        "events",
        "offers"
      ],
      "VisibleInPreferenceCenter": true
    }
  ],
  "segments": [
    {
      "ListID": "a58ee1d3039b8bec838e6d1482a8a965",
      "SegmentID": "46aa5e01fd43381863d4e42cf277d3a9",
      "Title": "Pro plan"
    }
  ]
}
```

### createList

A title already used by the client is refused (code 250). If a custom field fails after the list is made, the error names the new list's id: don't create it again.

Request 1:

```json
{
  "title": "Webinar attendees"
}
```

Request 2:

```json
{
  "clientId": "4a397ccaaa55eb4e6aa1221e1e2d7122",
  "title": "Newsletter",
  "confirmedOptIn": true,
  "customFields": [
    {
      "name": "plan",
      "dataType": "Text"
    },
    {
      "name": "interests",
      "dataType": "MultiSelectMany",
      "options": [
        "news",
        "events",
        "offers"
      ]
    }
  ]
}
```

Response:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "clientId": "4a397ccaaa55eb4e6aa1221e1e2d7122",
  "title": "Newsletter",
  "customFields": [
    {
      "name": "plan",
      "key": "[plan]"
    },
    {
      "name": "interests",
      "key": "[interests]"
    }
  ]
}
```

### createSegment

Campaign Monitor checks the rules and quotes what it refused (code 277, with each rule's error in the details). A segment needs about an hour after creation before a campaign is sent to it.

Request 1:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "title": "Pro plan",
  "ruleGroups": [
    {
      "rules": [
        {
          "ruleType": "[plan]",
          "clause": "EQUALS pro"
        }
      ]
    }
  ]
}
```

Request 2:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "title": "Joined in 2026 from example.com",
  "ruleGroups": [
    {
      "rules": [
        {
          "ruleType": "DateSubscribed",
          "clause": "AFTER 2025-12-31"
        }
      ]
    },
    {
      "rules": [
        {
          "ruleType": "EmailAddress",
          "clause": "CONTAINS @example.com"
        }
      ]
    }
  ]
}
```

Response:

```json
{
  "segmentId": "46aa5e01fd43381863d4e42cf277d3a9",
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "title": "Pro plan"
}
```

### findSubscribers

An email that is not in the list is an answer (`found: false`), not an error. Paging options go only with a list or a segment, not with an email.

Request 1:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "email": "ada@example.com",
  "history": true
}
```

Request 2:

```json
{
  "email": "ada@example.com"
}
```

Request 3:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "state": "unsubscribed",
  "since": "2026-12-01",
  "pageSize": 50
}
```

Request 4:

```json
{
  "segmentId": "46aa5e01fd43381863d4e42cf277d3a9"
}
```

Response 1:

```json
{
  "found": true,
  "subscribers": [
    {
      "EmailAddress": "ada@example.com",
      "Name": "Ada Lovelace",
      "ListJoinedDate": "2026-11-02 10:28:00",
      "Date": "2026-11-02 10:28:00",
      "State": "Active",
      "CustomFields": [
        {
          "Key": "[plan]",
          "Value": "pro"
        },
        {
          "Key": "[interests]",
          "Value": "news"
        },
        {
          "Key": "[interests]",
          "Value": "events"
        }
      ],
      "ReadsEmailWith": "Gmail",
      "ConsentToTrack": "Yes"
    }
  ],
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "history": [
    {
      "ID": "fc0ce7105baeaf97f47c99be31d02a91",
      "Type": "Campaign",
      "Name": "December news",
      "Actions": [
        {
          "Event": "Click",
          "Date": "2026-12-02 09:16:00",
          "IPAddress": "192.0.2.7",
          "Detail": "https://acme.example/beans"
        },
        {
          "Event": "Open",
          "Date": "2026-12-02 09:15:00",
          "IPAddress": "192.0.2.7",
          "Detail": ""
        }
      ]
    }
  ]
}
```

Response 2:

```json
{
  "found": true,
  "subscribers": [],
  "clientId": "4a397ccaaa55eb4e6aa1221e1e2d7122",
  "lists": [
    {
      "ListID": "a58ee1d3039b8bec838e6d1482a8a965",
      "ListName": "Newsletter",
      "SubscriberState": "Active",
      "DateSubscriberAdded": "2026-11-02 10:28:00"
    }
  ]
}
```

Response 3:

```json
{
  "subscribers": [
    {
      "EmailAddress": "sam@example.com",
      "Name": "Sam",
      "ListJoinedDate": "2026-03-01 08:00:00",
      "Date": "2026-12-04 17:40:00",
      "State": "Unsubscribed",
      "CustomFields": [],
      "ReadsEmailWith": "",
      "ConsentToTrack": "Yes"
    }
  ],
  "total": 1,
  "page": 1,
  "pages": 1,
  "nextPage": null
}
```

### saveSubscriber

Without `newEmail` it adds or updates (Campaign Monitor queues it: a lookup right after may not see it yet). With `newEmail` it updates only a subscriber already in the list (code 203 when not). Someone who unsubscribed is not added back unless `resubscribe` is true (codes 204 to 208 say why not).

Request 1:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "email": "ada@example.com",
  "name": "Ada Lovelace",
  "customFields": {
    "plan": "pro",
    "interests": [
      "news",
      "events"
    ]
  },
  "consentToTrack": "Yes"
}
```

Request 2:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "email": "ada@example.com",
  "newEmail": "ada@lovelace.example",
  "consentToTrack": "Unchanged"
}
```

Response 1:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "email": "ada@example.com",
  "previousEmail": null
}
```

Response 2:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "email": "ada@lovelace.example",
  "previousEmail": "ada@example.com"
}
```

### removeSubscriber

Unsubscribing honours an opt-out request; deleting removes an address that should not be there (a typo) without suppressing it.

Request 1:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "email": "sam@example.com"
}
```

Request 2:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "email": "typo@exmaple.com",
  "delete": true
}
```

Response:

```json
{
  "listId": "a58ee1d3039b8bec838e6d1482a8a965",
  "email": "sam@example.com",
  "state": "Unsubscribed"
}
```

### listCampaigns

`total`, `page`, `pages` and `nextPage` page the sent campaigns; drafts and scheduled come whole.

Request 1:

```json
{}
```

Request 2:

```json
{
  "status": "sent",
  "sentFrom": "2026-11-01",
  "pageSize": 20
}
```

Response:

```json
{
  "clientId": "4a397ccaaa55eb4e6aa1221e1e2d7122",
  "sent": [
    {
      "CampaignID": "fc0ce7105baeaf97f47c99be31d02a91",
      "Name": "December news",
      "Subject": "Our winter blend is here",
      "FromName": "Acme Coffee",
      "FromEmail": "news@acme.example",
      "ReplyTo": "hello@acme.example",
      "SentDate": "2026-12-02 09:00:00",
      "TotalRecipients": 4180,
      "WebVersionURL": "https://createsend.com/t/r-765E86829575EE2C",
      "WebVersionTextURL": "https://createsend.com/t/r-765E86829575EE2C/t",
      "Tags": [
        "newsletter"
      ]
    }
  ],
  "total": 1,
  "page": 1,
  "pages": 1,
  "nextPage": null,
  "drafts": [
    {
      "CampaignID": "7c7424792065d92627139208c8c01db1",
      "Name": "January news",
      "Subject": "New year, new beans",
      "FromName": "Acme Coffee",
      "FromEmail": "news@acme.example",
      "ReplyTo": "hello@acme.example",
      "DateCreated": "2026-12-18 16:08:00",
      "PreviewURL": "https://createsend.com/t/r-E97A7BB2E6983DA1",
      "PreviewTextURL": "https://createsend.com/t/r-E97A7BB2E6983DA1/t",
      "Tags": []
    }
  ],
  "scheduled": []
}
```

### createCampaign

It only creates a draft: nothing is sent until `sendCampaign`. Campaign Monitor downloads `htmlUrl` (and template images) when the call is made, so they must be public. A name used before is refused (code 303).

Request 1:

```json
{
  "name": "January news",
  "subject": "New year, new beans",
  "fromName": "Acme Coffee",
  "fromEmail": "news@acme.example",
  "replyTo": "hello@acme.example",
  "listIds": [
    "a58ee1d3039b8bec838e6d1482a8a965"
  ],
  "htmlUrl": "https://acme.example/email/january.html"
}
```

Request 2:

```json
{
  "clientId": "4a397ccaaa55eb4e6aa1221e1e2d7122",
  "name": "Pro plan offer",
  "subject": "20% off for pro members",
  "fromName": "Acme Coffee",
  "fromEmail": "news@acme.example",
  "segmentIds": [
    "46aa5e01fd43381863d4e42cf277d3a9"
  ],
  "templateId": "5cac213cf061dd4e008de5a82b7a3621",
  "templateContent": {
    "Singlelines": [
      {
        "Content": "20% off this week",
        "Href": "https://acme.example/offer"
      }
    ],
    "Multilines": [
      {
        "Content": "<p>Thanks for being a pro member.</p>"
      }
    ],
    "Images": [
      {
        "Content": "https://acme.example/img/beans.jpg",
        "Alt": "Beans"
      }
    ]
  }
}
```

Response:

```json
{
  "campaignId": "7c7424792065d92627139208c8c01db1",
  "clientId": "4a397ccaaa55eb4e6aa1221e1e2d7122",
  "name": "January news",
  "status": "draft"
}
```

### sendCampaign

Sending reaches every subscriber of the campaign's lists and segments and cannot be undone: preview it first and confirm with the user. A scheduled campaign can be unscheduled until it goes. Sending to more than 5 recipients needs credits, a saved card or a monthly plan.

Request 1:

```json
{
  "campaignId": "7c7424792065d92627139208c8c01db1",
  "action": "preview",
  "previewTo": [
    "grace@acme.example"
  ]
}
```

Request 2:

```json
{
  "campaignId": "7c7424792065d92627139208c8c01db1",
  "confirmationEmails": [
    "grace@acme.example"
  ],
  "sendAt": "2027-01-05 09:00"
}
```

Request 3:

```json
{
  "campaignId": "7c7424792065d92627139208c8c01db1",
  "action": "unschedule"
}
```

Response 1:

```json
{
  "campaignId": "7c7424792065d92627139208c8c01db1",
  "action": "preview",
  "previewTo": [
    "grace@acme.example"
  ]
}
```

Response 2:

```json
{
  "campaignId": "7c7424792065d92627139208c8c01db1",
  "action": "send",
  "sendDate": "2027-01-05 09:00",
  "confirmationEmails": [
    "grace@acme.example"
  ]
}
```

Response 3:

```json
{
  "campaignId": "7c7424792065d92627139208c8c01db1",
  "action": "unschedule",
  "status": "draft"
}
```

### getCampaignReport

Rates are percentages of `Recipients`, to two decimals. `clickRate` is Campaign Monitor's `Clicks` over recipients. Emails in details need the ViewSubscribersInReports permission.

Request 1:

```json
{
  "campaignId": "fc0ce7105baeaf97f47c99be31d02a91"
}
```

Request 2:

```json
{
  "campaignId": "fc0ce7105baeaf97f47c99be31d02a91",
  "details": "bounces",
  "pageSize": 50
}
```

Response:

```json
{
  "campaignId": "fc0ce7105baeaf97f47c99be31d02a91",
  "summary": {
    "Name": "December news",
    "Recipients": 4180,
    "TotalOpened": 2950,
    "Clicks": 610,
    "Unsubscribed": 9,
    "Bounced": 21,
    "UniqueOpened": 1985,
    "SpamComplaints": 1,
    "WebVersionURL": "https://createsend.com/t/r-765E86829575EE2C",
    "WebVersionTextURL": "https://createsend.com/t/r-765E86829575EE2C/t",
    "WorldviewURL": "https://acme.createsend.com/reports/wv/r/765E86829575EE2C",
    "Forwards": 4,
    "Likes": 0,
    "Mentions": 0
  },
  "rates": {
    "uniqueOpenRate": 47.49,
    "clickRate": 14.59,
    "bounceRate": 0.5,
    "unsubscribeRate": 0.22,
    "spamComplaintRate": 0.02
  },
  "lists": [
    {
      "ListID": "a58ee1d3039b8bec838e6d1482a8a965",
      "Name": "Newsletter"
    }
  ],
  "segments": [],
  "details": {
    "kind": "bounces",
    "results": [
      {
        "EmailAddress": "old@example.com",
        "ListID": "a58ee1d3039b8bec838e6d1482a8a965",
        "BounceType": "Hard",
        "Date": "2026-12-02 09:01:00",
        "Reason": "Hard Bounce"
      }
    ],
    "total": 1,
    "page": 1,
    "pages": 1,
    "nextPage": null
  }
}
```

### sendTransactionalEmail

A smart email takes its subject, sender and content from its design; pass only recipients and `data`. A classic email needs `subject`, `from` and `html` or `text`. `Received` means Campaign Monitor accepted it; `getTransactionalEmails` with `messages` shows what happened next. These endpoints are rate limited (429).

Request 1:

```json
{
  "smartEmailId": "1e654df2-f484-11e4-970c-6c4008bc7468",
  "to": [
    "Ada Lovelace <ada@example.com>"
  ],
  "data": {
    "firstName": "Ada",
    "orderNumber": "A-1042"
  },
  "consentToTrack": "Yes"
}
```

Request 2:

```json
{
  "clientId": "4a397ccaaa55eb4e6aa1221e1e2d7122",
  "to": [
    "ada@example.com"
  ],
  "subject": "Your password was reset",
  "from": "Acme Coffee <no-reply@acme.example>",
  "html": "<p>Your password was changed just now.</p>",
  "group": "Password reset",
  "consentToTrack": "No"
}
```

Response:

```json
{
  "kind": "smart",
  "messages": [
    {
      "Status": "Received",
      "MessageID": "0cfe150d-d507-11e4-84a7-c31e5b59881d",
      "Recipient": "Ada Lovelace <ada@example.com>"
    }
  ]
}
```

### getTransactionalEmails

Without `smartEmailId` it lists what can be sent; with one it gives that smart email's variables (what `data` fills) and narrows the statistics and messages to it. `group` narrows them to a classic group.

Request 1:

```json
{}
```

Request 2:

```json
{
  "smartEmailId": "1e654df2-f484-11e4-970c-6c4008bc7468",
  "from": "2026-12-01",
  "messages": 20,
  "status": "bounced"
}
```

Response 1:

```json
{
  "smartEmails": [
    {
      "ID": "1e654df2-f484-11e4-970c-6c4008bc7468",
      "Name": "Order confirmation",
      "CreatedAt": "2026-05-15T16:09:19+10:00",
      "Status": "Active"
    }
  ],
  "classicGroups": [
    {
      "Group": "Password reset",
      "CreatedAt": "2026-03-28T09:41:36+11:00"
    }
  ],
  "statistics": {
    "Query": {
      "From": "2026-11-20",
      "To": "2026-12-19",
      "TimeZone": "(GMT+10:00) Canberra, Melbourne, Sydney"
    },
    "Sent": 1830,
    "Bounces": 12,
    "Delivered": 1818,
    "Opened": 1204,
    "Clicked": 233
  }
}
```

Response 2:

```json
{
  "smartEmail": {
    "SmartEmailID": "1e654df2-f484-11e4-970c-6c4008bc7468",
    "Name": "Order confirmation",
    "Status": "Active",
    "CreatedAt": "2026-05-15T16:09:19+10:00",
    "AddRecipientsToList": "a58ee1d3039b8bec838e6d1482a8a965",
    "Properties": {
      "From": "Acme Coffee <orders@acme.example>",
      "ReplyTo": "hello@acme.example",
      "Subject": "Order {{orderNumber}} confirmed",
      "Content": {
        "Html": "<p>Hi {{firstName}}</p>",
        "Text": "",
        "EmailVariables": [
          "firstName",
          "orderNumber"
        ],
        "InlineCss": true
      },
      "TextPreviewUrl": "https://acme.createsend.com/t/x/1",
      "HtmlPreviewUrl": "https://acme.createsend.com/t/x/2"
    }
  },
  "statistics": {
    "Query": {
      "SmartEmailID": "1e654df2-f484-11e4-970c-6c4008bc7468",
      "From": "2026-12-01",
      "To": "2026-12-19",
      "TimeZone": "(GMT+10:00) Canberra, Melbourne, Sydney"
    },
    "Sent": 640,
    "Bounces": 3,
    "Delivered": 637,
    "Opened": 512,
    "Clicked": 88
  },
  "messages": [
    {
      "MessageID": "0cfe150d-d507-11e4-84a7-c31e5b59881d",
      "Status": "Bounced",
      "SentAt": "2026-12-12T08:30:00+11:00",
      "Recipient": "old@example.com",
      "From": "Acme Coffee <orders@acme.example>",
      "Subject": "Order A-1001 confirmed",
      "TotalOpens": 0,
      "TotalClicks": 0,
      "CanBeResent": true,
      "SmartEmailID": "1e654df2-f484-11e4-970c-6c4008bc7468",
      "BounceType": "Hard",
      "BounceCategory": "Hard"
    }
  ]
}
```
