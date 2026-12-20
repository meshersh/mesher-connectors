---
name: freshdesk-helpdesk
description: "How to use the freshdesk connector: find tickets (by status, priority, agent, group, tags, type, dates or a filter query, or a requester's, company's or view's list) and read one with its conversation, create tickets, reply, add private or public notes, change status, priority, agent, group, tags and custom fields in one update, find and save contacts, find companies, search solution articles, and read the agents, groups, statuses and custom fields behind the ids, with worked request/response examples for findTickets, getTicket, createTicket, updateTicket, findContacts, saveContact, findCompanies, searchSolutions and getAccount. Use before working Freshdesk tickets, customers or the knowledge base through mesher, or when chaining its results in a workflow."
---

# Freshdesk

| You want | Call | Read from the answer |
|---|---|---|
| My open work | `findTickets` with `status: "unresolved"`, `agent: "me"` | `tickets[]`, `total`, `nextPage` |
| Unassigned tickets in a group | `findTickets` with `agent: "none"`, `group` (id or name) | `tickets[]` |
| Urgent or overdue tickets | `findTickets` with `priority: "urgent"` or `dueBefore: "today"` (plus `status`) | `tickets[]` |
| Tickets by tag, type, dates or a custom field | `findTickets` with `tags`, `type`, `createdSince`, `updatedSince`, or `query` (`cf_plan:'Enterprise'`) | `tickets[]` |
| A customer's or company's tickets | `findTickets` with `requester` (email, id or name) or `company` | `tickets[]` (all time) |
| A predefined view, newest first | `findTickets` with `view` (`new_and_my_open`, `watching`, `spam`, `deleted`) and `sortBy` | `tickets[]` |
| A ticket and its conversation | `getTicket` | `description`, `requester`, `company`, `conversations[]` (`kind`, `incoming`, `private`) |
| To open a ticket for a customer | `createTicket` with `email` (or `requesterId`, or `phone` + `name`), `subject`, `description` | `id`, `url` |
| To answer the customer | `updateTicket` with `reply` (and `status: "pending"` or `"resolved"`) | `ticket.status`, `reply` |
| A note only agents see | `updateTicket` with `note` (`notePublic: true` lets the customer see it) | `note.private` |
| To assign, re-prioritize, retag or set fields | `updateTicket` with `agent`, `group`, `priority`, `addTags`/`removeTags`, `customFields` | `ticket` |
| A customer | `findContacts` with `email`, `phone`, `name`, `company` or `query` | `contacts[]` |
| To add or change a customer | `saveContact` with `email` (update or create) or `id` | `contact`, `created` |
| A company | `findCompanies` with `name`, `domain` or `query` | `companies[]` (`healthScore`, `accountTier`, `renewalDate`) |
| An article to send a customer | `searchSolutions` with `term` (or `id` to read one) | `articles[]` (`text`, `url`) |
| Agent, group, status or custom field ids | `getAccount` | `me`, `agents[]`, `groups[]`, `statuses[]`, `ticketTypes[]`, `customFields[]` |

- **Sign-in.** mesher sends HTTP Basic `<API key>:X`: calls act as the agent whose key it is,
  with their role's permissions. A 401 means the key was refused: copy it again from the
  profile settings (View API key). Every call counts against the plan's per-minute API limit
  (a 429 says how long to wait); a requester list and `getTicket` cost a little more, as they
  embed the requester and company.
- **Codes as names.** Statuses are `open`, `pending`, `resolved`, `closed`; accounts add
  custom statuses (6 and up), which answers show as their number in text (`"6"`) and inputs
  take as a number: `getAccount` `statuses` names them. Priorities are `low`, `medium`,
  `high`, `urgent`. `unresolved` in `findTickets` means open, pending and every custom status.
- **Two ways to find tickets.** Filters (`status`, `priority`, `agent`, `group`, `tags`,
  `type`, `createdSince`, `updatedSince`, `dueBefore`, `query`) run Freshdesk's ticket filter:
  30 tickets a page, at most 10 pages, `total` is the full count, and changes take a few
  minutes to be indexed. Dates are days: `2026-12-01`, `today`, `yesterday`, `7daysAgo`.
  `query` adds conditions in Freshdesk's syntax (`field:value`, `field:'text'`, `:>` at
  least, `:<` at most, `AND`, `OR`, parentheses; custom fields by their `cf_` name).
  Freshdesk has no word search over tickets: find a customer's tickets by `requester`, or
  filter by fields. `requester`, `company` and `view` read the ticket list instead (with
  `sortBy` and `limit` up to 100), which cannot be filtered by the fields above; a
  requester's or company's list covers all time, other lists the past 30 days unless
  `updatedSince` is given.
