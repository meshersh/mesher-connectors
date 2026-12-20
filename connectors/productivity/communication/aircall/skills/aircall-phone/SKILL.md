---
name: aircall-phone
description: "How to use the aircall connector: find calls (by time, direction, agent, phone number, tags or missed) and read one with its comments, tags, recording links and Aircall AI's summary, topics, sentiments, action items and transcription, comment and tag calls, start a call from an agent's Aircall Workspace, find and save contacts, and read the company's users with live availability, numbers, teams and tags, with worked request/response examples for findCalls, getCall, annotateCall, startCall, findContacts, saveContact and getAccount. Use before working Aircall calls or contacts through mesher, or when chaining its results in a workflow."
---

# Aircall

| You want | Call | Read from the answer |
|---|---|---|
| Today's or yesterday's calls | `findCalls` with `from: "today"` (or `"yesterday"`, `to`) | `calls[]`, `total`, `nextPage` |
| Missed calls to call back | `findCalls` with `direction: "inbound"`, `missed: true`, `from` | `calls[]` (`missedReason`, `externalNumber`, `hasVoicemail`) |
| An agent's calls | `findCalls` with `user` (id or email) | `calls[]` (`talkSeconds`, `contact`) |
| Calls with a customer | `findCalls` with `phoneNumber` (`+1...`) | `calls[]` |
| Calls with a tag | `findCalls` with `tags` (ids or names) | `calls[]` |
| What was said on a call | `getCall` with `include: ["summary", "actionItems"]` (add `"transcription"` for every word) | `summary`, `actionItems[]`, `transcription.utterances[]` |
| A call's notes, tags, transfers, recording | `getCall` with `include: []` | `call.comments[]`, `call.tags[]`, `call.recording`, `call.voicemail` |
| To log a note or tag a call | `annotateCall` with `comment` and/or `tags` | `comments[]`, `tags[]` |
| To call a customer for an agent | `startCall` with `user`, `to` and `numberId` (or no line: it waits in the dialer) | `mode` |
| A contact by number or email | `findContacts` with `phoneNumber` or `email` | `contacts[]` |
| Recently changed or new contacts | `findContacts` with `sort`, `createdSince` | `contacts[]` |
| To add or change a contact | `saveContact` with `id`, or `phoneNumbers` (update the one with that number, else create) | `created`, `contact` |
| Who is free to take calls; line, team and tag ids | `getAccount` | `users[].availability`, `numbers[]`, `teams[]`, `tags[]` |

- **Sign-in.** An Aircall admin makes an API key in Dashboard > Integrations > API keys:
  `mesher aircall tools auth login` asks for its API ID, then its API token (shown once),
  and mesher sends HTTP Basic `<API ID>:<API token>`. The key acts for the whole company:
  every user, call and contact. `Aircall answered 401: Unauthorized` means no key was
  sent (log in); `Aircall answered 403: Forbidden` means the ID or token is wrong.
- **Limits.** The company may send 120 requests a minute (a 429 says when to retry);
  each tool says below how many requests it sends. Aircall keeps six months of calls, and
  pages through the first 10,000 calls or contacts of a query (`page` x `limit`): narrow
  `from`/`to` to reach further. Pages hold up to 50 (`limit`, 20 by default).
- **Times.** Answers give ISO 8601 UTC (`2026-12-18T09:14:02Z`). `from`, `to` and
  `createdSince` take Unix seconds, an ISO date-time, a day (`2026-12-01`), `today`,
  `yesterday` or `7daysAgo`, in UTC; a day in `to` means the end of that day.
- **Calls.** `findCalls` answers a page (newest first) with each call's `direction`,
  `status` (`initial`, `answered`, `done`), `duration` (ringing included) and `talkSeconds`
  (from answer to hang-up), `missed` and `missedReason` (`no_available_agent`,
  `out_of_opening_hours`, `abandoned`, `short_abandoned`, `abandoned_in_ivr`,
  `agents_did_not_answer`), the caller's or callee's `externalNumber`, the `contact`
  Aircall matched, the Aircall `number` (line) and the agent (`user`). `missed` filters
  the page after Aircall answers it, so a page may hold fewer calls than `limit`: follow
  `nextPage`. Internal calls between agents are not in the API. A `user` email costs one
  request, tag names one more.
