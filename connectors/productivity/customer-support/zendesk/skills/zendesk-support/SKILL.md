---
name: zendesk-support
description: "How to use the zendesk connector: find tickets (search or a view) and read one with its conversation, create tickets, reply, add internal notes, change status, assignee, tags and fields or apply a macro in one update, find and save users, find organizations, search help center articles, and read Zendesk Talk stats and calls, with worked request/response examples for findTickets, getTicket, createTicket, updateTicket, findUsers, saveUser, findOrganizations, searchArticles, getTalkStats and findCalls. Use before working Zendesk Support tickets, customers, the help center or the phone channel through mesher, or when chaining its results in a workflow."
---

# Zendesk Support, Talk and Help Center

| You want | Call | Read from the answer |
|---|---|---|
| My open work | `findTickets` with `status: "unsolved"`, `assignee: "me"` | `tickets[]`, `count`, `nextPage` |
| Tickets about something | `findTickets` with `query` (and `status`, `priority`, `requester`, `organization`, `tags`, `createdSince`, `updatedSince`) | `tickets[]` |
| Unassigned tickets | `findTickets` with `assignee: "none"`, `status: "new"` | `tickets[]` |
| A view's tickets, as agents see them | `findTickets` with `view` (id or name) | `tickets[]` |
| A ticket and its conversation | `getTicket` (`comments`: how many of the latest) | `ticket`, `comments[]` (`public: false` is an internal note), `moreComments` |
| To open a ticket for a customer | `createTicket` with `requesterEmail`, `subject`, `body` | `ticket.id`, `ticket.url` |
| An internal task or follow-up | `createTicket` with `internal: true`, `type: "task"`, `dueAt` | `ticket` |
| To answer the customer | `updateTicket` with `reply` (and `status: "pending"` or `"solved"`) | `ticket.status`, `comment` |
| A note only agents see | `updateTicket` with `note` | `comment.public: false` |
| To assign, re-prioritize, retag or set fields | `updateTicket` with `assigneeEmail`, `groupId`, `priority`, `addTags`/`removeTags`, `customFields` | `ticket` |
| To apply a macro | `updateTicket` with `macro` (id or title), plus anything to set over it | `macro`, `ticket`, `comment` |
| A customer or agent | `findUsers` with `query` (name, email, phone) or `ids` | `users[]` with `organization` |
| To add or change a customer | `saveUser` with `email` (create or update) or `userId` | `user`, `created` |
| A company | `findOrganizations` with `name` (part of it) | `organizations[]` (`domainNames`, `tags`, `notes`) |
| An article to send a customer | `searchArticles` with `query` | `articles[]` (`url`, `snippet`) |
| The phone queue and today's calls | `getTalkStats` (`agents: true` for each agent) | `queue`, `account`, `agents`, `agentActivity[]` |
| Call records (missed, abandoned, by agent) | `findCalls` with `since` and filters | `calls[]`, `nextSince` |

- **Sign-in.** mesher sends HTTP Basic `<agent email>/token:<API token>`: calls act as that
  agent, with their role's permissions (an end user's email cannot read tickets; Talk call
  records need an admin or an agent who can manage channels). Zendesk labels API tokens
  deprecated in favour of OAuth, but they still work; OAuth cannot be set up here because its
  URLs differ for every subdomain. A 401 means the email or token was refused, or token
  access is off (Admin Center > Apps and integrations > APIs > Zendesk API).
- **Search.** `findTickets` builds a Zendesk search (`type:ticket` plus your words and
  filters) and shows the first 1,000 matches at most: `count` is the full number, so narrow
  by status, dates or tags rather than paging far. `query` takes any Zendesk search syntax
  (`subject:"refund"`, `via:phone`, `custom_field_360005:billing`). Several `tags` match
  tickets with any of them. Dates: `2026-12-01`, a date-time, or a span such as `4hours`
  or `2days`. New tickets can take a few minutes to show up in search. `view` instead
  lists a view's tickets in the view's own order, and takes no other filter; a view name
  that matches several views answers their ids to choose from.
- **People** in tickets and comments come as `{id, name, email}`; `assignee` is null when
  nobody is assigned.