- **People.** Tickets name their requester (`{id, name, email}`, name and email when
  Freshdesk sent them) and give `agentId`, `groupId` and `companyId`: `getAccount` names the
  agents and groups. `agent` inputs take `me`, `none`, an id, an email or a name; `group` an
  id, a name or `none`; a name that matches several answers their ids to choose from.
- **Updates.** `updateTicket` first changes the fields (one `PUT`), then sends the `reply`
  (emailed to the requester), then adds the `note` (private unless `notePublic`). Confirm a
  reply's text with the user before sending it. If a later step is refused, the error says
  what was already done: do not send that again. `tags` replaces the list;
  `addTags`/`removeTags` read the ticket first and keep the rest. Text with line breaks is
  sent as HTML with `<br>`; HTML is sent as it is. Closing or resolving can be refused when a
  custom field is `requiredForClosure` (`getAccount` lists them).
- **Contacts.** `saveContact` with an `email` updates the contact that has it or creates
  one (a new contact needs a `name`); with `id` it updates that contact. `tags` and
  `otherEmails` replace the lists. `findContacts` `name` matches names by their start and
  reads each match (`limit` up to 10).
- **Solutions.** `searchSolutions` finds articles in every status: send customers
  `published` ones, by their `url` in the customer portal.
- **Errors** quote Freshdesk: `Freshdesk answered 400: Validation failed: email: It should
  be a valid email address (invalid_value)`. A 404 with nothing else means the id does not
  exist, or the subdomain input is wrong.

## findTickets

Finds tickets by status, priority, agent, group, tags, type, dates or a Freshdesk filter query, or lists a requester's, a company's or a view's tickets.

Request:

```json
{
  "status": "unresolved",
  "agent": "me"
}
```

Response:

```json
{
  "total": 2,
  "tickets": [
    {
      "id": 4812,
      "subject": "Refund for duplicate charge on invoice INV-2291",
      "status": "open",
      "priority": "high",
      "type": "Question",
      "source": "email",
      "requester": {
        "id": 43000000301
      },
      "agentId": 43000000101,
      "groupId": 43000000201,
      "companyId": 43000000401,
      "tags": [
        "billing",
        "refund"
      ],
      "createdAt": "2026-12-17T09:12:44Z",
      "updatedAt": "2026-12-18T15:03:10Z",
      "dueBy": "2026-12-20T09:12:44Z",
      "url": "https://acme.freshdesk.com/a/tickets/4812"
    },
    {
      "id": 4799,
      "subject": "Export to CSV times out for large date ranges",
      "status": "6",
      "priority": "medium",
      "type": "Problem",
      "source": "portal",
      "requester": {
        "id": 43000000302
      },
      "agentId": 43000000101,
      "groupId": 43000000202,
      "companyId": 43000000402,
      "createdAt": "2026-12-14T16:40:02Z",
      "updatedAt": "2026-12-18T10:22:31Z",
      "dueBy": "2026-12-21T16:40:02Z",
      "url": "https://acme.freshdesk.com/a/tickets/4799"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "priority": "urgent",
  "group": "Billing",
  "tags": [
    "refund",
    "chargeback"
  ],
  "createdSince": "7daysAgo"
}
```

Response:

```json
{
  "total": 31,
  "tickets": [
    {
      "id": 4812,
      "subject": "Refund for duplicate charge on invoice INV-2291",
      "status": "open",
      "priority": "urgent",
      "type": "Question",
      "source": "email",
      "requester": {
        "id": 43000000301
      },
      "agentId": 43000000101,
      "groupId": 43000000201,
      "companyId": 43000000401,
      "tags": [
        "refund",
        "chargeback"
      ],
      "createdAt": "2026-12-17T09:12:44Z",
      "updatedAt": "2026-12-18T15:03:10Z",
      "dueBy": "2026-12-20T09:12:44Z",
      "url": "https://acme.freshdesk.com/a/tickets/4812"
    }
  ],
  "nextPage": 2
}
```

