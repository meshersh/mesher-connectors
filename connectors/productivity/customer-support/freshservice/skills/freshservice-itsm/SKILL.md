---
name: freshservice-itsm
description: "How to use the freshservice connector: find, read, create and update incidents and service requests (replies, private or public notes, status, priority, agent, group, category, tags, custom fields), find and request service catalog items, find assets, requesters and agents, changes and problems, search solution articles, and read the ids behind agents, groups, statuses and fields, with worked request/response examples for findTickets, getTicket, createTicket, updateTicket, findCatalogItems, requestCatalogItem, findAssets, findPeople, findChanges, searchSolutions and getAccount. Use before working Freshservice tickets, service requests, assets, changes or the knowledge base through mesher, or when chaining its results in a workflow."
---

# Freshservice

| You want | Call | Read from the answer |
|---|---|---|
| My new and open tickets | `findTickets` with `view: "new_and_my_open"` | `tickets[]`, `nextPage` |
| Open work of a team | `findTickets` with `status: ["open", "pending"]`, `group` (id or name) | `tickets[]`, `total` |
| Unassigned or urgent tickets | `findTickets` with `agent: "none"` or `priority: "urgent"` (plus `status`) | `tickets[]` |
| Tickets by tag, dates or a custom field | `findTickets` with `tags`, `createdSince`, `dueBefore`, or `query` (`office_location:'Berlin'`) | `tickets[]` |
| An employee's tickets | `findTickets` with `requester` (email or id) | `tickets[]` |
| Service requests only | `findTickets` with `type: "serviceRequest"` (or `view`) | `tickets[]` |
| A ticket and its conversation | `getTicket` | `description`, `requester`, `conversations[]` (`kind`, `incoming`, `private`), `requestedItems[]` |
| To report an incident for someone | `createTicket` with `email` (or `requesterId`, or `phone` + `name`), `subject`, `description` | `id`, `url` |
| To answer the requester | `updateTicket` with `reply` (and `status: "pending"` or `"resolved"`) | `ticket.status`, `reply` |
| A note only agents see | `updateTicket` with `note` (`notePublic: true` lets the requester see it) | `note.private` |
| To assign, re-prioritize, recategorize or retag | `updateTicket` with `agent`, `group`, `priority`, `category`, `addTags`/`removeTags`, `customFields` | `ticket` |
| What can be requested | `findCatalogItems` with `term` or `category`; with `id` for the request form | `items[]` (`displayId`, `fields[]`) |
| To request a laptop, software or access | `requestCatalogItem` with `item` (display id or name), `customFields`, `requestedFor` | `id`, `approvalStatus`, `url` |
| Someone's devices, or an asset by serial or tag | `findAssets` with `user` (email or id), `serialNumber`, `assetTag` or `name`; `id` for details | `assets[]` (`typeFields` with `id`) |
| An employee or an agent | `findPeople` with `email`, `name`, `phone` or `query` (`kind` to pick one) | `people[]` (`kind`) |
| Changes coming up or awaiting approval | `findChanges` with `status`, `risk`, `changeType`, `view` or `query` | `records[]` (`plannedStartDate`) |
| Problems and known errors | `findChanges` with `kind: "problem"` (or `id`) | `records[]` (`knownError`) |
| An article to send a requester | `searchSolutions` with `term` (or `id` to read one) | `articles[]` (`text`, `url`) |
| Agent, group, department, status or field ids | `getAccount` | `me`, `agents[]`, `groups[]`, `statuses[]`, `categories[]`, `customFields[]`, `workspaces[]` |

- **Sign-in.** mesher sends HTTP Basic `<API key>:X`: calls act as the agent whose key it is,
  with their role's permissions. Freshservice answers a wrong key with the same 403
  `access_denied` as a role that may not do something: when every call says so, copy the key
  again from the profile settings (Your API Key) and log in again. Every call counts against
  the plan's per-minute API limit (a 429 says how long to wait); `getTicket` costs a little
  more, as it embeds the requester, stats and tags.
- **Codes as names.** Ticket statuses are `open`, `pending`, `resolved`, `closed`; accounts add
  custom statuses (6 and up), which answers show as their number in text (`"6"`) and inputs
  take as a number: `getAccount` `statuses` names them. Priorities are `low`, `medium`,
  `high`, `urgent`; urgency and impact `low`, `medium`, `high`. Filters take one code or a
  list (`["open", "pending"]` matches either).
- **Two ways to find tickets.** Field filters (`status`, `priority`, `urgency`, `impact`,
  `agent`, `group`, `requester`, `tags`, `createdSince`, `updatedSince`, `dueBefore`, `query`)
  run Freshservice's ticket filter: 30 tickets a page, `total` is the full count, changes take
  a few minutes to be indexed. Dates are days: `2026-12-01`, `today`, `yesterday`,
  `7daysAgo`. `query` adds conditions in Freshservice's syntax (`field:value`, `field:'text'`,
  `:>` at least, `:<` at most, `AND`, `OR`, parentheses; custom fields by name). There is no
  word search over tickets: find an employee's tickets by `requester`, or filter by fields.
  `type` and `view` read the ticket list instead (with `limit` up to 100 and `updatedSince`),
  which cannot be filtered by the fields above and covers the past 30 days unless
  `updatedSince` says otherwise. Accounts with workspaces (IT, HR, Facilities...) answer the
  primary workspace unless `workspace` names another (0: all).