- **Insights.** `getCall` reads the call, then one request per `include` section:
  `summary`, `topics`, `sentiments` and `actionItems` unless `include` says otherwise;
  `transcription` (every utterance with its speaker and start second) only when asked,
  as it is long. They need Aircall's AI Assist package: without it the answer has
  `errors.insights` and the call alone. A section Aircall has not made (yet) is null; a
  call still going or missed with no voicemail reads none (`insightsSkipped`). Voicemails
  have transcriptions too. `recording` and `voicemail` are links valid for a few hours.
- **Notes and tags.** `annotateCall` adds the comment, then the tags, then reads the call
  back. A call holds 5 comments at most; they cannot be edited or deleted, so confirm the
  text first. Tags are made by admins (`getAccount` lists them); the API cannot take one
  off. If a later step is refused, the error says what was already done.
- **Calling.** `startCall` with `numberId` makes the agent's Aircall Workspace (desktop)
  call `to` at once; without it, the number waits in their dialer and they pick the line.
  The agent must be available and not on a call (`getAccount` `users[].availability`), or
  Aircall answers 405; with a line, it must be one of theirs. Confirm with the user before
  calling anyone.
- **Contacts.** Only shared contacts are in the API (not those synced from a CRM).
  `findContacts` matches a phone number or an email exactly; Aircall cannot search by
  name. `saveContact` with an `id` changes that contact: `firstName`, `lastName`,
  `companyName`, `information`, and adds `phoneNumbers` and `emails` it lacks (a value or
  `{label, value}`, label `Work` by default), and removes `removePhoneNumbers` and
  `removeEmails`. Without an `id` it looks the first phone number up and updates that
  contact, or creates one (`created: true`). Fields cannot be cleared; a contact holds up
  to 20 numbers and 20 emails.
- **Errors** quote Aircall: `Aircall answered 400: Bad Request: Maximum of 5 notes can be
  added to a Call`.

## findCalls

Finds calls, newest first, by time, direction, user, phone number, tags or missed, with their contact, line, agent and tags.

Request 1:

```json
{
  "from": "yesterday",
  "direction": "inbound",
  "missed": true
}
```