Request:

```json
{
  "requester": "maya.patel@brightlane.io"
}
```

Response:

```json
{
  "total": null,
  "tickets": [
    {
      "id": 4812,
      "subject": "Refund for duplicate charge on invoice INV-2291",
      "status": "open",
      "priority": "high",
      "type": "Question",
      "source": "email",
      "requester": {
        "id": 43000000301,
        "name": "Maya Patel",
        "email": "maya.patel@brightlane.io"
      },
      "agentId": 43000000101,
      "groupId": 43000000201,
      "companyId": 43000000401,
      "tags": [
        "billing",
        "refund"
      ],
      "createdAt": "2026-12-17T09:12:44Z",
      "updatedAt": "2026-12-18T15:03:10Z",
      "dueBy": "2026-12-20T09:12:44Z",
      "url": "https://acme.freshdesk.com/a/tickets/4812"
    },
    {
      "id": 4655,
      "subject": "Update billing contact",
      "status": "closed",
      "priority": "low",
      "type": "Question",
      "source": "email",
      "requester": {
        "id": 43000000301,
        "name": "Maya Patel",
        "email": "maya.patel@brightlane.io"
      },
      "agentId": 43000000101,
      "groupId": 43000000201,
      "companyId": 43000000401,
      "tags": [
        "billing"
      ],
      "createdAt": "2026-10-02T13:20:00Z",
      "updatedAt": "2026-10-04T08:11:09Z",
      "dueBy": "2026-10-05T13:20:00Z",
      "url": "https://acme.freshdesk.com/a/tickets/4655"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "view": "new_and_my_open",
  "sortBy": "updatedAt",
  "limit": 2
}
```

Response:

```json
{
  "total": null,
  "tickets": [
    {
      "id": 4812,
      "subject": "Refund for duplicate charge on invoice INV-2291",
      "status": "open",
      "priority": "high",
      "type": "Question",
      "source": "email",
      "requester": {
        "id": 43000000301,
        "name": "Maya Patel",
        "email": "maya.patel@brightlane.io"
      },
      "agentId": 43000000101,
      "groupId": 43000000201,
      "companyId": 43000000401,
      "tags": [
        "billing",
        "refund"
      ],
      "createdAt": "2026-12-17T09:12:44Z",
      "updatedAt": "2026-12-18T15:03:10Z",
      "dueBy": "2026-12-20T09:12:44Z",
      "url": "https://acme.freshdesk.com/a/tickets/4812"
    },
    {
      "id": 4799,
      "subject": "Export to CSV times out for large date ranges",
      "status": "6",
      "priority": "medium",
      "type": "Problem",
      "source": "portal",
      "requester": {
        "id": 43000000302,
        "name": "Diego Alvarez",
        "email": "diego@northwind-labs.com"
      },
      "agentId": 43000000101,
      "groupId": 43000000202,
      "companyId": 43000000402,
      "tags": [],
      "createdAt": "2026-12-14T16:40:02Z",
      "updatedAt": "2026-12-18T10:22:31Z",
      "dueBy": "2026-12-21T16:40:02Z",
      "url": "https://acme.freshdesk.com/a/tickets/4799"
    }
  ],
  "nextPage": 2
}
```

## getTicket

Reads a ticket with its description, requester, company, due dates, response times, custom fields and whole conversation (replies and notes).

Request:

```json
{
  "id": 4812
}
```

Response:

```json
{
  "id": 4812,
  "subject": "Refund for duplicate charge on invoice INV-2291",
  "status": "open",
  "priority": "high",
  "type": "Question",
  "source": "email",
  "requester": {
    "id": 43000000301,
    "name": "Maya Patel",
    "email": "maya.patel@brightlane.io",
    "phone": "+1 212 555 0187",
    "mobile": null
  },
  "agentId": 43000000101,
  "groupId": 43000000201,
  "companyId": 43000000401,
  "tags": [
    "billing",
    "refund"
  ],
  "createdAt": "2026-12-17T09:12:44Z",
  "updatedAt": "2026-12-18T15:03:10Z",
  "dueBy": "2026-12-20T09:12:44Z",
  "url": "https://acme.freshdesk.com/a/tickets/4812",
  "description": "Hi, I was charged twice for invoice INV-2291 ($49.00).\nCan you refund one of them?",
  "company": {
    "id": 43000000401,
    "name": "Brightlane"
  },
  "ccEmails": [
    "ap@brightlane.io"
  ],
  "frDueBy": "2026-12-20T09:12:44Z",
  "isEscalated": false,
  "stats": {
    "firstRespondedAt": "2026-12-17T10:02:11Z",
    "resolvedAt": null,
    "closedAt": null
  },
  "customFields": {
    "cf_order_number": null,
    "cf_plan": "Growth"
  },
  "attachments": [
    {
      "name": "INV-2291.pdf",
      "contentType": "application/pdf",
      "size": 48213,
      "url": "https://acme.attachments.freshdesk.com/data/helpdesk/attachments/production/43000000771/original/INV-2291.pdf"
    }
  ],
  "conversations": [
    {
      "id": 43000001001,
      "kind": "reply",
      "incoming": false,
      "private": false,
      "from": "Acme Support <support@acme.freshdesk.com>",
      "to": [
        "maya.patel@brightlane.io"
      ],
      "cc": [],
      "userId": 43000000101,
      "body": "Hi Maya, thanks for the invoice. I'm checking with our billing team and will reply today.",
      "createdAt": "2026-12-17T10:02:11Z",
      "attachments": []
    },
    {
      "id": 43000001002,
      "kind": "note",
      "incoming": false,
      "private": true,
      "from": null,
      "to": [],
      "cc": [],
      "userId": 43000000101,
      "body": "Stripe shows two captures for INV-2291; the second one is safe to refund.",
      "createdAt": "2026-12-17T10:20:45Z",
      "attachments": []
    },
    {
      "id": 43000001003,
      "kind": "reply",
      "incoming": true,
      "private": false,
      "from": "maya.patel@brightlane.io",
      "to": [
        "support@acme.freshdesk.com"
      ],
      "cc": [
        "ap@brightlane.io"
      ],
      "userId": 43000000301,
      "body": "Thanks Tom! Any update on the refund?",
      "createdAt": "2026-12-18T09:40:00Z",
      "attachments": [
        {
          "name": "refund-confirmation.pdf",
          "contentType": "application/pdf",
          "size": 30122,
          "url": "https://acme.attachments.freshdesk.com/data/helpdesk/attachments/production/43000000772/original/refund-confirmation.pdf"
        }
      ]
    }
  ],
  "moreConversations": false
}
```

Request:

```json
{
  "id": 4807,
  "conversations": false
}
```

Response:

```json
{
  "id": 4807,
  "subject": "Cannot sign in after password reset",
  "status": "pending",
  "priority": "medium",
  "type": "Incident",
  "source": "portal",
  "requester": {
    "id": 43000000302,
    "name": "Diego Alvarez",
    "email": "diego@northwind-labs.com",
    "phone": null,
    "mobile": null
  },
  "agentId": 43000000102,
  "groupId": 43000000202,
  "companyId": 43000000402,
  "tags": [
    "login",
    "sso"
  ],
  "createdAt": "2026-12-16T18:25:03Z",
  "updatedAt": "2026-12-18T11:47:52Z",
  "dueBy": "2026-12-19T18:25:03Z",
  "url": "https://acme.freshdesk.com/a/tickets/4807",
  "description": "After resetting my password the login page says 'Invalid credentials'.",
  "company": null,
  "ccEmails": [],
  "frDueBy": "2026-12-19T18:25:03Z",
  "isEscalated": false,
  "stats": {
    "firstRespondedAt": "2026-12-16T19:02:00Z",
    "resolvedAt": null,
    "closedAt": null
  },
  "customFields": {
    "cf_order_number": null,
    "cf_plan": "Growth"
  },
  "attachments": []
}
```

## createTicket

Creates a ticket for a requester named by email, contact id or phone, with its status, priority, type, agent, group, tags and custom fields.

Request:

```json
{
  "subject": "Refund for duplicate charge on invoice INV-2291 (follow-up)",
  "description": "Hi Maya,\nWe've opened this ticket to track your second refund.",
  "email": "maya.patel@brightlane.io",
  "priority": "high",
  "type": "Question",
  "group": "Billing",
  "tags": [
    "refund"
  ]
}
```

Response:

```json
{
  "id": 4815,
  "subject": "Refund for duplicate charge on invoice INV-2291 (follow-up)",
  "status": "open",
  "priority": "high",
  "type": "Question",
  "source": "portal",
  "requester": {
    "id": 43000000301
  },
  "agentId": null,
  "groupId": 43000000201,
  "companyId": 43000000401,
  "tags": [
    "refund"
  ],
  "createdAt": "2026-12-19T08:30:12Z",
  "updatedAt": "2026-12-19T08:30:12Z",
  "dueBy": "2026-12-22T08:30:12Z",
  "url": "https://acme.freshdesk.com/a/tickets/4815"
}
```

Request:

```json
{
  "subject": "Callback request: annual plan pricing",
  "description": "Wants a call about moving to the annual plan before Friday.",
  "phone": "+1 415 555 0142",
  "name": "Jordan Lee",
  "source": "phone",
  "agent": "Priya Nair"
}
```

Response:

```json
{
  "id": 4816,
  "subject": "Callback request: annual plan pricing",
  "status": "open",
  "priority": "low",
  "type": null,
  "source": "phone",
  "requester": {
    "id": 43000000303
  },
  "agentId": 43000000102,
  "groupId": null,
  "companyId": null,
  "tags": [],
  "createdAt": "2026-12-19T08:41:55Z",
  "updatedAt": "2026-12-19T08:41:55Z",
  "dueBy": "2026-12-22T08:41:55Z",
  "url": "https://acme.freshdesk.com/a/tickets/4816"
}
```

## updateTicket

Changes a ticket's status, priority, type, agent, group, subject, tags or custom fields, and sends a reply to the requester and/or adds a note, in one call.

Request:

```json
{
  "id": 4812,
  "status": "pending",
  "addTags": [
    "refunded"
  ],
  "reply": "Hi Maya,\n\nI've refunded the second charge of $49.00; it reaches your card in 5-10 days.\n\nTom"
}
```

Response:

```json
{
  "ticket": {
    "id": 4812,
    "subject": "Refund for duplicate charge on invoice INV-2291",
    "status": "pending",
    "priority": "high",
    "type": "Question",
    "source": "email",
    "requester": {
      "id": 43000000301
    },
    "agentId": 43000000101,
    "groupId": 43000000201,
    "companyId": 43000000401,
    "tags": [
      "billing",
      "refund",
      "refunded"
    ],
    "createdAt": "2026-12-17T09:12:44Z",
    "updatedAt": "2026-12-19T09:05:30Z",
    "dueBy": "2026-12-20T09:12:44Z",
    "url": "https://acme.freshdesk.com/a/tickets/4812"
  },
  "reply": {
    "id": 43000001010,
    "kind": "reply",
    "incoming": null,
    "private": null,
    "from": "Acme Support <support@acme.freshdesk.com>",
    "to": null,
    "cc": [],
    "userId": 43000000101,
    "body": "Hi Maya,\n\nI've refunded the second charge of $49.00; it reaches your card in 5-10 days.\n\nTom",
    "createdAt": "2026-12-19T09:05:31Z",
    "attachments": []
  },
  "note": null
}
```

Request:

```json
{
  "id": 4807,
  "priority": "high",
  "agent": "priya@acme-support.com",
  "group": 43000000202,
  "note": "Escalating to Priya: looks like the SSO bug from last week.",
  "notifyEmails": [
    "priya@acme-support.com"
  ]
}
```

Response:

```json
{
  "ticket": {
    "id": 4807,
    "subject": "Cannot sign in after password reset",
    "status": "pending",
    "priority": "high",
    "type": "Incident",
    "source": "portal",
    "requester": {
      "id": 43000000302
    },
    "agentId": 43000000102,
    "groupId": 43000000202,
    "companyId": 43000000402,
    "tags": [
      "login",
      "sso"
    ],
    "createdAt": "2026-12-16T18:25:03Z",
    "updatedAt": "2026-12-19T09:12:01Z",
    "dueBy": "2026-12-19T18:25:03Z",
    "url": "https://acme.freshdesk.com/a/tickets/4807"
  },
  "reply": null,
  "note": {
    "id": 43000001011,
    "kind": "note",
    "incoming": false,
    "private": true,
    "from": null,
    "to": null,
    "cc": null,
    "userId": 43000000101,
    "body": "Escalating to Priya: looks like the SSO bug from last week.",
    "createdAt": "2026-12-19T09:12:02Z",
    "attachments": []
  }
}
```