- **People.** Tickets give `requesterId`, `agentId`, `groupId` and `departmentId`:
  `getAccount` names the agents, groups and departments, `findPeople` the requesters. `agent`
  inputs take an id, an email, a name or `none`; `group` an id, a name or `none`; a name that
  matches several answers their ids to choose from.
- **Updates.** `updateTicket` first changes the fields (one `PUT`), then sends the `reply`
  (emailed to the requester), then adds the `note` (private unless `notePublic`). Confirm a
  reply's text with the user before sending it. If a later step is refused, the error says
  what was already done: do not send that again. `tags` replaces the list;
  `addTags`/`removeTags` read the ticket first and keep the rest. Text with line breaks is
  sent as HTML with `<br>`; HTML is sent as it is. Resolving or closing can be refused when a
  field is `requiredForClosure` (`getAccount` lists them): set it in the same call.
- **Service requests.** `createTicket` makes incidents; service requests come from the
  catalog. Read the item with `findCatalogItems` `id` first: `fields[]` names what
  `customFields` takes and which are `required`. `requestCatalogItem` with no `email` requests
  as the API key's agent; `requestedFor` is the person it is for. `getTicket` on the request
  shows each requested item's `stage` (requested, delivered, fulfilled...) and the
  `approvalStatusName`.
- **Assets.** `findAssets` searches one of `name`, `serialNumber` or `assetTag` and filters
  by the rest (filters: 30 a page, up to 40 pages); `id` (the display id) adds `typeFields`,
  the asset type's own fields (state, serial number, vendor, cost, warranty), named with the
  type's id as suffix (`asset_state_611`). Accounts that signed up after March 31, 2026 use
  Freshservice's new IT Asset Management API, which this connector does not read yet.
- **Changes and problems.** `findChanges` filters changes by field (or reads a `view`, not
  both); Freshservice lists problems without filters (each shows its status and
  `knownError`). `id` reads one with its description and custom fields.
- **Solutions.** `searchSolutions` finds published articles the agent may see: send their
  `url` (the self-service portal).
- **Errors** quote Freshservice: `Freshservice answered 400: Validation failed: email: It
  should be a valid email address (invalid_value)`. A 404 with nothing else means the id does
  not exist, or the subdomain input is wrong.

## findTickets

Finds incidents and service requests by status, priority, urgency, impact, agent, group, requester, tags, dates or a Freshservice filter query, or lists a type's or a view's tickets.

Request:

```json
{
  "status": [
    "open",
    "pending"
  ],
  "group": "Network"
}
```

Response:

```json
{
  "total": 2,
  "tickets": [
    {
      "id": 4812,
      "subject": "VPN drops every few minutes from home",
      "type": "Incident",
      "status": "open",
      "priority": "high",
      "urgency": "medium",
      "impact": "medium",
      "source": "portal",
      "requesterId": 14000000301,
      "requestedForId": 14000000301,
      "agentId": 14000000101,
      "groupId": 14000000201,
      "departmentId": 14000000401,
      "category": "Network",
      "subCategory": "VPN",
      "itemCategory": null,
      "workspaceId": 2,
      "createdAt": "2026-12-19T09:12:44Z",
      "updatedAt": "2026-12-19T15:03:10Z",
      "dueBy": "2026-12-21T17:00:00Z",
      "url": "https://acme.freshservice.com/helpdesk/tickets/4812"
    },
    {
      "id": 4809,
      "subject": "Outlook keeps asking for my password",
      "type": "Incident",
      "status": "pending",
      "priority": "medium",
      "urgency": "low",
      "impact": "low",
      "source": "email",
      "requesterId": 14000000302,
      "requestedForId": 14000000302,
      "agentId": null,
      "groupId": 14000000201,
      "departmentId": null,
      "category": "Software",
      "subCategory": "Email",
      "itemCategory": null,
      "workspaceId": 2,
      "createdAt": "2026-12-18T11:40:02Z",
      "updatedAt": "2026-12-19T08:15:30Z",
      "dueBy": "2026-12-22T11:40:02Z",
      "url": "https://acme.freshservice.com/helpdesk/tickets/4809"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "requester": "maya.patel@brightlane.io",
  "createdSince": "30daysAgo"
}
```

Response:

```json
{
  "total": 1,
  "tickets": [
    {
      "id": 4812,
      "subject": "VPN drops every few minutes from home",
      "type": "Incident",
      "status": "open",
      "priority": "high",
      "urgency": "medium",
      "impact": "medium",
      "source": "portal",
      "requesterId": 14000000301,
      "requestedForId": 14000000301,
      "agentId": 14000000101,
      "groupId": 14000000201,
      "departmentId": 14000000401,
      "category": "Network",
      "subCategory": "VPN",
      "itemCategory": null,
      "workspaceId": 2,
      "createdAt": "2026-12-19T09:12:44Z",
      "updatedAt": "2026-12-19T15:03:10Z",
      "dueBy": "2026-12-21T17:00:00Z",
      "url": "https://acme.freshservice.com/helpdesk/tickets/4812"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "view": "new_and_my_open",
  "type": "serviceRequest",
  "limit": 10
}
```