Sends (after https://api.aircall.io):

```
GET /v1/calls/search?from=1797552000&order=desc&direction=inbound&fetch_contact=true&page=1&per_page=20
```

Response:

```json
{
  "count": 2,
  "total": 3,
  "page": 1,
  "nextPage": null,
  "calls": [
    {
      "id": 814,
      "direction": "inbound",
      "status": "done",
      "startedAt": "2026-12-18T16:45:30Z",
      "answeredAt": null,
      "endedAt": "2026-12-18T16:46:30Z",
      "duration": 60,
      "talkSeconds": null,
      "missed": true,
      "missedReason": "out_of_opening_hours",
      "externalNumber": "+44 7700 900123",
      "contact": null,
      "number": {
        "id": 2345,
        "name": "UK Sales",
        "digits": "+44 20 7946 0000"
      },
      "user": null,
      "tags": [],
      "commentCount": 0,
      "hasRecording": false,
      "hasVoicemail": true,
      "archived": false
    },
    {
      "id": 813,
      "direction": "inbound",
      "status": "done",
      "startedAt": "2026-12-18T10:02:11Z",
      "answeredAt": null,
      "endedAt": "2026-12-18T10:02:31Z",
      "duration": 20,
      "talkSeconds": null,
      "missed": true,
      "missedReason": "no_available_agent",
      "externalNumber": "+1 628-555-0199",
      "contact": null,
      "number": {
        "id": 1234,
        "name": "US Support",
        "digits": "+1 415-555-0100"
      },
      "user": null,
      "tags": [],
      "commentCount": 0,
      "hasRecording": false,
      "hasVoicemail": false,
      "archived": false
    }
  ]
}
```

Request 2:

```json
{
  "user": "maya.patel@northwind.io",
  "tags": [
    "Billing"
  ],
  "from": "2026-12-01",
  "to": "2026-12-18",
  "limit": 2
}
```

Sends (after https://api.aircall.io):

```
GET /v2/users/maya.patel@northwind.io
GET /v1/tags?page=1&per_page=50
GET /v1/calls/search?from=1796083200&to=1797638399&order=desc&user_id=456&tags[]=679&fetch_contact=true&page=1&per_page=2
```

Response:

```json
{
  "count": 2,
  "total": 14,
  "page": 1,
  "nextPage": 2,
  "calls": [
    {
      "id": 812,
      "direction": "inbound",
      "status": "done",
      "startedAt": "2026-12-18T09:14:02Z",
      "answeredAt": "2026-12-18T09:14:10Z",
      "endedAt": "2026-12-18T09:20:40Z",
      "duration": 398,
      "talkSeconds": 390,
      "missed": false,
      "missedReason": null,
      "externalNumber": "+1 900-111-2222",
      "contact": {
        "id": 710,
        "name": "Gary Jennings",
        "company": "Acme Corp"
      },
      "number": {
        "id": 1234,
        "name": "US Support",
        "digits": "+1 415-555-0100"
      },
      "user": {
        "id": 456,
        "name": "Maya Patel",
        "email": "maya.patel@northwind.io"
      },
      "tags": [
        "Billing"
      ],
      "commentCount": 1,
      "hasRecording": true,
      "hasVoicemail": false,
      "archived": false
    },
    {
      "id": 815,
      "direction": "outbound",
      "status": "done",
      "startedAt": "2026-12-18T03:53:20Z",
      "answeredAt": "2026-12-18T03:53:32Z",
      "endedAt": "2026-12-18T03:58:20Z",
      "duration": 300,
      "talkSeconds": 288,
      "missed": false,
      "missedReason": null,
      "externalNumber": "+1 212-555-0187",
      "contact": null,
      "number": {
        "id": 1234,
        "name": "US Support",
        "digits": "+1 415-555-0100"
      },
      "user": {
        "id": 456,
        "name": "Maya Patel",
        "email": "maya.patel@northwind.io"
      },
      "tags": [
        "Billing",
        "Follow-up"
      ],
      "commentCount": 0,
      "hasRecording": true,
      "hasVoicemail": false,
      "archived": false
    }
  ]
}
```

Request 3:

```json
{
  "from": "today",
  "order": "oldest",
  "limit": 5
}
```

Sends (after https://api.aircall.io):

```
GET /v1/calls?from=1797638400&order=asc&fetch_contact=true&page=1&per_page=5
```

Response:

```json
{
  "count": 0,
  "total": 0,
  "page": 1,
  "nextPage": null,
  "calls": []
}
```

## getCall

Reads a call with its comments, tags, teams and recording links, and its summary, topics, sentiments, action items or transcription.

Request 1:

```json
{
  "id": 812,
  "include": [
    "summary",
    "actionItems",
    "transcription"
  ]
}
```

Sends (after https://api.aircall.io):

```
GET /v1/calls/812?fetch_contact=true
GET /v1/calls/812/summary
GET /v1/calls/812/action_items
GET /v1/calls/812/transcription
```

Response:

```json
{
  "call": {
    "id": 812,
    "direction": "inbound",
    "status": "done",
    "startedAt": "2026-12-18T09:14:02Z",
    "answeredAt": "2026-12-18T09:14:10Z",
    "endedAt": "2026-12-18T09:20:40Z",
    "duration": 398,
    "talkSeconds": 390,
    "missed": false,
    "missedReason": null,
    "externalNumber": "+1 900-111-2222",
    "contact": {
      "id": 710,
      "name": "Gary Jennings",
      "company": "Acme Corp"
    },
    "number": {
      "id": 1234,
      "name": "US Support",
      "digits": "+1 415-555-0100"
    },
    "user": {
      "id": 456,
      "name": "Maya Patel",
      "email": "maya.patel@northwind.io"
    },
    "tags": [
      {
        "id": 679,
        "name": "Billing",
        "taggedBy": "Maya Patel"
      }
    ],
    "hasRecording": true,
    "hasVoicemail": false,
    "archived": false,
    "comments": [
      {
        "id": 735,
        "content": "Customer wants a quote for 40 seats.",
        "postedAt": "2026-12-18T09:21:40Z",
        "postedBy": "Maya Patel"
      }
    ],
    "assignedTo": null,
    "transferredBy": null,
    "transferredTo": null,
    "teams": [
      {
        "id": 90,
        "name": "Support Tier 1"
      }
    ],
    "participants": [
      {
        "name": "Maya Patel",
        "id": 456,
        "type": "user"
      },
      {
        "name": "Gary Jennings",
        "phone_number": "+1 900-111-2222",
        "id": 710,
        "type": "contact"
      }
    ],
    "recording": "https://recordings.aircall.io/812.mp3?Expires=1797689200",
    "voicemail": null,
    "asset": "https://assets.aircall.io/recording/812"
  },
  "summary": "Gary Jennings (Acme Corp) asked for a quote for 40 seats on the annual plan; Maya will email it today.",
  "actionItems": [
    {
      "content": "Email Gary the annual-plan quote for 40 seats.",
      "aiGenerated": true,
      "createdAt": "2026-12-18T09:21:30.000Z"
    }
  ],
  "transcription": {
    "type": "call",
    "language": "en",
    "utterances": [
      {
        "start": 3.2,
        "speaker": "Maya Patel",
        "text": "Northwind support, this is Maya."
      },
      {
        "start": 6.4,
        "speaker": "Gary Jennings (+19001112222)",
        "text": "Hi, I'd like a quote for forty seats on the annual plan."
      },
      {
        "start": 12.5,
        "speaker": "Maya Patel",
        "text": "Sure, I'll email it to you today."
      }
    ]
  }
}
```

Request 2:

```json
{
  "id": "813"
}
```

Sends (after https://api.aircall.io):

```
GET /v1/calls/813?fetch_contact=true
```

Response:

```json
{
  "call": {
    "id": 813,
    "direction": "inbound",
    "status": "done",
    "startedAt": "2026-12-18T10:02:11Z",
    "answeredAt": null,
    "endedAt": "2026-12-18T10:02:31Z",
    "duration": 20,
    "talkSeconds": null,
    "missed": true,
    "missedReason": "no_available_agent",
    "externalNumber": "+1 628-555-0199",
    "contact": null,
    "number": {
      "id": 1234,
      "name": "US Support",
      "digits": "+1 415-555-0100"
    },
    "user": null,
    "tags": [],
    "hasRecording": false,
    "hasVoicemail": false,
    "archived": false,
    "comments": [],
    "assignedTo": null,
    "transferredBy": null,
    "transferredTo": null,
    "teams": [],
    "participants": [],
    "recording": null,
    "voicemail": null,
    "asset": null
  },
  "insightsSkipped": "the call was not answered and left no voicemail"
}
```

Request 3:

```json
{
  "id": 815,
  "include": [
    "summary",
    "topics"
  ]
}
```

Sends (after https://api.aircall.io):

```
GET /v1/calls/815?fetch_contact=true
GET /v1/calls/815/summary
```

Response:

```json
{
  "call": {
    "id": 815,
    "direction": "outbound",
    "status": "done",
    "startedAt": "2026-12-18T03:53:20Z",
    "answeredAt": "2026-12-18T03:53:32Z",
    "endedAt": "2026-12-18T03:58:20Z",
    "duration": 300,
    "talkSeconds": 288,
    "missed": false,
    "missedReason": null,
    "externalNumber": "+1 212-555-0187",
    "contact": null,
    "number": {
      "id": 1234,
      "name": "US Support",
      "digits": "+1 415-555-0100"
    },
    "user": {
      "id": 456,
      "name": "Maya Patel",
      "email": "maya.patel@northwind.io"
    },
    "tags": [
      {
        "id": 679,
        "name": "Billing",
        "taggedBy": "Maya Patel"
      },
      {
        "id": 678,
        "name": "Follow-up",
        "taggedBy": "Maya Patel"
      }
    ],
    "hasRecording": true,
    "hasVoicemail": false,
    "archived": false,
    "comments": [],
    "assignedTo": null,
    "transferredBy": null,
    "transferredTo": null,
    "teams": [],
    "participants": [],
    "recording": "https://recordings.aircall.io/815.mp3?Expires=1797689200",
    "voicemail": null,
    "asset": "https://assets.aircall.io/recording/815"
  },
  "errors": {
    "insights": "Aircall answered 403: Forbidden: Forbidden access: company is not active (conversation intelligence needs Aircall's AI Assist package)"
  }
}
```

## annotateCall

Adds a comment (a note), tags or both to a call, then answers the call's comments and tags.

Request 1:

```json
{
  "id": 812,
  "comment": "Sent the updated quote by email.",
  "tags": [
    "Follow-up"
  ]
}
```

Sends (after https://api.aircall.io):

```
GET /v1/tags?page=1&per_page=50
POST /v1/calls/812/comments {"content": "Sent the updated quote by email."}
POST /v1/calls/812/tags {"tags": [678]}
GET /v1/calls/812
```

Response:

```json
{
  "id": 812,
  "commented": true,
  "tagsAdded": [
    678
  ],
  "comments": [
    {
      "id": 735,
      "content": "Customer wants a quote for 40 seats.",
      "postedAt": "2026-12-18T09:21:40Z",
      "postedBy": "Maya Patel"
    },
    {
      "id": 736,
      "content": "Sent the updated quote by email.",
      "postedAt": "2026-12-19T12:00:00Z",
      "postedBy": null
    }
  ],
  "tags": [
    {
      "id": 679,
      "name": "Billing",
      "taggedBy": "Maya Patel"
    },
    {
      "id": 678,
      "name": "Follow-up",
      "taggedBy": null
    }
  ]
}
```

Request 2:

```json
{
  "id": 815,
  "tags": [
    680
  ]
}
```

Sends (after https://api.aircall.io):

```
POST /v1/calls/815/tags {"tags": [680]}
GET /v1/calls/815
```

Response:

```json
{
  "id": 815,
  "commented": false,
  "tagsAdded": [
    680
  ],
  "comments": [],
  "tags": [
    {
      "id": 679,
      "name": "Billing",
      "taggedBy": "Maya Patel"
    },
    {
      "id": 678,
      "name": "Follow-up",
      "taggedBy": "Maya Patel"
    },
    {
      "id": 680,
      "name": "Spam Call",
      "taggedBy": null
    }
  ]
}
```

## startCall

Starts a call to a number from a user's Aircall Workspace (with a line), or puts the number in their dialer (without one).

Request 1:

```json
{
  "user": "maya.patel@northwind.io",
  "to": "+1 (415) 555-0142",
  "numberId": 1234
}
```

Sends (after https://api.aircall.io):

```
GET /v2/users/maya.patel@northwind.io
POST /v1/users/456/calls {"number_id": 1234, "to": "+14155550142"}
```

Response:

```json
{
  "userId": 456,
  "to": "+14155550142",
  "numberId": 1234,
  "mode": "call"
}
```

Request 2:

```json
{
  "user": 457,
  "to": "+442079460123"
}
```

Sends (after https://api.aircall.io):

```
POST /v1/users/457/dial {"to": "+442079460123"}
```

Response:

```json
{
  "userId": 457,
  "to": "+442079460123",
  "numberId": null,
  "mode": "dial"
}
```

## findContacts

Finds the company's shared contacts by phone number or email, reads one by id, or lists them, recently updated first.

Request 1:

```json
{
  "phoneNumber": "+1 900-111-2222"
}
```

Sends (after https://api.aircall.io):

```
GET /v1/contacts/search?phone_number=%2B19001112222&order_by=updated_at&order=desc&page=1&per_page=20
```

Response:

```json
{
  "count": 1,
  "total": 1,
  "page": 1,
  "nextPage": null,
  "contacts": [
    {
      "id": 710,
      "name": "Gary Jennings",
      "firstName": "Gary",
      "lastName": "Jennings",
      "companyName": "Acme Corp",
      "information": "crm_id:87123",
      "phoneNumbers": [
        {
          "id": 3367,
          "label": "Work",
          "value": "+19001112222"
        }
      ],
      "emails": [
        {
          "id": 3200,
          "label": "Office",
          "value": "gary.jennings@acme.com"
        },
        {
          "id": 3201,
          "label": "Old",
          "value": "gary@old-acme.com"
        }
      ],
      "createdAt": "2026-12-12T00:00:00Z",
      "updatedAt": "2026-12-18T09:20:40Z"
    }
  ]
}
```

Request 2:

```json
{
  "createdSince": "7daysAgo",
  "sort": "recentlyCreated",
  "limit": 2
}
```

Sends (after https://api.aircall.io):

```
GET /v1/contacts?from=1797033600&order_by=created_at&order=desc&page=1&per_page=2
```

Response:

```json
{
  "count": 2,
  "total": 5,
  "page": 1,
  "nextPage": 2,
  "contacts": [
    {
      "id": 711,
      "name": "Ana Souza",
      "firstName": "Ana",
      "lastName": "Souza",
      "companyName": null,
      "information": null,
      "phoneNumbers": [
        {
          "id": 3368,
          "label": "Mobile",
          "value": "+5511987654321"
        }
      ],
      "emails": [],
      "createdAt": "2026-12-18T00:00:00Z",
      "updatedAt": "2026-12-18T00:00:00Z"
    },
    {
      "id": 710,
      "name": "Gary Jennings",
      "firstName": "Gary",
      "lastName": "Jennings",
      "companyName": "Acme Corp",
      "information": "crm_id:87123",
      "phoneNumbers": [
        {
          "id": 3367,
          "label": "Work",
          "value": "+19001112222"
        }
      ],
      "emails": [
        {
          "id": 3200,
          "label": "Office",
          "value": "gary.jennings@acme.com"
        },
        {
          "id": 3201,
          "label": "Old",
          "value": "gary@old-acme.com"
        }
      ],
      "createdAt": "2026-12-12T00:00:00Z",
      "updatedAt": "2026-12-18T09:20:40Z"
    }
  ]
}
```

Request 3:

```json
{
  "id": 710
}
```

Sends (after https://api.aircall.io):

```
GET /v1/contacts/710
```

Response:

```json
{
  "count": 1,
  "total": 1,
  "page": 1,
  "nextPage": null,
  "contacts": [
    {
      "id": 710,
      "name": "Gary Jennings",
      "firstName": "Gary",
      "lastName": "Jennings",
      "companyName": "Acme Corp",
      "information": "crm_id:87123",
      "phoneNumbers": [
        {
          "id": 3367,
          "label": "Work",
          "value": "+19001112222"
        }
      ],
      "emails": [
        {
          "id": 3200,
          "label": "Office",
          "value": "gary.jennings@acme.com"
        },
        {
          "id": 3201,
          "label": "Old",
          "value": "gary@old-acme.com"
        }
      ],
      "createdAt": "2026-12-12T00:00:00Z",
      "updatedAt": "2026-12-18T09:20:40Z"
    }
  ]
}
```

## saveContact

Updates the contact an id or its first phone number finds (fields, numbers and emails to add or remove), or creates one.

Request 1:

```json
{
  "firstName": "Lena",
  "lastName": "Fischer",
  "companyName": "Brightlane GmbH",
  "phoneNumbers": [
    {
      "label": "Mobile",
      "value": "+49 151 12345678"
    }
  ],
  "emails": [
    "lena.fischer@brightlane.de"
  ]
}
```

Sends (after https://api.aircall.io):

```
GET /v1/contacts/search?phone_number=%2B4915112345678
POST /v1/contacts {"first_name": "Lena", "last_name": "Fischer", "company_name": "Brightlane GmbH", "phone_numbers": [{"label": "Mobile", "value": "+49 151 12345678"}], "emails": [{"label": "Work", "value": "lena.fischer@brightlane.de"}]}
```

Response:

```json
{
  "created": true,
  "contact": {
    "id": 719,
    "name": "Lena Fischer",
    "firstName": "Lena",
    "lastName": "Fischer",
    "companyName": "Brightlane GmbH",
    "information": null,
    "phoneNumbers": [
      {
        "id": 9171,
        "label": "Mobile",
        "value": "+4915112345678"
      }
    ],
    "emails": [
      {
        "id": 9170,
        "label": "Work",
        "value": "lena.fischer@brightlane.de"
      }
    ],
    "createdAt": "2026-12-19T12:00:00Z",
    "updatedAt": "2026-12-19T12:00:00Z"
  }
}
```

Request 2:

```json
{
  "id": 710,
  "companyName": "Acme Holdings",
  "phoneNumbers": [
    {
      "label": "Mobile",
      "value": "+1 900-333-4444"
    }
  ],
  "removeEmails": [
    "gary@old-acme.com"
  ]
}
```

Sends (after https://api.aircall.io):

```
GET /v1/contacts/710
POST /v1/contacts/710 {"company_name": "Acme Holdings"}
POST /v1/contacts/710/phone_details {"label": "Mobile", "value": "+1 900-333-4444"}
DELETE /v1/contacts/710/email_details/3201
GET /v1/contacts/710
```

Response:

```json
{
  "created": false,
  "contact": {
    "id": 710,
    "name": "Gary Jennings",
    "firstName": "Gary",
    "lastName": "Jennings",
    "companyName": "Acme Holdings",
    "information": "crm_id:87123",
    "phoneNumbers": [
      {
        "id": 3367,
        "label": "Work",
        "value": "+19001112222"
      },
      {
        "id": 5200,
        "label": "Mobile",
        "value": "+19003334444"
      }
    ],
    "emails": [
      {
        "id": 3200,
        "label": "Office",
        "value": "gary.jennings@acme.com"
      }
    ],
    "createdAt": "2026-12-12T00:00:00Z",
    "updatedAt": "2026-12-19T12:00:00Z"
  }
}
```

## getAccount

Reads the company, its users with their live availability, its numbers (lines), teams and call tags.

Request 1:

```json
{}
```

Sends (after https://api.aircall.io):

```
GET /v1/company
GET /v2/users?page=1&per_page=50
GET /v1/users/availabilities?page=1&per_page=50
GET /v1/numbers?page=1&per_page=50
GET /v1/teams?page=1&per_page=50
GET /v1/tags?page=1&per_page=50
```

Response:

```json
{
  "company": {
    "name": "Northwind Supply",
    "usersCount": 2,
    "numbersCount": 2
  },
  "users": [
    {
      "id": 456,
      "name": "Maya Patel",
      "email": "maya.patel@northwind.io",
      "availability": "in_call",
      "availabilityStatus": "available",
      "substatus": "always_opened",
      "extension": "101",
      "timeZone": "America/Los_Angeles",
      "language": "en-US",
      "wrapUpTime": 30,
      "createdAt": "2025-02-03T09:12:44.000Z"
    },
    {
      "id": 457,
      "name": "Jordan Lee",
      "email": "jordan.lee@northwind.io",
      "availability": "do_not_disturb",
      "availabilityStatus": "unavailable",
      "substatus": "out_for_lunch",
      "extension": "102",
      "timeZone": "Europe/London",
      "language": "en-GB",
      "wrapUpTime": 0,
      "createdAt": "2025-06-17T14:30:00.000Z"
    }
  ],
  "numbers": [
    {
      "id": 1234,
      "name": "US Support",
      "digits": "+1 415-555-0100",
      "country": "US",
      "timeZone": "America/Los_Angeles",
      "open": true,
      "availabilityStatus": "custom",
      "isIvr": true,
      "liveRecording": true,
      "createdAt": "2025-01-20T08:00:00.000Z"
    },
    {
      "id": 2345,
      "name": "UK Sales",
      "digits": "+44 20 7946 0000",
      "country": "GB",
      "timeZone": "Europe/London",
      "open": true,
      "availabilityStatus": "open",
      "isIvr": false,
      "liveRecording": false,
      "createdAt": "2025-03-02T10:15:00.000Z"
    }
  ],
  "teams": [
    {
      "id": 90,
      "name": "Support Tier 1",
      "users": [
        {
          "id": 456,
          "name": "Maya Patel"
        },
        {
          "id": 457,
          "name": "Jordan Lee"
        }
      ]
    }
  ],
  "tags": [
    {
      "id": 678,
      "name": "Follow-up",
      "color": "#0662B5",
      "description": null
    },
    {
      "id": 679,
      "name": "Billing",
      "color": "#008f6c",
      "description": "Invoices, refunds and plan changes"
    },
    {
      "id": 680,
      "name": "Spam Call",
      "color": "#FCBB26",
      "description": null
    }
  ]
}
```

Request 2:

```json
{
  "include": [
    "users"
  ]
}
```

Sends (after https://api.aircall.io):

```
GET /v1/company
GET /v2/users?page=1&per_page=50
GET /v1/users/availabilities?page=1&per_page=50
```

Response:

```json
{
  "company": {
    "name": "Northwind Supply",
    "usersCount": 2,
    "numbersCount": 2
  },
  "users": [
    {
      "id": 456,
      "name": "Maya Patel",
      "email": "maya.patel@northwind.io",
      "availability": "in_call",
      "availabilityStatus": "available",
      "substatus": "always_opened",
      "extension": "101",
      "timeZone": "America/Los_Angeles",
      "language": "en-US",
      "wrapUpTime": 30,
      "createdAt": "2025-02-03T09:12:44.000Z"
    },
    {
      "id": 457,
      "name": "Jordan Lee",
      "email": "jordan.lee@northwind.io",
      "availability": "do_not_disturb",
      "availabilityStatus": "unavailable",
      "substatus": "out_for_lunch",
      "extension": "102",
      "timeZone": "Europe/London",
      "language": "en-GB",
      "wrapUpTime": 0,
      "createdAt": "2025-06-17T14:30:00.000Z"
    }
  ]
}
```