Request:

```json
{
  "id": 4799,
  "note": "Called Diego: he will send the export logs by Monday.",
  "notePublic": true
}
```

Response:

```json
{
  "ticket": null,
  "reply": null,
  "note": {
    "id": 43000001012,
    "kind": "note",
    "incoming": false,
    "private": false,
    "from": null,
    "to": null,
    "cc": null,
    "userId": 43000000101,
    "body": "Called Diego: he will send the export logs by Monday.",
    "createdAt": "2026-12-19T09:20:40Z",
    "attachments": []
  }
}
```

## findContacts

Finds customers by id, name, email, phone, company, state or a Freshdesk filter query, with their emails, phones, company, tags and custom fields.

Request:

```json
{
  "email": "maya.patel@brightlane.io"
}
```

Response:

```json
{
  "total": null,
  "contacts": [
    {
      "id": 43000000301,
      "name": "Maya Patel",
      "email": "maya.patel@brightlane.io",
      "otherEmails": [],
      "phone": "+1 212 555 0187",
      "mobile": null,
      "companyId": 43000000401,
      "jobTitle": "Accounts payable",
      "active": true,
      "tags": [
        "billing-admin"
      ],
      "customFields": {
        "plan": "Growth",
        "region": "US"
      },
      "createdAt": "2026-03-11T14:02:51Z",
      "updatedAt": "2026-12-17T09:12:44Z",
      "url": "https://acme.freshdesk.com/a/contacts/43000000301"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "name": "Diego"
}
```

Response:

```json
{
  "total": 1,
  "contacts": [
    {
      "id": 43000000302,
      "name": "Diego Alvarez",
      "email": "diego@northwind-labs.com",
      "otherEmails": [
        "d.alvarez@northwind-labs.com"
      ],
      "phone": null,
      "mobile": "+34 612 345 678",
      "companyId": 43000000402,
      "jobTitle": "IT manager",
      "active": true,
      "tags": [],
      "customFields": {
        "plan": "Growth",
        "region": "US"
      },
      "createdAt": "2026-03-11T14:02:51Z",
      "updatedAt": "2026-12-17T09:12:44Z",
      "url": "https://acme.freshdesk.com/a/contacts/43000000302"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "query": "company_id:43000000402 AND active:true"
}
```

Response:

```json
{
  "total": 1,
  "contacts": [
    {
      "id": 43000000302,
      "name": "Diego Alvarez",
      "email": "diego@northwind-labs.com",
      "otherEmails": [
        "d.alvarez@northwind-labs.com"
      ],
      "phone": null,
      "mobile": "+34 612 345 678",
      "companyId": 43000000402,
      "jobTitle": "IT manager",
      "active": true,
      "tags": [],
      "customFields": {
        "plan": "Growth",
        "region": "US"
      },
      "createdAt": "2026-03-11T14:02:51Z",
      "updatedAt": "2026-12-17T09:12:44Z",
      "url": "https://acme.freshdesk.com/a/contacts/43000000302"
    }
  ],
  "nextPage": null
}
```

## saveContact

Updates the contact an id or email names, or creates one when no contact has that email.

Request:

```json
{
  "email": "maya.patel@brightlane.io",
  "jobTitle": "Finance lead",
  "tags": [
    "billing-admin",
    "vip"
  ]
}
```

Response:

```json
{
  "created": false,
  "contact": {
    "id": 43000000301,
    "name": "Maya Patel",
    "email": "maya.patel@brightlane.io",
    "otherEmails": [],
    "phone": "+1 212 555 0187",
    "mobile": null,
    "companyId": 43000000401,
    "jobTitle": "Finance lead",
    "active": true,
    "tags": [
      "billing-admin",
      "vip"
    ],
    "customFields": {
      "plan": "Growth",
      "region": "US"
    },
    "createdAt": "2026-03-11T14:02:51Z",
    "updatedAt": "2026-12-19T09:30:00Z",
    "url": "https://acme.freshdesk.com/a/contacts/43000000301"
  }
}
```

Request:

```json
{
  "name": "Jordan Lee",
  "email": "jordan.lee@harborfresh.co",
  "phone": "+1 415 555 0142",
  "company": "Harbor Fresh"
}
```