Response:

```json
{
  "total": null,
  "tickets": [
    {
      "id": 4815,
      "subject": "Request for Maya Patel: MacBook Pro 14",
      "type": "Service Request",
      "status": "open",
      "priority": "medium",
      "urgency": "low",
      "impact": "low",
      "source": "portal",
      "requesterId": 14000000301,
      "requestedForId": 14000000301,
      "agentId": null,
      "groupId": 14000000202,
      "departmentId": 14000000401,
      "category": null,
      "subCategory": null,
      "itemCategory": null,
      "workspaceId": 2,
      "createdAt": "2026-12-19T10:02:11Z",
      "updatedAt": "2026-12-19T10:02:11Z",
      "dueBy": "2026-12-24T10:02:11Z",
      "url": "https://acme.freshservice.com/helpdesk/tickets/4815"
    }
  ],
  "nextPage": 2
}
```

## getTicket

Reads a ticket with its description, requester, due dates, response times, custom fields, whole conversation (replies and notes) and, for a service request, the requested items and their stage.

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
  "subject": "VPN drops every few minutes from home",
  "type": "Incident",
  "status": "open",
  "priority": "high",
  "urgency": "medium",
  "impact": "medium",
  "source": "portal",
  "requesterId": 14000000301,
  "requestedForId": 14000000301,
  "agentId": 14000000101,
  "groupId": 14000000201,
  "departmentId": 14000000401,
  "category": "Network",
  "subCategory": "VPN",
  "itemCategory": null,
  "workspaceId": 2,
  "tags": [
    "vpn",
    "remote"
  ],
  "createdAt": "2026-12-19T09:12:44Z",
  "updatedAt": "2026-12-19T15:03:10Z",
  "dueBy": "2026-12-21T17:00:00Z",
  "url": "https://acme.freshservice.com/helpdesk/tickets/4812",
  "requester": {
    "id": 14000000301,
    "name": "Maya Patel",
    "email": "maya.patel@brightlane.io",
    "phone": null,
    "mobile": "+49 151 5550 187"
  },
  "description": "Since this morning the VPN disconnects every 5 minutes.\nI am on Wi-Fi at home.",
  "ccEmails": [],
  "frDueBy": "2026-12-20T13:00:00Z",
  "isEscalated": false,
  "approvalStatusName": null,
  "resolutionNotes": null,
  "stats": {
    "firstRespondedAt": "2026-12-19T10:01:12Z",
    "resolvedAt": null,
    "closedAt": null
  },
  "customFields": {
    "office_location": "Berlin",
    "laptop_model": null
  },
  "attachments": [],
  "conversations": [
    {
      "id": 14000050001,
      "kind": "email",
      "incoming": false,
      "private": false,
      "from": "helpdesk@acme.freshservice.com",
      "to": [
        "maya.patel@brightlane.io"
      ],
      "cc": [],
      "userId": 14000000101,
      "body": "Could you send a screenshot of the VPN client when it drops?",
      "createdAt": "2026-12-19T10:01:12Z",
      "attachments": []
    },
    {
      "id": 14000050002,
      "kind": "email",
      "incoming": true,
      "private": false,
      "from": "maya.patel@brightlane.io",
      "to": [
        "helpdesk@acme.freshservice.com"
      ],
      "cc": [],
      "userId": 14000000301,
      "body": "Here it is.",
      "createdAt": "2026-12-19T11:20:40Z",
      "attachments": [
        {
          "name": "vpn-error.png",
          "contentType": "image/png",
          "size": 115399,
          "url": "https://acme.attachments.freshservice.com/data/helpdesk/attachments/production/14000060001/original/vpn-error.png"
        }
      ]
    },
    {
      "id": 14000050003,
      "kind": "note",
      "incoming": false,
      "private": true,
      "from": null,
      "to": [],
      "cc": [],
      "userId": 14000000101,
      "body": "Same symptom as INC-4790: the split-tunnel profile. Pushing the new profile.",
      "createdAt": "2026-12-19T14:55:03Z",
      "attachments": []
    }
  ],
  "moreConversations": false
}
```

Request:

```json
{
  "id": 4815,
  "conversations": false
}
```

Response:

```json
{
  "id": 4815,
  "subject": "Request for Maya Patel: MacBook Pro 14",
  "type": "Service Request",
  "status": "open",
  "priority": "medium",
  "urgency": "low",
  "impact": "low",
  "source": "portal",
  "requesterId": 14000000301,
  "requestedForId": 14000000301,
  "agentId": null,
  "groupId": 14000000202,
  "departmentId": 14000000401,
  "category": null,
  "subCategory": null,
  "itemCategory": null,
  "workspaceId": 2,
  "tags": [],
  "createdAt": "2026-12-19T10:02:11Z",
  "updatedAt": "2026-12-19T10:02:11Z",
  "dueBy": "2026-12-24T10:02:11Z",
  "url": "https://acme.freshservice.com/helpdesk/tickets/4815",
  "requester": {
    "id": 14000000301,
    "name": "Maya Patel",
    "email": "maya.patel@brightlane.io",
    "phone": null,
    "mobile": "+49 151 5550 187"
  },
  "description": "",
  "ccEmails": [],
  "frDueBy": "2026-12-20T13:00:00Z",
  "isEscalated": false,
  "approvalStatusName": "Not Requested",
  "resolutionNotes": null,
  "stats": {
    "firstRespondedAt": null,
    "resolvedAt": null,
    "closedAt": null
  },
  "customFields": {
    "office_location": null,
    "laptop_model": null
  },
  "attachments": [],
  "requestedItems": [
    {
      "id": 14000065001,
      "serviceItemId": 12,
      "stage": "requested",
      "quantity": 1,
      "costPerRequest": 2499,
      "deliveryTime": 72,
      "remarks": null,
      "isParent": true,
      "customFields": {
        "keyboard_layout": "German",
        "business_reason": "Replacing a 2019 laptop"
      }
    }
  ]
}
```

## createTicket

Creates an incident for a requester named by email, id or phone, with its status, priority, urgency, impact, agent, group, department, category, tags and custom fields.

Request:

```json
{
  "subject": "Laptop will not power on",
  "description": "Pressed the power button for 30 seconds: nothing.\nCharger LED is on.",
  "email": "omar.haddad@brightlane.io",
  "priority": "high",
  "urgency": "high",
  "impact": "medium",
  "group": 14000000202,
  "category": "Hardware",
  "subCategory": "Computer",
  "tags": [
    "hardware"
  ],
  "customFields": {
    "office_location": "Lisbon"
  }
}
```

Response:

```json
{
  "id": 4821,
  "subject": "Laptop will not power on",
  "type": "Incident",
  "status": "open",
  "priority": "high",
  "urgency": "high",
  "impact": "medium",
  "source": "portal",
  "requesterId": 14000000302,
  "requestedForId": 14000000302,
  "agentId": null,
  "groupId": 14000000202,
  "departmentId": null,
  "category": "Hardware",
  "subCategory": "Computer",
  "itemCategory": null,
  "workspaceId": 2,
  "tags": [
    "hardware"
  ],
  "createdAt": "2026-12-20T08:30:00Z",
  "updatedAt": "2026-12-20T08:30:00Z",
  "dueBy": "2026-12-20T16:30:00Z",
  "url": "https://acme.freshservice.com/helpdesk/tickets/4821"
}
```

Request:

```json
{
  "subject": "Badge reader at door 3 is offline",
  "description": "Badge reader at door 3 is offline since 7:00.",
  "requesterId": 14000000301,
  "agent": "sam.lee@acme.com"
}
```

Response:

```json
{
  "id": 4822,
  "subject": "Badge reader at door 3 is offline",
  "type": "Incident",
  "status": "open",
  "priority": "low",
  "urgency": null,
  "impact": null,
  "source": "portal",
  "requesterId": 14000000301,
  "requestedForId": 14000000301,
  "agentId": 14000000101,
  "groupId": null,
  "departmentId": 14000000401,
  "category": null,
  "subCategory": null,
  "itemCategory": null,
  "workspaceId": 2,
  "createdAt": "2026-12-20T08:41:00Z",
  "updatedAt": "2026-12-20T08:41:00Z",
  "dueBy": "2026-12-23T08:41:00Z",
  "url": "https://acme.freshservice.com/helpdesk/tickets/4822"
}
```

## updateTicket

Changes a ticket's status, priority, urgency, impact, agent, group, department, category, subject, tags or custom fields, and sends a reply to the requester and/or adds a note, in one call.

Request:

```json
{
  "id": 4812,
  "status": "resolved",
  "reply": "The new VPN profile is pushed: please restart the client.\nReopen this ticket if it drops again."
}
```

Response:

```json
{
  "ticket": {
    "id": 4812,
    "subject": "VPN drops every few minutes from home",
    "type": "Incident",
    "status": "resolved",
    "priority": "high",
    "urgency": "medium",
    "impact": "medium",
    "source": "portal",
    "requesterId": 14000000301,
    "requestedForId": 14000000301,
    "agentId": 14000000101,
    "groupId": 14000000201,
    "departmentId": 14000000401,
    "category": "Network",
    "subCategory": "VPN",
    "itemCategory": null,
    "workspaceId": 2,
    "createdAt": "2026-12-19T09:12:44Z",
    "updatedAt": "2026-12-20T09:05:00Z",
    "dueBy": "2026-12-21T17:00:00Z",
    "url": "https://acme.freshservice.com/helpdesk/tickets/4812"
  },
  "reply": {
    "id": 14000050010,
    "kind": "email",
    "incoming": null,
    "private": null,
    "from": "helpdesk@acme.freshservice.com",
    "to": [
      "maya.patel@brightlane.io"
    ],
    "cc": [],
    "userId": 14000000102,
    "body": "The new VPN profile is pushed: please restart the client.\nReopen this ticket if it drops again.",
    "createdAt": "2026-12-20T09:05:02Z",
    "attachments": []
  },
  "note": null
}
```

Request:

```json
{
  "id": 4812,
  "agent": "Sam Lee",
  "addTags": [
    "known-issue"
  ],
  "note": "Linked to problem 9 (recurring VPN disconnects)."
}
```

Response:

```json
{
  "ticket": {
    "id": 4812,
    "subject": "VPN drops every few minutes from home",
    "type": "Incident",
    "status": "open",
    "priority": "high",
    "urgency": "medium",
    "impact": "medium",
    "source": "portal",
    "requesterId": 14000000301,
    "requestedForId": 14000000301,
    "agentId": 14000000101,
    "groupId": 14000000201,
    "departmentId": 14000000401,
    "category": "Network",
    "subCategory": "VPN",
    "itemCategory": null,
    "workspaceId": 2,
    "tags": [
      "vpn",
      "remote",
      "known-issue"
    ],
    "createdAt": "2026-12-19T09:12:44Z",
    "updatedAt": "2026-12-20T09:10:00Z",
    "dueBy": "2026-12-21T17:00:00Z",
    "url": "https://acme.freshservice.com/helpdesk/tickets/4812"
  },
  "reply": null,
  "note": {
    "id": 14000050011,
    "kind": "note",
    "incoming": false,
    "private": true,
    "from": null,
    "to": [],
    "cc": null,
    "userId": 14000000102,
    "body": "Linked to problem 9 (recurring VPN disconnects).",
    "createdAt": "2026-12-20T09:10:03Z",
    "attachments": []
  }
}
```

## findCatalogItems

Finds service catalog items by words or category, lists them, or reads one with the fields its request form asks for.

Request:

```json
{
  "term": "laptop"
}
```

Response:

```json
{
  "items": [
    {
      "displayId": 12,
      "name": "MacBook Pro 14",
      "shortDescription": "M4 Pro, 24 GB, 1 TB, for engineering and finance",
      "categoryId": 14000080001,
      "cost": "2499.00",
      "deliveryTimeHours": 72,
      "allowQuantity": true,
      "workspaceId": 2,
      "published": true
    },
    {
      "displayId": 13,
      "name": "Dell Latitude 7450",
      "shortDescription": "Standard Windows laptop",
      "categoryId": 14000080001,
      "cost": "1399.00",
      "deliveryTimeHours": 48,
      "allowQuantity": true,
      "workspaceId": 2,
      "published": true
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "id": 12
}
```

Response:

```json
{
  "items": [
    {
      "displayId": 12,
      "name": "MacBook Pro 14",
      "shortDescription": "M4 Pro, 24 GB, 1 TB, for engineering and finance",
      "categoryId": 14000080001,
      "cost": "2499.00",
      "deliveryTimeHours": 72,
      "allowQuantity": true,
      "workspaceId": 2,
      "published": true,
      "description": "Apple MacBook Pro 14-inch.\nShipped to your office within 3 days.",
      "allowAttachments": false,
      "isBundle": false,
      "fields": [
        {
          "name": "keyboard_layout",
          "label": "Keyboard layout",
          "type": "custom_dropdown",
          "required": true,
          "choices": [
            "US",
            "German",
            "UK"
          ]
        },
        {
          "name": "business_reason",
          "label": "Business reason",
          "type": "custom_paragraph",
          "required": false,
          "choices": []
        }
      ],
      "childItems": []
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "category": "Hardware",
  "limit": 2
}
```

Response:

```json
{
  "items": [
    {
      "displayId": 12,
      "name": "MacBook Pro 14",
      "shortDescription": "M4 Pro, 24 GB, 1 TB, for engineering and finance",
      "categoryId": 14000080001,
      "cost": "2499.00",
      "deliveryTimeHours": 72,
      "allowQuantity": true,
      "workspaceId": 2,
      "published": true
    },
    {
      "displayId": 13,
      "name": "Dell Latitude 7450",
      "shortDescription": "Standard Windows laptop",
      "categoryId": 14000080001,
      "cost": "1399.00",
      "deliveryTimeHours": 48,
      "allowQuantity": true,
      "workspaceId": 2,
      "published": true
    }
  ],
  "nextPage": 2
}
```

## requestCatalogItem

Places a service request for a catalog item (by display id or name) for the API key's agent, a requester, or someone else, with the item's form fields and quantity.

Request:

```json
{
  "item": "MacBook Pro 14",
  "email": "omar.haddad@brightlane.io",
  "requestedFor": "maya.patel@brightlane.io",
  "customFields": {
    "keyboard_layout": "German",
    "business_reason": "Replacing a 2019 laptop"
  }
}
```

Response:

```json
{
  "id": 4823,
  "subject": "Request for Maya Patel: MacBook Pro 14",
  "type": "Service Request",
  "status": "open",
  "priority": "medium",
  "urgency": "low",
  "impact": "low",
  "source": "portal",
  "requesterId": 14000000302,
  "requestedForId": 14000000301,
  "agentId": null,
  "groupId": 14000000202,
  "departmentId": 14000000401,
  "category": null,
  "subCategory": null,
  "itemCategory": null,
  "workspaceId": 2,
  "createdAt": "2026-12-20T09:20:00Z",
  "updatedAt": "2026-12-20T09:20:00Z",
  "dueBy": "2026-12-23T09:20:00Z",
  "url": "https://acme.freshservice.com/helpdesk/tickets/4823",
  "approvalStatus": "Requested",
  "item": {
    "displayId": 12,
    "name": "MacBook Pro 14"
  }
}
```

Request:

```json
{
  "item": 13,
  "quantity": 2
}
```

Response:

```json
{
  "id": 4824,
  "subject": "Request for Priya Nair: Dell Latitude 7450",
  "type": "Service Request",
  "status": "open",
  "priority": "medium",
  "urgency": "low",
  "impact": "low",
  "source": "portal",
  "requesterId": 14000000102,
  "requestedForId": 14000000102,
  "agentId": null,
  "groupId": 14000000202,
  "departmentId": 14000000401,
  "category": null,
  "subCategory": null,
  "itemCategory": null,
  "workspaceId": 2,
  "createdAt": "2026-12-20T09:25:00Z",
  "updatedAt": "2026-12-20T09:25:00Z",
  "dueBy": "2026-12-22T09:25:00Z",
  "url": "https://acme.freshservice.com/helpdesk/tickets/4824",
  "approvalStatus": "Not Requested",
  "item": {
    "displayId": 13,
    "name": null
  }
}
```

## findAssets

Finds assets by name, serial number or asset tag, filters them by type, state, user, department, location or a Freshservice filter query, lists them, or reads one with its type's fields.

Request:

```json
{
  "user": "maya.patel@brightlane.io"
}
```

Response:

```json
{
  "assets": [
    {
      "displayId": 311,
      "id": 14000090311,
      "name": "MacBook Pro - Maya Patel",
      "assetTag": "ASSET-311",
      "assetTypeId": 14000000611,
      "impact": "medium",
      "usageType": "permanent",
      "userId": 14000000301,
      "agentId": 14000000102,
      "groupId": 14000000202,
      "departmentId": 14000000401,
      "locationId": 14000000501,
      "assignedOn": "2025-05-20T09:00:00Z",
      "description": "Issued 2025-05",
      "workspaceId": 2,
      "createdAt": "2025-05-19T16:00:00Z",
      "updatedAt": "2026-11-03T10:12:00Z"
    },
    {
      "displayId": 342,
      "id": 14000090342,
      "name": "Dell U2723QE - Maya Patel",
      "assetTag": "ASSET-342",
      "assetTypeId": 14000000612,
      "impact": "low",
      "usageType": "permanent",
      "userId": 14000000301,
      "agentId": 14000000102,
      "groupId": 14000000202,
      "departmentId": 14000000401,
      "locationId": 14000000501,
      "assignedOn": "2025-05-20T09:05:00Z",
      "description": null,
      "workspaceId": 2,
      "createdAt": "2025-05-19T16:05:00Z",
      "updatedAt": "2025-05-20T09:05:00Z"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "serialNumber": "C02XK1Q4MD6T"
}
```

Response:

```json
{
  "assets": [
    {
      "displayId": 311,
      "id": 14000090311,
      "name": "MacBook Pro - Maya Patel",
      "assetTag": "ASSET-311",
      "assetTypeId": 14000000611,
      "impact": "medium",
      "usageType": "permanent",
      "userId": 14000000301,
      "agentId": 14000000102,
      "groupId": 14000000202,
      "departmentId": 14000000401,
      "locationId": 14000000501,
      "assignedOn": "2025-05-20T09:00:00Z",
      "description": "Issued 2025-05",
      "workspaceId": 2,
      "createdAt": "2025-05-19T16:00:00Z",
      "updatedAt": "2026-11-03T10:12:00Z"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "id": 311
}
```

Response:

```json
{
  "assets": [
    {
      "displayId": 311,
      "id": 14000090311,
      "name": "MacBook Pro - Maya Patel",
      "assetTag": "ASSET-311",
      "assetTypeId": 14000000611,
      "impact": "medium",
      "usageType": "permanent",
      "userId": 14000000301,
      "agentId": 14000000102,
      "groupId": 14000000202,
      "departmentId": 14000000401,
      "locationId": 14000000501,
      "assignedOn": "2025-05-20T09:00:00Z",
      "description": "Issued 2025-05",
      "workspaceId": 2,
      "createdAt": "2025-05-19T16:00:00Z",
      "updatedAt": "2026-11-03T10:12:00Z",
      "typeFields": {
        "product_611": 14000000701,
        "vendor_611": 14000000801,
        "cost_611": 2499,
        "warranty_611": 36,
        "acquisition_date_611": "2025-05-19T00:00:00Z",
        "warranty_expiry_date_611": "2028-05-19T00:00:00Z",
        "asset_state_611": "In Use",
        "serial_number_611": "C02XK1Q4MD6T",
        "last_audit_date_611": null
      }
    }
  ],
  "nextPage": null
}
```

## findPeople

Finds requesters (employees) and agents by email, name, phone, department or a Freshservice filter query, lists them, or reads one by id.

Request:

```json
{
  "name": "maya"
}
```

Response:

```json
{
  "people": [
    {
      "id": 14000000301,
      "kind": "requester",
      "name": "Maya Patel",
      "email": "maya.patel@brightlane.io",
      "otherEmails": [],
      "jobTitle": "Financial Analyst",
      "workPhone": null,
      "mobilePhone": "+49 151 5550 187",
      "departmentIds": [
        14000000401
      ],
      "locationId": 14000000501,
      "reportingManagerId": null,
      "active": true,
      "timeZone": "Berlin",
      "language": "en",
      "createdAt": "2025-05-14T09:00:00Z",
      "updatedAt": "2026-10-01T12:00:00Z",
      "customFields": {
        "employee_id": "E-1042"
      }
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "email": "sam.lee@acme.com",
  "kind": "agent"
}
```

Response:

```json
{
  "people": [
    {
      "id": 14000000101,
      "kind": "agent",
      "name": "Sam Lee",
      "email": "sam.lee@acme.com",
      "otherEmails": [],
      "jobTitle": "Network Engineer",
      "workPhone": "+49 30 5550 101",
      "mobilePhone": null,
      "departmentIds": [],
      "locationId": null,
      "reportingManagerId": null,
      "active": true,
      "timeZone": "Berlin",
      "language": "en",
      "occasional": false,
      "groupIds": [
        14000000201
      ],
      "createdAt": "2025-03-02T08:00:00Z",
      "updatedAt": "2026-11-02T10:00:00Z",
      "customFields": {}
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "id": 14000000302
}
```

Response:

```json
{
  "people": [
    {
      "id": 14000000302,
      "kind": "requester",
      "name": "Omar Haddad",
      "email": "omar.haddad@brightlane.io",
      "otherEmails": [],
      "jobTitle": "Account Manager",
      "workPhone": "+351 21 555 0144",
      "mobilePhone": null,
      "departmentIds": [],
      "locationId": 14000000502,
      "reportingManagerId": null,
      "active": true,
      "timeZone": "Lisbon",
      "language": "en",
      "createdAt": "2025-05-14T09:00:00Z",
      "updatedAt": "2026-10-01T12:00:00Z",
      "customFields": {
        "employee_id": "E-1107"
      }
    }
  ],
  "nextPage": null
}
```

## findChanges

Finds changes by status, priority, impact, risk, type, agent, group, requester, a view or a Freshservice filter query, lists problems, or reads a change or a problem by id.

Request:

```json
{
  "status": [
    "planning",
    "awaiting_approval"
  ],
  "risk": [
    "high",
    "very_high"
  ]
}
```

Response:

```json
{
  "records": [
    {
      "id": 61,
      "kind": "change",
      "subject": "Upgrade the VPN concentrator firmware",
      "status": "planning",
      "priority": "medium",
      "impact": "medium",
      "risk": "very_high",
      "changeType": "standard",
      "plannedStartDate": "2027-01-05T21:00:00Z",
      "plannedEndDate": "2027-01-05T23:00:00Z",
      "agentId": 14000000101,
      "groupId": 14000000201,
      "requesterId": 14000000101,
      "departmentId": null,
      "category": "Network",
      "subCategory": "VPN",
      "itemCategory": null,
      "workspaceId": 2,
      "createdAt": "2026-12-17T08:30:00Z",
      "updatedAt": "2026-12-19T09:10:00Z",
      "url": "https://acme.freshservice.com/itil/changes/61"
    },
    {
      "id": 57,
      "kind": "change",
      "subject": "Replace Berlin core firewalls",
      "status": "awaiting_approval",
      "priority": "high",
      "impact": "high",
      "risk": "high",
      "changeType": "major",
      "plannedStartDate": "2026-12-28T22:00:00Z",
      "plannedEndDate": "2026-12-29T02:00:00Z",
      "agentId": 14000000101,
      "groupId": 14000000201,
      "requesterId": 14000000101,
      "departmentId": null,
      "category": "Network",
      "subCategory": "Firewall",
      "itemCategory": null,
      "workspaceId": 2,
      "createdAt": "2026-12-10T09:00:00Z",
      "updatedAt": "2026-12-18T16:20:00Z",
      "url": "https://acme.freshservice.com/itil/changes/57"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "kind": "problem"
}
```

Response:

```json
{
  "records": [
    {
      "id": 9,
      "kind": "problem",
      "subject": "Recurring VPN disconnects",
      "status": "open",
      "priority": "high",
      "impact": "medium",
      "knownError": true,
      "dueBy": "2026-12-23T17:00:00Z",
      "agentId": 14000000101,
      "groupId": 14000000201,
      "requesterId": 14000000101,
      "departmentId": null,
      "category": "Network",
      "subCategory": "VPN",
      "itemCategory": null,
      "workspaceId": 2,
      "createdAt": "2026-12-19T15:10:00Z",
      "updatedAt": "2026-12-19T15:10:00Z",
      "url": "https://acme.freshservice.com/itil/problems/9"
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "id": 57
}
```

Response:

```json
{
  "records": [
    {
      "id": 57,
      "kind": "change",
      "subject": "Replace Berlin core firewalls",
      "status": "awaiting_approval",
      "priority": "high",
      "impact": "high",
      "risk": "high",
      "changeType": "major",
      "plannedStartDate": "2026-12-28T22:00:00Z",
      "plannedEndDate": "2026-12-29T02:00:00Z",
      "agentId": 14000000101,
      "groupId": 14000000201,
      "requesterId": 14000000101,
      "departmentId": null,
      "category": "Network",
      "subCategory": "Firewall",
      "itemCategory": null,
      "workspaceId": 2,
      "createdAt": "2026-12-10T09:00:00Z",
      "updatedAt": "2026-12-18T16:20:00Z",
      "url": "https://acme.freshservice.com/itil/changes/57",
      "description": "Replace the core firewall pair in Berlin with the new model.",
      "customFields": {
        "rollback_plan": "Swap the old pair back in",
        "cab_date": "2026-12-22"
      }
    }
  ],
  "nextPage": null
}
```

## searchSolutions

Finds published knowledge base (solution) articles by words, or reads one by id, as plain text with their folder, category and portal link to send.

Request:

```json
{
  "term": "vpn drops"
}
```

Response:

```json
{
  "total": 1,
  "articles": [
    {
      "id": 14000003001,
      "title": "Fix VPN drops on home Wi-Fi",
      "text": "1. Open the VPN client. 2. Choose Settings > Profiles and pick Home (full tunnel).",
      "status": "published",
      "folderId": 14000004001,
      "folderName": null,
      "categoryId": 14000005001,
      "categoryName": null,
      "tags": null,
      "keywords": [
        "vpn",
        "wifi"
      ],
      "views": 830,
      "thumbsUp": 41,
      "thumbsDown": 2,
      "updatedAt": "2026-11-20T14:30:00Z",
      "url": "https://acme.freshservice.com/support/solutions/articles/14000003001"
    }
  ]
}
```

Request:

```json
{
  "id": 14000003001
}
```

Response:

```json
{
  "total": 1,
  "articles": [
    {
      "id": 14000003001,
      "title": "Fix VPN drops on home Wi-Fi",
      "text": "1. Open the VPN client. 2. Choose Settings > Profiles and pick Home (full tunnel).",
      "status": "published",
      "folderId": 14000004001,
      "folderName": "Remote work",
      "categoryId": 14000005001,
      "categoryName": "Network",
      "tags": [
        "vpn"
      ],
      "keywords": [
        "vpn",
        "wifi"
      ],
      "views": 830,
      "thumbsUp": 41,
      "thumbsDown": 2,
      "updatedAt": "2026-11-20T14:30:00Z",
      "url": "https://acme.freshservice.com/support/solutions/articles/14000003001"
    }
  ]
}
```

## getAccount

Reads who the API key signs in as, the agents, groups, departments, ticket statuses (custom ones too), sources, categories and custom fields that other tools take, and the workspaces.

Request:

```json
{}
```

Response:

```json
{
  "me": {
    "id": 14000000102,
    "name": "Priya Nair"
  },
  "agents": [
    {
      "id": 14000000101,
      "name": "Sam Lee",
      "active": true
    },
    {
      "id": 14000000102,
      "name": "Priya Nair",
      "active": true
    },
    {
      "id": 14000000103,
      "name": "Jon Weber",
      "active": false
    }
  ],
  "groups": [
    {
      "id": 14000000201,
      "name": "Network Team"
    },
    {
      "id": 14000000202,
      "name": "Service Desk"
    }
  ],
  "departments": [
    {
      "id": 14000000401,
      "name": "Finance"
    },
    {
      "id": 14000000402,
      "name": "Engineering"
    }
  ],
  "statuses": [
    {
      "id": 2,
      "name": "Open",
      "customerName": "Being Processed"
    },
    {
      "id": 3,
      "name": "Pending",
      "customerName": "Awaiting your Reply"
    },
    {
      "id": 4,
      "name": "Resolved",
      "customerName": "This ticket has been Resolved"
    },
    {
      "id": 5,
      "name": "Closed",
      "customerName": "This ticket has been Closed"
    },
    {
      "id": 6,
      "name": "Waiting on Vendor",
      "customerName": "Being Processed"
    }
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
      "id": 4,
      "name": "Chat"
    }
  ],
  "categories": [
    "Hardware",
    "Hardware > Computer",
    "Hardware > Computer > Mac",
    "Hardware > Computer > PC",
    "Network",
    "Network > VPN"
  ],
  "customFields": [
    {
      "name": "office_location",
      "label": "Office location",
      "type": "custom_dropdown",
      "required": false,
      "requiredForClosure": true,
      "choices": [
        "Berlin",
        "Lisbon"
      ]
    },
    {
      "name": "laptop_model",
      "label": "Laptop model",
      "type": "custom_text",
      "required": false,
      "requiredForClosure": false,
      "choices": []
    }
  ],
  "workspaces": [
    {
      "id": 2,
      "name": "IT",
      "primary": true,
      "state": "active"
    },
    {
      "id": 3,
      "name": "HR",
      "primary": false,
      "state": "active"
    }
  ]
}
```