- **Updates.** One `updateTicket` makes one change to the ticket: a macro (applied first,
  so whatever else you give wins over it), the fields you give, and one comment, a `reply`
  (public, emailed to the requester) or a `note` (internal). Confirm a reply's text with the
  user before sending it. `solved` tickets close on their own after a few days, and a closed
  ticket cannot be changed. `assigneeEmail` names an agent; `groupId` a group (the
  ticket's `groupId` in `getTicket` shows ids in use). Custom fields take
  `[{id, value}]`; `getTicket` lists a ticket's.
- **Users.** `saveUser` with an `email` (or `externalId`) updates that user or creates one;
  with `userId` it updates that user (an `email` given then is added as a secondary
  email). `tags` replaces the user's tags. A new user may get Zendesk's welcome email,
  depending on the account's settings.
- **Help Center.** Articles are found in the locale you give (default: the help center's).
  `url` is the public link to send a customer; `withBody` adds the HTML. With several
  brands, each brand's help center is on its own subdomain.
- **Talk.** `getTalkStats` covers today so far, in the account's time zone, durations in
  seconds. `findCalls` reads call records created or changed since a time (Zendesk allows
  10 such requests a minute); call it again with `since: nextSince` to read on.
- **Not here:** Zendesk Chat (its API takes OAuth tokens only), Zendesk Sell (the
  `zendesk-sell` connector) and Zendesk QA (the `zendesk-qa` connector).
- **Errors** quote Zendesk: `Zendesk answered 422: RecordInvalid: Record validation errors
  (Requester: Email is invalid)`. `No help desk at <subdomain>.zendesk.com` means the
  subdomain input is wrong.

## findTickets

Finds tickets by words, status, priority, assignee, requester, organization, tags and dates (Zendesk search), or lists a view's tickets by view id or name; each with its requester and assignee named.

Request 1:

```json
{
  "status": "unsolved",
  "assignee": "me",
  "limit": 2
}
```

Response 1:

```json
{
  "count": 14,
  "tickets": [
    {
      "id": 4812,
      "subject": "Refund for duplicate charge on invoice INV-2291",
      "status": "open",
      "priority": "high",
      "type": "question",
      "requester": {
        "id": 9001,
        "name": "Maya Patel",
        "email": "maya.patel@brightlane.io"
      },
      "assignee": {
        "id": 9002,
        "name": "Tom Becker",
        "email": "tom@acme-support.com"
      },
      "groupId": 301,
      "organizationId": 801,
      "tags": [
        "billing",
        "refund"
      ],
      "createdAt": "2026-12-17T09:12:44Z",
      "updatedAt": "2026-12-18T15:03:10Z",
      "url": "https://acme.zendesk.com/agent/tickets/4812"
    },
    {
      "id": 4807,
      "subject": "Cannot sign in after password reset",
      "status": "pending",
      "priority": "normal",
      "type": "problem",
      "requester": {
        "id": 9004,
        "name": "Jon Reyes",
        "email": "jon.reyes@northwind.example"
      },
      "assignee": {
        "id": 9002,
        "name": "Tom Becker",
        "email": "tom@acme-support.com"
      },
      "groupId": 302,
      "organizationId": 802,
      "tags": [
        "login"
      ],
      "createdAt": "2026-12-16T18:25:03Z",
      "updatedAt": "2026-12-18T11:47:52Z",
      "url": "https://acme.zendesk.com/agent/tickets/4807"
    }
  ],
  "nextPage": 2
}
```

Request 2:

```json
{
  "query": "duplicate charge",
  "requester": "maya.patel@brightlane.io",
  "createdSince": "2026-12-01"
}
```

Response 2:

```json
{
  "count": 1,
  "tickets": [
    {
      "id": 4812,
      "subject": "Refund for duplicate charge on invoice INV-2291",
      "status": "open",
      "priority": "high",
      "type": "question",
      "requester": {
        "id": 9001,
        "name": "Maya Patel",
        "email": "maya.patel@brightlane.io"
      },
      "assignee": {
        "id": 9002,
        "name": "Tom Becker",
        "email": "tom@acme-support.com"
      },
      "groupId": 301,
      "organizationId": 801,
      "tags": [
        "billing",
        "refund"
      ],
      "createdAt": "2026-12-17T09:12:44Z",
      "updatedAt": "2026-12-18T15:03:10Z",
      "url": "https://acme.zendesk.com/agent/tickets/4812"
    }
  ],
  "nextPage": null
}
```

Request 3:

```json
{
  "view": "Unassigned billing"
}
```

Response 3:

```json
{
  "count": 1,
  "tickets": [
    {
      "id": 4815,
      "subject": "Invoice shows an old billing address",
      "status": "new",
      "priority": null,
      "type": null,
      "requester": {
        "id": 9004,
        "name": "Jon Reyes",
        "email": "jon.reyes@northwind.example"
      },
      "assignee": null,
      "groupId": 301,
      "organizationId": 802,
      "tags": [
        "billing"
      ],
      "createdAt": "2026-12-18T16:42:07Z",
      "updatedAt": "2026-12-18T16:42:07Z",
      "url": "https://acme.zendesk.com/agent/tickets/4815"
    }
  ],
  "nextPage": null
}
```

## getTicket

Reads a ticket with its requester, assignee, group, organization, custom fields and its latest comments (public replies and internal notes, oldest first), each author named.

Request 1:

```json
{
  "ticketId": 4812,
  "comments": 3
}
```

Response 1:

```json
{
  "ticket": {
    "id": 4812,
    "subject": "Refund for duplicate charge on invoice INV-2291",
    "status": "open",
    "priority": "high",
    "type": "question",
    "requester": {
      "id": 9001,
      "name": "Maya Patel",
      "email": "maya.patel@brightlane.io"
    },
    "assignee": {
      "id": 9002,
      "name": "Tom Becker",
      "email": "tom@acme-support.com"
    },
    "groupId": 301,
    "organizationId": 801,
    "tags": [
      "billing",
      "refund"
    ],
    "createdAt": "2026-12-17T09:12:44Z",
    "updatedAt": "2026-12-18T15:03:10Z",
    "url": "https://acme.zendesk.com/agent/tickets/4812",
    "groupName": "Billing",
    "organizationName": "Brightlane",
    "customFields": [
      {
        "id": 360005,
        "value": "billing"
      }
    ],
    "dueAt": null,
    "channel": "email",
    "satisfaction": "unoffered"
  },
  "comments": [
    {
      "id": 91002,
      "author": {
        "id": 9002,
        "name": "Tom Becker",
        "email": "tom@acme-support.com"
      },
      "public": true,
      "body": "Thanks Maya, could you send the invoice PDF so we can match both charges?",
      "createdAt": "2026-12-17T10:02:51Z",
      "channel": "web",
      "attachments": []
    },
    {
      "id": 91003,
      "author": {
        "id": 9001,
        "name": "Maya Patel",
        "email": "maya.patel@brightlane.io"
      },
      "public": true,
      "body": "Sure, the invoice is attached.",
      "createdAt": "2026-12-18T08:41:27Z",
      "channel": "email",
      "attachments": [
        {
          "fileName": "INV-2291.pdf",
          "url": "https://acme.zendesk.com/attachments/token/Xk2v9QhT/?name=INV-2291.pdf",
          "contentType": "application/pdf",
          "size": 48211
        }
      ]
    },
    {
      "id": 91004,
      "author": {
        "id": 9003,
        "name": "Lena Ortiz",
        "email": "lena@acme-support.com"
      },
      "public": false,
      "body": "Approved the refund in Stripe; Tom, please confirm with the customer.",
      "createdAt": "2026-12-18T15:03:10Z",
      "channel": "web",
      "attachments": []
    }
  ],
  "moreComments": true
}
```

Request 2:

```json
{
  "ticketId": 4807,
  "comments": 0
}
```

Response 2:

```json
{
  "ticket": {
    "id": 4807,
    "subject": "Cannot sign in after password reset",
    "status": "pending",
    "priority": "normal",
    "type": "problem",
    "requester": {
      "id": 9004,
      "name": "Jon Reyes",
      "email": "jon.reyes@northwind.example"
    },
    "assignee": null,
    "groupId": 302,
    "organizationId": 802,
    "tags": [
      "login"
    ],
    "createdAt": "2026-12-16T18:25:03Z",
    "updatedAt": "2026-12-18T11:47:52Z",
    "url": "https://acme.zendesk.com/agent/tickets/4807",
    "groupName": null,
    "organizationName": "Northwind Traders",
    "customFields": [],
    "dueAt": null,
    "channel": "web",
    "satisfaction": "unoffered"
  },
  "comments": [],
  "moreComments": false
}
```

## createTicket

Creates a ticket for a requester (found or created by email), with its first comment public or as an internal note, priority, type, status, tags, assignee, group, custom fields and due date.

Request 1:

```json
{
  "subject": "Invoice shows the wrong VAT number",
  "body": "Our VAT number on INV-2302 should be GB 123 4567 89.",
  "requesterEmail": "jon.reyes@northwind.example",
  "requesterName": "Jon Reyes",
  "priority": "normal",
  "type": "question",
  "tags": [
    "billing",
    "vat"
  ],
  "groupId": 301
}
```

Response 1:

```json
{
  "ticket": {
    "id": 4820,
    "subject": "Invoice shows the wrong VAT number",
    "status": "new",
    "priority": "normal",
    "type": "question",
    "requester": {
      "id": 9004
    },
    "assignee": null,
    "groupId": 301,
    "organizationId": 802,
    "tags": [
      "billing",
      "vat"
    ],
    "createdAt": "2026-12-18T17:05:40Z",
    "updatedAt": "2026-12-18T17:05:40Z",
    "url": "https://acme.zendesk.com/agent/tickets/4820"
  }
}
```

Request 2:

```json
{
  "subject": "Follow up with Brightlane on renewal",
  "body": "Call Maya before the 31st about the renewal quote.",
  "internal": true,
  "type": "task",
  "status": "open",
  "dueAt": "2026-12-30",
  "assigneeEmail": "tom@acme-support.com"
}
```

Response 2:

```json
{
  "ticket": {
    "id": 4821,
    "subject": "Follow up with Brightlane on renewal",
    "status": "open",
    "priority": null,
    "type": "task",
    "requester": {
      "id": 9002
    },
    "assignee": {
      "id": 9002
    },
    "groupId": 301,
    "organizationId": null,
    "tags": [],
    "createdAt": "2026-12-18T17:06:12Z",
    "updatedAt": "2026-12-18T17:06:12Z",
    "url": "https://acme.zendesk.com/agent/tickets/4821"
  }
}
```

## updateTicket

Changes a ticket's status, priority, type, subject, assignee, group, tags (set, add or remove), custom fields or due date, and adds a public reply or an internal note, applying a macro by id or name first if asked, all in one update.

Tags: `tags` replaces them all; `addTags`/`removeTags` read the ticket and write the result with Zendesk's safe update, so a change made meanwhile is refused (409) rather than lost.

Request 1:

```json
{
  "ticketId": 4812,
  "status": "solved",
  "reply": "We've refunded the duplicate charge of $49.00; it will show on your card within 5 business days."
}
```

Response 1:

```json
{
  "ticket": {
    "id": 4812,
    "subject": "Refund for duplicate charge on invoice INV-2291",
    "status": "solved",
    "priority": "high",
    "type": "question",
    "requester": {
      "id": 9001
    },
    "assignee": {
      "id": 9002
    },
    "groupId": 301,
    "organizationId": 801,
    "tags": [
      "billing",
      "refund"
    ],
    "createdAt": "2026-12-17T09:12:44Z",
    "updatedAt": "2026-12-18T17:20:31Z",
    "url": "https://acme.zendesk.com/agent/tickets/4812"
  },
  "comment": {
    "public": true,
    "body": "We've refunded the duplicate charge of $49.00; it will show on your card within 5 business days."
  }
}
```

Request 2:

```json
{
  "ticketId": 4807,
  "macro": "Escalate to Tier 2",
  "note": "Customer confirmed the reset email arrives; the SSO mapping looks wrong.",
  "addTags": [
    "sso"
  ],
  "removeTags": [
    "login"
  ]
}
```

Response 2:

```json
{
  "ticket": {
    "id": 4807,
    "subject": "Cannot sign in after password reset",
    "status": "pending",
    "priority": "high",
    "type": "problem",
    "requester": {
      "id": 9004
    },
    "assignee": null,
    "groupId": 302,
    "organizationId": 802,
    "tags": [
      "escalated",
      "sso"
    ],
    "createdAt": "2026-12-16T18:25:03Z",
    "updatedAt": "2026-12-18T17:22:09Z",
    "url": "https://acme.zendesk.com/agent/tickets/4807"
  },
  "comment": {
    "public": false,
    "body": "Customer confirmed the reset email arrives; the SSO mapping looks wrong."
  },
  "macro": {
    "id": 7701,
    "title": "Escalate to Tier 2"
  }
}
```

## findUsers

Finds customers and agents by name, email, phone or any user search syntax, by role, by external id or by ids, each with their organization.

Request 1:

```json
{
  "query": "brightlane"
}
```

Response 1:

```json
{
  "count": 2,
  "users": [
    {
      "id": 9001,
      "name": "Maya Patel",
      "email": "maya.patel@brightlane.io",
      "phone": "+44 20 7946 0412",
      "role": "end-user",
      "organization": {
        "id": 801,
        "name": "Brightlane"
      },
      "tags": [
        "enterprise"
      ],
      "externalId": "crm-44812",
      "timeZone": "London",
      "locale": "en-US",
      "verified": true,
      "suspended": false,
      "lastLoginAt": "2026-12-17T09:05:12Z",
      "createdAt": "2024-11-02T14:20:31Z",
      "notes": "",
      "details": "",
      "userFields": {
        "plan": "enterprise"
      },
      "url": "https://acme.zendesk.com/agent/users/9001"
    },
    {
      "id": 9005,
      "name": "Priya Shah",
      "email": "priya@brightlane.io",
      "phone": null,
      "role": "end-user",
      "organization": {
        "id": 801,
        "name": "Brightlane"
      },
      "tags": [],
      "externalId": null,
      "timeZone": "London",
      "locale": "en-US",
      "verified": true,
      "suspended": false,
      "lastLoginAt": null,
      "createdAt": "2026-02-11T11:30:00Z",
      "notes": "",
      "details": "",
      "userFields": {},
      "url": "https://acme.zendesk.com/agent/users/9005"
    }
  ],
  "nextPage": null
}
```

Request 2:

```json
{
  "query": "Becker",
  "role": "agent"
}
```

Response 2:

```json
{
  "count": 1,
  "users": [
    {
      "id": 9002,
      "name": "Tom Becker",
      "email": "tom@acme-support.com",
      "phone": null,
      "role": "agent",
      "organization": null,
      "tags": [],
      "externalId": null,
      "timeZone": "Berlin",
      "locale": "en-US",
      "verified": true,
      "suspended": false,
      "lastLoginAt": "2026-12-18T16:40:02Z",
      "createdAt": "2025-03-04T10:15:00Z",
      "notes": "",
      "details": "",
      "userFields": {},
      "url": "https://acme.zendesk.com/agent/users/9002"
    }
  ],
  "nextPage": null
}
```

Request 3:

```json
{
  "ids": [
    9001,
    9004
  ]
}
```

Response 3:

```json
{
  "count": 2,
  "users": [
    {
      "id": 9001,
      "name": "Maya Patel",
      "email": "maya.patel@brightlane.io",
      "phone": "+44 20 7946 0412",
      "role": "end-user",
      "organization": {
        "id": 801,
        "name": "Brightlane"
      },
      "tags": [
        "enterprise"
      ],
      "externalId": "crm-44812",
      "timeZone": "London",
      "locale": "en-US",
      "verified": true,
      "suspended": false,
      "lastLoginAt": "2026-12-17T09:05:12Z",
      "createdAt": "2024-11-02T14:20:31Z",
      "notes": "",
      "details": "",
      "userFields": {
        "plan": "enterprise"
      },
      "url": "https://acme.zendesk.com/agent/users/9001"
    },
    {
      "id": 9004,
      "name": "Jon Reyes",
      "email": "jon.reyes@northwind.example",
      "phone": null,
      "role": "end-user",
      "organization": {
        "id": 802,
        "name": "Northwind Traders"
      },
      "tags": [],
      "externalId": null,
      "timeZone": "London",
      "locale": "en-US",
      "verified": true,
      "suspended": false,
      "lastLoginAt": "2026-12-16T18:22:00Z",
      "createdAt": "2025-08-19T07:44:10Z",
      "notes": "",
      "details": "",
      "userFields": {},
      "url": "https://acme.zendesk.com/agent/users/9004"
    }
  ],
  "nextPage": null
}
```

## saveUser

Creates a user or updates the one with that email or external id (or a user by id): name, role, phone, organization, tags, notes, details and custom user fields.

Request 1:

```json
{
  "email": "priya@brightlane.io",
  "name": "Priya Shah",
  "organizationId": 801,
  "phone": "+44 20 7946 0958",
  "tags": [
    "vip"
  ]
}
```

Response 1:

```json
{
  "user": {
    "id": 9005,
    "name": "Priya Shah",
    "email": "priya@brightlane.io",
    "phone": "+44 20 7946 0958",
    "role": "end-user",
    "organization": {
      "id": 801
    },
    "tags": [
      "vip"
    ],
    "externalId": null,
    "timeZone": "London",
    "locale": "en-US",
    "verified": true,
    "suspended": false,
    "lastLoginAt": null,
    "createdAt": "2026-02-11T11:30:00Z",
    "notes": "",
    "details": "",
    "userFields": {},
    "url": "https://acme.zendesk.com/agent/users/9005"
  },
  "created": true
}
```

Request 2:

```json
{
  "userId": 9001,
  "notes": "Prefers email; renewal due 2027-01-31.",
  "userFields": {
    "plan": "enterprise"
  }
}
```

Response 2:

```json
{
  "user": {
    "id": 9001,
    "name": "Maya Patel",
    "email": "maya.patel@brightlane.io",
    "phone": "+44 20 7946 0412",
    "role": "end-user",
    "organization": {
      "id": 801
    },
    "tags": [
      "enterprise"
    ],
    "externalId": "crm-44812",
    "timeZone": "London",
    "locale": "en-US",
    "verified": true,
    "suspended": false,
    "lastLoginAt": "2026-12-17T09:05:12Z",
    "createdAt": "2024-11-02T14:20:31Z",
    "notes": "Prefers email; renewal due 2027-01-31.",
    "details": "",
    "userFields": {
      "plan": "enterprise"
    },
    "url": "https://acme.zendesk.com/agent/users/9001"
  },
  "created": false
}
```

## findOrganizations

Finds organizations by part of their name, external id or ids, or lists them all, with domains, tags, notes and custom fields.

Request 1:

```json
{
  "name": "north"
}
```

Response 1:

```json
{
  "count": 2,
  "organizations": [
    {
      "id": 802,
      "name": "Northwind Traders",
      "domainNames": [
        "northwind.example"
      ],
      "tags": [
        "smb"
      ],
      "details": "",
      "notes": "",
      "groupId": null,
      "externalId": null,
      "sharedTickets": false,
      "fields": {},
      "createdAt": "2025-08-19T07:40:00Z",
      "updatedAt": "2026-11-28T13:10:00Z",
      "url": "https://acme.zendesk.com/agent/organizations/802"
    },
    {
      "id": 805,
      "name": "Northstar Health",
      "domainNames": [
        "northstarhealth.example"
      ],
      "tags": [
        "trial"
      ],
      "details": "",
      "notes": "",
      "groupId": null,
      "externalId": null,
      "sharedTickets": false,
      "fields": {},
      "createdAt": "2026-12-01T15:00:00Z",
      "updatedAt": "2026-12-01T15:00:00Z",
      "url": "https://acme.zendesk.com/agent/organizations/805"
    }
  ],
  "nextPage": null
}
```

Request 2:

```json
{
  "limit": 2
}
```

Response 2:

```json
{
  "count": 37,
  "organizations": [
    {
      "id": 801,
      "name": "Brightlane",
      "domainNames": [
        "brightlane.io"
      ],
      "tags": [
        "enterprise"
      ],
      "details": "2 Kingsway, London WC2B 6AN",
      "notes": "",
      "groupId": 301,
      "externalId": "acct-1187",
      "sharedTickets": true,
      "fields": {
        "plan": "enterprise"
      },
      "createdAt": "2024-10-30T09:00:00Z",
      "updatedAt": "2026-11-28T13:10:00Z",
      "url": "https://acme.zendesk.com/agent/organizations/801"
    },
    {
      "id": 802,
      "name": "Northwind Traders",
      "domainNames": [
        "northwind.example"
      ],
      "tags": [
        "smb"
      ],
      "details": "",
      "notes": "",
      "groupId": null,
      "externalId": null,
      "sharedTickets": false,
      "fields": {},
      "createdAt": "2025-08-19T07:40:00Z",
      "updatedAt": "2026-11-28T13:10:00Z",
      "url": "https://acme.zendesk.com/agent/organizations/802"
    }
  ],
  "nextPage": 2
}
```

## searchArticles

Searches the help center's articles by words, locale, category, section or labels, with the matching passage and the link to send customers, and the article HTML when asked.

Request 1:

```json
{
  "query": "refund duplicate charge",
  "limit": 2
}
```

Response 1:

```json
{
  "count": 5,
  "articles": [
    {
      "id": 360044120,
      "title": "Refunds for duplicate charges",
      "snippet": "We <em>refund</em> the second <em>charge</em> within 5 business days",
      "url": "https://help.acme.example/hc/en-us/articles/360044120",
      "sectionId": 360009,
      "locale": "en-us",
      "labels": [
        "billing",
        "refunds"
      ],
      "promoted": true,
      "draft": false,
      "voteSum": 12,
      "updatedAt": "2026-10-14T09:00:00Z"
    },
    {
      "id": 360044188,
      "title": "Reading your invoice",
      "snippet": "If you see a <em>duplicate</em> line, contact us for a <em>refund</em>",
      "url": "https://help.acme.example/hc/en-us/articles/360044188",
      "sectionId": 360009,
      "locale": "en-us",
      "labels": [
        "billing"
      ],
      "promoted": false,
      "draft": false,
      "voteSum": 3,
      "updatedAt": "2026-08-02T12:00:00Z"
    }
  ],
  "nextPage": 2
}
```

Request 2:

```json
{
  "query": "single sign-on",
  "locale": "en-us",
  "labels": [
    "sso"
  ],
  "withBody": true
}
```

Response 2:

```json
{
  "count": 1,
  "articles": [
    {
      "id": 360051002,
      "title": "Setting up single sign-on",
      "snippet": "Turn on <em>single</em> <em>sign-on</em> with SAML",
      "url": "https://help.acme.example/hc/en-us/articles/360051002",
      "sectionId": 360014,
      "locale": "en-us",
      "labels": [
        "sso",
        "admin"
      ],
      "promoted": false,
      "draft": false,
      "voteSum": 8,
      "updatedAt": "2026-11-20T16:00:00Z",
      "body": "<h2>Before you start</h2><p>Make sure the identity provider sends the user's email as the NameID.</p>"
    }
  ],
  "nextPage": null
}
```

## getTalkStats

Today's Zendesk Talk numbers so far, in the account's time zone: the queue right now, calls, waits, abandons and voicemails, agents' totals, and each agent's state and calls when asked.

Request 1:

```json
{}
```

Response 1:

```json
{
  "queue": {
    "agentsOnline": 4,
    "aiAgentCalls": 0,
    "averageWaitTime": 18,
    "callbacksWaiting": 1,
    "callsWaiting": 2,
    "embeddableCallbacksWaiting": 0,
    "longestWaitTime": 41
  },
  "account": {
    "averageCallDuration": 214,
    "averageCallbackWaitTime": 95,
    "averageHoldTime": 12,
    "averageQueueWaitTime": 22,
    "averageTimeToAnswer": 9,
    "averageWrapUpTime": 48,
    "maxCallsWaiting": 5,
    "maxQueueWaitTime": 186,
    "totalCallDuration": 9416,
    "totalCallbackCalls": 3,
    "totalCalls": 44,
    "totalCallsAbandonedInQueue": 4,
    "totalCallsOutsideBusinessHours": 0,
    "totalCallsWithExceededQueueWaitTime": 1,
    "totalCallsWithRequestedVoicemail": 2,
    "totalEmbeddableCallbackCalls": 0,
    "totalHoldTime": 528,
    "totalInboundCalls": 38,
    "totalOutboundCalls": 6,
    "totalTextbackRequests": 0,
    "totalVoicemails": 3,
    "totalWrapUpTime": 2112
  },
  "agents": {
    "averageAcceptedTransfers": 1,
    "averageAvailableTime": 9120,
    "averageAwayTime": 1260,
    "averageCallsAccepted": 9,
    "averageCallsDenied": 0,
    "averageCallsMissed": 1,
    "averageCallsPutOnHold": 2,
    "averageHoldTime": 12,
    "averageOnlineTime": 11400,
    "averageStartedTransfers": 1,
    "averageTalkTime": 166,
    "averageTransfersOnlyTime": 0,
    "averageWrapUpTime": 48,
    "totalAcceptedTransfers": 3,
    "totalCallsAccepted": 37,
    "totalCallsDenied": 1,
    "totalCallsMissed": 4,
    "totalCallsPutOnHold": 9,
    "totalHoldTime": 528,
    "totalStartedTransfers": 3,
    "totalTalkTime": 6142,
    "totalWrapUpTime": 2112
  }
}
```

Request 2:

```json
{
  "agents": true,
  "phoneNumberIds": [
    10062
  ],
  "groupIds": [
    302
  ]
}
```

Response 2:

```json
{
  "queue": {
    "agentsOnline": 4,
    "aiAgentCalls": 0,
    "averageWaitTime": 18,
    "callbacksWaiting": 1,
    "callsWaiting": 2,
    "embeddableCallbacksWaiting": 0,
    "longestWaitTime": 41
  },
  "account": {
    "averageCallDuration": 214,
    "averageCallbackWaitTime": 95,
    "averageHoldTime": 12,
    "averageQueueWaitTime": 22,
    "averageTimeToAnswer": 9,
    "averageWrapUpTime": 48,
    "maxCallsWaiting": 5,
    "maxQueueWaitTime": 186,
    "totalCallDuration": 9416,
    "totalCallbackCalls": 3,
    "totalCalls": 44,
    "totalCallsAbandonedInQueue": 4,
    "totalCallsOutsideBusinessHours": 0,
    "totalCallsWithExceededQueueWaitTime": 1,
    "totalCallsWithRequestedVoicemail": 2,
    "totalEmbeddableCallbackCalls": 0,
    "totalHoldTime": 528,
    "totalInboundCalls": 38,
    "totalOutboundCalls": 6,
    "totalTextbackRequests": 0,
    "totalVoicemails": 3,
    "totalWrapUpTime": 2112
  },
  "agents": {
    "averageAcceptedTransfers": 1,
    "averageAvailableTime": 9120,
    "averageAwayTime": 1260,
    "averageCallsAccepted": 9,
    "averageCallsDenied": 0,
    "averageCallsMissed": 1,
    "averageCallsPutOnHold": 2,
    "averageHoldTime": 12,
    "averageOnlineTime": 11400,
    "averageStartedTransfers": 1,
    "averageTalkTime": 166,
    "averageTransfersOnlyTime": 0,
    "averageWrapUpTime": 48,
    "totalAcceptedTransfers": 3,
    "totalCallsAccepted": 37,
    "totalCallsDenied": 1,
    "totalCallsMissed": 4,
    "totalCallsPutOnHold": 9,
    "totalHoldTime": 528,
    "totalStartedTransfers": 3,
    "totalTalkTime": 6142,
    "totalWrapUpTime": 2112
  },
  "agentActivity": [
    {
      "agentId": 9002,
      "agentState": "online",
      "availableTime": 10340,
      "avatarUrl": "https://acme.zendesk.com/system/photos/9002/tom.png",
      "awayTime": 900,
      "callStatus": "on_call",
      "callsAccepted": 12,
      "callsDenied": 0,
      "callsMissed": 1,
      "callsUnreachable": 0,
      "forwardingNumber": null,
      "name": "Tom Becker",
      "onlineTime": 12400,
      "transfersOnlyTime": 0,
      "totalCallDuration": 2801,
      "totalTalkTime": 2410,
      "totalWrapUpTime": 590,
      "via": "client"
    }
  ]
}
```

## findCalls

Lists the Talk calls made or changed since a time, filtered by direction, outcome, agent or ticket, with durations, waits, the customer and the linked ticket.

Admins and agents who can manage channels may read calls; Zendesk allows 10 of these requests a minute.

Request 1:

```json
{
  "since": "2026-12-18T00:00:00Z",
  "direction": "inbound"
}
```

Response 1:

```json
{
  "calls": [
    {
      "agentId": 9002,
      "aiAgent": null,
      "aiAgentTimeSpent": 0,
      "callCharge": "0.025000",
      "callGroupId": 302,
      "callRecordingConsent": "always",
      "callRecordingConsentAction": null,
      "callRecordingConsentKeypress": null,
      "callback": false,
      "callbackSource": null,
      "completionStatus": "completed",
      "consultationTime": 0,
      "createdAt": "2026-12-18T09:02:11Z",
      "customerId": 9001,
      "customerRequestedVoicemail": false,
      "defaultGroup": true,
      "direction": "inbound",
      "duration": 312,
      "exceededQueueWaitTime": false,
      "holdTime": 0,
      "id": 70217,
      "ivrAction": null,
      "ivrDestinationGroupName": null,
      "ivrHops": null,
      "ivrRoutedTo": null,
      "ivrTimeSpent": null,
      "line": "+442079460100",
      "lineId": 10062,
      "lineType": "phone",
      "minutesBilled": 6,
      "notRecordingTime": 0,
      "outsideBusinessHours": false,
      "overflowed": false,
      "overflowedTo": null,
      "phoneNumber": "+442079460100",
      "phoneNumberId": 10062,
      "qualityIssues": [],
      "recordingControlInteractions": 0,
      "recordingTime": 251,
      "talkTime": 251,
      "ticketId": 4812,
      "timeToAnswer": 12,
      "updatedAt": "2026-12-18T09:08:40Z",
      "voicemail": false,
      "waitTime": 14,
      "wrapUpTime": 30,
      "callChannel": "phone"
    },
    {
      "agentId": null,
      "aiAgent": null,
      "aiAgentTimeSpent": 0,
      "callCharge": "0.025000",
      "callGroupId": 302,
      "callRecordingConsent": "always",
      "callRecordingConsentAction": null,
      "callRecordingConsentKeypress": null,
      "callback": false,
      "callbackSource": null,
      "completionStatus": "abandoned_in_queue",
      "consultationTime": 0,
      "createdAt": "2026-12-18T11:40:31Z",
      "customerId": 9004,
      "customerRequestedVoicemail": false,
      "defaultGroup": true,
      "direction": "inbound",
      "duration": 95,
      "exceededQueueWaitTime": false,
      "holdTime": 0,
      "id": 70219,
      "ivrAction": null,
      "ivrDestinationGroupName": null,
      "ivrHops": null,
      "ivrRoutedTo": null,
      "ivrTimeSpent": null,
      "line": "+442079460100",
      "lineId": 10062,
      "lineType": "phone",
      "minutesBilled": 2,
      "notRecordingTime": 0,
      "outsideBusinessHours": false,
      "overflowed": false,
      "overflowedTo": null,
      "phoneNumber": "+442079460100",
      "phoneNumberId": 10062,
      "qualityIssues": [],
      "recordingControlInteractions": 0,
      "recordingTime": 0,
      "talkTime": 0,
      "ticketId": null,
      "timeToAnswer": null,
      "updatedAt": "2026-12-18T11:42:06Z",
      "voicemail": false,
      "waitTime": 95,
      "wrapUpTime": 0,
      "callChannel": "phone"
    }
  ],
  "nextSince": "2026-12-18T11:23:20Z",
  "truncated": false
}
```

Request 2:

```json
{
  "since": "2026-12-18",
  "limit": 1
}
```

Response 2:

```json
{
  "calls": [
    {
      "agentId": 9002,
      "aiAgent": null,
      "aiAgentTimeSpent": 0,
      "callCharge": "0.025000",
      "callGroupId": 302,
      "callRecordingConsent": "always",
      "callRecordingConsentAction": null,
      "callRecordingConsentKeypress": null,
      "callback": false,
      "callbackSource": null,
      "completionStatus": "completed",
      "consultationTime": 0,
      "createdAt": "2026-12-18T09:02:11Z",
      "customerId": 9001,
      "customerRequestedVoicemail": false,
      "defaultGroup": true,
      "direction": "inbound",
      "duration": 312,
      "exceededQueueWaitTime": false,
      "holdTime": 0,
      "id": 70217,
      "ivrAction": null,
      "ivrDestinationGroupName": null,
      "ivrHops": null,
      "ivrRoutedTo": null,
      "ivrTimeSpent": null,
      "line": "+442079460100",
      "lineId": 10062,
      "lineType": "phone",
      "minutesBilled": 6,
      "notRecordingTime": 0,
      "outsideBusinessHours": false,
      "overflowed": false,
      "overflowedTo": null,
      "phoneNumber": "+442079460100",
      "phoneNumberId": 10062,
      "qualityIssues": [],
      "recordingControlInteractions": 0,
      "recordingTime": 251,
      "talkTime": 251,
      "ticketId": 4812,
      "timeToAnswer": 12,
      "updatedAt": "2026-12-18T09:08:40Z",
      "voicemail": false,
      "waitTime": 14,
      "wrapUpTime": 30,
      "callChannel": "phone"
    }
  ],
  "nextSince": "2026-12-18T10:18:02Z",
  "truncated": true
}
```