Response:

```json
{
  "created": true,
  "contact": {
    "id": 43000000303,
    "name": "Jordan Lee",
    "email": "jordan.lee@harborfresh.co",
    "otherEmails": [],
    "phone": "+1 415 555 0142",
    "mobile": null,
    "companyId": 43000000403,
    "jobTitle": null,
    "active": true,
    "tags": [],
    "customFields": {
      "plan": null,
      "region": null
    },
    "createdAt": "2026-12-19T09:31:10Z",
    "updatedAt": "2026-12-19T09:31:10Z",
    "url": "https://acme.freshdesk.com/a/contacts/43000000303"
  }
}
```

## findCompanies

Finds customer companies by id, name, domain or a Freshdesk filter query, or lists them, with their domains, health, tier, renewal date and custom fields.

Request:

```json
{
  "name": "Brightlane"
}
```

Response:

```json
{
  "total": 1,
  "companies": [
    {
      "id": 43000000401,
      "name": "Brightlane",
      "description": "Logistics software, 40 seats on Growth",
      "note": null,
      "domains": [
        "brightlane.io"
      ],
      "healthScore": "Happy",
      "accountTier": "Premium",
      "renewalDate": "2027-03-31T00:00:00Z",
      "industry": "Software",
      "customFields": {
        "account_manager": "Tom Becker",
        "seats": 40
      },
      "createdAt": "2025-06-04T12:00:00Z",
      "updatedAt": "2026-12-01T09:30:00Z",
      "url": "https://acme.freshdesk.com/a/companies/43000000401"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "domain": "northwind-labs.com"
}
```

Response:

```json
{
  "total": 1,
  "companies": [
    {
      "id": 43000000402,
      "name": "Northwind Labs",
      "description": "Lab equipment maker",
      "note": "SSO rollout in progress",
      "domains": [
        "northwind-labs.com"
      ],
      "healthScore": "At risk",
      "accountTier": "Basic",
      "renewalDate": "2027-01-15T00:00:00Z",
      "industry": "Manufacturing",
      "customFields": {
        "account_manager": "Tom Becker",
        "seats": 40
      },
      "createdAt": "2025-06-04T12:00:00Z",
      "updatedAt": "2026-12-01T09:30:00Z",
      "url": "https://acme.freshdesk.com/a/companies/43000000402"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "updatedSince": "2026-12-01",
  "limit": 2
}
```

Response:

```json
{
  "total": null,
  "companies": [
    {
      "id": 43000000401,
      "name": "Brightlane",
      "description": "Logistics software, 40 seats on Growth",
      "note": null,
      "domains": [
        "brightlane.io"
      ],
      "healthScore": "Happy",
      "accountTier": "Premium",
      "renewalDate": "2027-03-31T00:00:00Z",
      "industry": "Software",
      "customFields": {
        "account_manager": "Tom Becker",
        "seats": 40
      },
      "createdAt": "2025-06-04T12:00:00Z",
      "updatedAt": "2026-12-01T09:30:00Z",
      "url": "https://acme.freshdesk.com/a/companies/43000000401"
    },
    {
      "id": 43000000402,
      "name": "Northwind Labs",
      "description": "Lab equipment maker",
      "note": "SSO rollout in progress",
      "domains": [
        "northwind-labs.com"
      ],
      "healthScore": "At risk",
      "accountTier": "Basic",
      "renewalDate": "2027-01-15T00:00:00Z",
      "industry": "Manufacturing",
      "customFields": {
        "account_manager": "Tom Becker",
        "seats": 40
      },
      "createdAt": "2025-06-04T12:00:00Z",
      "updatedAt": "2026-12-01T09:30:00Z",
      "url": "https://acme.freshdesk.com/a/companies/43000000402"
    }
  ],
  "nextPage": 2
}
```

## searchSolutions

Finds knowledge base (solution) articles by words, or reads one by id, as plain text with their category, folder and portal link to send.

Request:

```json
{
  "term": "refund",
  "limit": 5
}
```

Response:

```json
{
  "count": 2,
  "articles": [
    {
      "id": 43000000601,
      "title": "How refunds work",
      "status": "published",
      "category": {
        "id": 43000000501,
        "name": "Billing and plans"
      },
      "folder": {
        "id": 43000000551,
        "name": "Refunds"
      },
      "text": "Refunds go back to the original card within 5-10 business days.\nAnnual plans are refunded pro rata.",
      "tags": [
        "billing"
      ],
      "updatedAt": "2026-11-20T10:00:00Z",
      "url": "https://acme.freshdesk.com/support/solutions/articles/43000000601",
      "agentUrl": "https://acme.freshdesk.com/a/solutions/articles/43000000601"
    },
    {
      "id": 43000000602,
      "title": "Duplicate charges",
      "status": "draft",
      "category": {
        "id": 43000000501,
        "name": "Billing and plans"
      },
      "folder": {
        "id": 43000000551,
        "name": "Refunds"
      },
      "text": "If a card was charged twice, refund the later capture from the billing console.",
      "tags": [
        "billing"
      ],
      "updatedAt": "2026-11-20T10:00:00Z",
      "url": "https://acme.freshdesk.com/support/solutions/articles/43000000602",
      "agentUrl": "https://acme.freshdesk.com/a/solutions/articles/43000000602"
    }
  ]
}
```

Request:

```json
{
  "id": 43000000601
}
```

Response:

```json
{
  "count": 1,
  "articles": [
    {
      "id": 43000000601,
      "title": "How refunds work",
      "status": "published",
      "category": {
        "id": 43000000501,
        "name": "Billing and plans"
      },
      "folder": {
        "id": 43000000551,
        "name": "Refunds"
      },
      "text": "Refunds go back to the original card within 5-10 business days.\nAnnual plans are refunded pro rata.",
      "tags": [
        "billing"
      ],
      "updatedAt": "2026-11-20T10:00:00Z",
      "url": "https://acme.freshdesk.com/support/solutions/articles/43000000601",
      "agentUrl": "https://acme.freshdesk.com/a/solutions/articles/43000000601"
    }
  ]
}
```

## getAccount

Reads who the API key signs in as, the agents and groups, and the ticket statuses (custom ones too), types, sources and custom fields that other tools take.

Request:

```json
{}
```

Response:

```json
{
  "me": {
    "id": 43000000101,
    "name": "Tom Becker",
    "email": "tom@acme-support.com",
    "groupIds": [
      43000000201
    ]
  },
  "agents": [
    {
      "id": 43000000101,
      "name": "Tom Becker",
      "email": "tom@acme-support.com",
      "available": true,
      "occasional": false
    },
    {
      "id": 43000000102,
      "name": "Priya Nair",
      "email": "priya@acme-support.com",
      "available": false,
      "occasional": false
    }
  ],
  "groups": [
    {
      "id": 43000000201,
      "name": "Billing",
      "description": "Invoices, refunds and plans"
    },
    {
      "id": 43000000202,
      "name": "Technical support",
      "description": "Product issues"
    }
  ],
  "statuses": [
    {
      "id": 2,
      "name": "Open",
      "customerLabel": "Being Processed"
    },
    {
      "id": 3,
      "name": "Pending",
      "customerLabel": "Awaiting your Reply"
    },
    {
      "id": 4,
      "name": "Resolved",
      "customerLabel": "This ticket has been Resolved"
    },
    {
      "id": 5,
      "name": "Closed",
      "customerLabel": "This ticket has been Closed"
    },
    {
      "id": 6,
      "name": "Waiting on Customer",
      "customerLabel": "Awaiting your Reply"
    }
  ],
  "ticketTypes": [
    "Question",
    "Incident",
    "Problem",
    "Feature Request",
    "Refund"
  ],
  "sources": [
    {
      "id": 1,
      "name": "Email"
    },
    {
      "id": 2,
      "name": "Portal"
    },
    {
      "id": 3,
      "name": "Phone"
    },
    {
      "id": 7,
      "name": "Chat"
    },
    {
      "id": 9,
      "name": "Feedback Widget"
    },
    {
      "id": 10,
      "name": "Outbound Email"
    }
  ],
  "customFields": [
    {
      "name": "cf_plan",
      "label": "Plan",
      "type": "custom_dropdown",
      "choices": [
        "Starter",
        "Growth",
        "Enterprise"
      ],
      "requiredForClosure": true
    },
    {
      "name": "cf_order_number",
      "label": "Order number",
      "type": "custom_text",
      "choices": null,
      "requiredForClosure": false
    }
  ]
}
```
