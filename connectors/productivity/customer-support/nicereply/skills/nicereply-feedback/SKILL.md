---
name: nicereply-feedback
description: "How to use the nicereply connector: find CSAT, NPS and CES survey responses (by survey, agent, group, time, score, sentiment, comment, tag, customer or ticket) and read one with its customer, issue status and help desk ticket link, summarize scores over a window by agent or survey, record responses, change a response's answers, tags, agent and issue status, add agents, find customers, and read the account's surveys, questions, rating thresholds, agents, groups, users, tags and integrations, with worked request/response examples for findResponses, getResponse, getScoreSummary, createResponse, updateResponse, createAgent, findCustomers and getAccount. Use before working Nicereply feedback through mesher, or when chaining its results in a workflow."
---

# Nicereply

| You want | Call | Read from the answer |
|---|---|---|
| This week's unhappy customers and what they said | `findResponses` with `from: "7daysAgo"`, `sentiment: "negative"`, `withComment: true` | `responses[]` (`score`, `comment`, `agent`, `ticketId`) |
| An agent's ratings (in one survey) | `findResponses` with `agent` (name, username, email or id) and `survey` | `responses[]`, `nextPage` |
| A team's ratings | `findResponses` with `group` | `responses[]` |
| Ratings tied to a ticket, customer or tag | `findResponses` with `ticketId`, `customerId` or `tag` | `responses[]` |
| One response in full, with who answered and the ticket | `getResponse` with `id` | `response`, `customer`, `issueStatus`, `ticketLink` |
| CSAT, NPS or CES for a period | `getScoreSummary` with `from`, `to` | `scales[]` (`score`, `average`, `positive`, `negative`, `distribution`) |
| Who scores best or worst | `getScoreSummary` with `groupBy: "agent"` (or `"survey"`) | `groups[].scales[]` |
| To record a rating from another tool | `createResponse` with `survey`, `agent`, `score`, `comment` | `response` |
| To tag, re-score, re-assign or settle a response | `updateResponse` with `addTags`, `removeTags`, `score`, `comment`, `agent`, `issue` | `done[]`, `response`, `issueStatus` |
| Someone new customers can rate | `createAgent` with `fullName` (and `email`) | `agent` |
| A customer by name or email | `findCustomers` with `query` | `customers[]` |
| Survey, question, agent, group, tag ids; thresholds | `getAccount` | `surveys[].questions[]`, `ratingValues`, `agents[]`, `groups[]`, `tags[]` |

- **Sign-in.** `mesher nicereply tools auth login` asks for your Nicereply email, then an
  API token of that user; mesher sends HTTP Basic `<email>:<API token>` and the API can do
  what that user can. `Nicereply answered 401: Authentication failed. Reason: No HTTP Basic
  authentication provided` means no credential was sent (log in); `... Reason: Wrong
  credentials` means the email or token is wrong. A 402 means the account's trial ended or
  it is unpaid.
- **Ids and names.** Every Nicereply id is a UUID (`018a88f2-c3bf-777b-ac48-f53263563fe0`);
  a value that is not one is refused before anything is sent. `survey`, `agent`, `group`
  and tags may be given by name instead (an agent also by username or email, case
  ignored): a name that matches none or several answers the choices with their ids.
  Agents are what Nicereply calls feedback objects: the person, team or thing a response
  rates.
- **Scores.** A response holds answers to its survey's questions: scale questions
  (`CSAT10`, `CSAT5`, `CSAT3`, `CSAT2`, `CES`, `NPS`) and open ones. Tools give each answer
  its question's text and scale, and a `sentiment` by the account's rating thresholds
  (`getAccount` `ratingValues`: a score at or above `positive` is positive, else at or above
  `neutral` neutral, else negative; NPS 9-10 promoters, 7-8 passives, 0-6 detractors).
  A response's `score`, `scale` and `sentiment` are its first scale answer's; `comment` is
  its first open answer's text.
- **Finding.** `findResponses` reads Nicereply's list of all responses, a survey's, an
  agent's or a group's (newest first), so `survey`, `agent` or `group` cost no extra
  reading; `sentiment`, `minScore`, `maxScore`, `withComment`, `tag`, `customerId`,
  `ticketId` (and `survey` together with `agent` or `group`) are checked here on pages of
  100. It reads pages until `limit` responses match, the list ends or 10 pages were read,
  and keeps every match of the pages read; `nextPage` (with the same filters and `limit`)
  reads on. Each call first reads the questions, the thresholds and the agents (3
  requests), and a survey or group name costs one more.
- **Summaries.** Nicereply's API has no report, so `getScoreSummary` reads every response
  in the window (30 days to now by default; at most 5,000: `truncated` says when more were
  left) and tallies each scale: `answers`, `average`, `positive`/`neutral`/`negative`,
  `score` (NPS: promoters' share minus detractors' in points; other scales: the positive
  share in percent, the usual CSAT) and the `distribution` of scores. A survey with
  several scale questions is tallied on each.
- **Times.** `from` and `to` take Unix seconds, an ISO date-time, a day (`2026-12-01`),
  `today`, `yesterday` or `7daysAgo`, in UTC; a day in `to` means the end of that day.
  Answers give times as Nicereply sends them (ISO 8601 with an offset).
- **Recording.** `createResponse` puts `score` on the survey's main scale question and
  `comment` on its first open question (reading the survey), or takes `answers` by
  question id. The agent is required by the API; link the customer with `customerId`
  (`findCustomers`) or name them in `from`. Confirm with the user before recording
  ratings on someone's behalf: they count in every report.
- **Changing.** `updateResponse` moves the response to `agent`, saves each answer (it
  changes the answer the question has, else adds one), adds `addTags` (making tags no tag
  is named yet), removes `removeTags`, then settles the issue (`resolve` or `ignore`: a
  poor score raises one; Nicereply answers 409 when it is already settled) and reads the
  response back. If a step is refused, the error says what was already done. Changing a
  customer's score rewrites their feedback: only do it when the user asks.
- **Customers.** `findCustomers` reads one by id, or searches names and emails for a text
  (up to 2,000 customers), or lists the newest. Nicereply's integrations add customers as
  people answer; the API cannot create or change them.
- **Limits.** Nicereply documents no rate limit; a 429 means wait and retry. Lists are read
  100 a page; `getAccount` reads up to 1,000 of each part (`truncated` names any cut).

## findResponses

Finds survey responses (newest first) by survey, agent, group, time, score, sentiment, comment, tag, customer or ticket, with each answer's question, score and sentiment.

Request:

```json
{
  "from": "7daysAgo",
  "sentiment": "negative",
  "withComment": true
}
```

Sends 4 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /responses`.

Response:

```json
{
  "total": 5,
  "pageSize": 100,
  "scanned": 5,
  "responses": [
    {
      "id": "018a88f2-c3bf-777b-ac48-f53263563fe0",
      "createdAt": "2026-12-18T09:14:02+00:00",
      "updatedAt": "2026-12-18T09:14:02+00:00",
      "status": "CLOSED",
      "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "agent": "Katherine Sutton",
      "customerId": "9efc0780-840f-4336-a203-c77e7395fedb",
      "from": null,
      "ticketId": "4512",
      "location": "United States, Denver",
      "score": 2,
      "scale": "CSAT5",
      "sentiment": "negative",
      "comment": "Waited three days for a reply.",
      "answers": [
        {
          "id": "fc0a1886-4d6b-483e-9326-8dc2efe71480",
          "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
          "question": "How satisfied are you with the help you got?",
          "type": "SCALE",
          "scale": "CSAT5",
          "score": 2,
          "text": null,
          "sentiment": "negative"
        },
        {
          "id": "8821e771-1a2a-48b6-8239-a1f31ebc80ba",
          "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "score": null,
          "text": "Waited three days for a reply.",
          "sentiment": null
        }
      ],
      "tags": [
        "Billing",
        "Follow up"
      ]
    },
    {
      "id": "018a51aa-6f3c-7d4e-9b1a-4d0f6e8c2b53",
      "createdAt": "2026-12-14T17:20:00+00:00",
      "updatedAt": "2026-12-14T17:20:00+00:00",
      "status": "CLOSED",
      "surveyId": "9df60603-9453-41a2-a938-436fd603820d",
      "agentId": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
      "agent": "Brandon Adams",
      "customerId": null,
      "from": "Dana Fox",
      "ticketId": null,
      "location": "",
      "score": 3,
      "scale": "NPS",
      "sentiment": "negative",
      "comment": "Too expensive for what it does.",
      "answers": [
        {
          "id": "9c8d7e6f-5a4b-4c3d-8e2f-1a0b9c8d7e6f",
          "questionId": "6d04f350-a7c3-4b7e-a6e8-6b129d79933f",
          "question": "How likely are you to recommend Acme to a friend or colleague?",
          "type": "SCALE",
          "scale": "NPS",
          "score": 3,
          "text": null,
          "sentiment": "negative"
        },
        {
          "id": "1d2c3b4a-5e6f-4a7b-8c9d-0e1f2a3b4c5d",
          "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "score": null,
          "text": "Too expensive for what it does.",
          "sentiment": null
        }
      ],
      "tags": []
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "agent": "Katherine Sutton",
  "survey": "Help Desk survey",
  "limit": 10
}
```

Sends 6 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /surveys`, `GET /feedback-objects/053c46d9-3fcb-4c25-815a-97d37e3cc80f/responses`, `GET /feedback-objects/053c46d9-3fcb-4c25-815a-97d37e3cc80f/responses`.

Response:

```json
{
  "total": 3,
  "pageSize": 100,
  "scanned": 2,
  "responses": [
    {
      "id": "018a88f2-c3bf-777b-ac48-f53263563fe0",
      "createdAt": "2026-12-18T09:14:02+00:00",
      "updatedAt": "2026-12-18T09:14:02+00:00",
      "status": "CLOSED",
      "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "agent": "Katherine Sutton",
      "customerId": "9efc0780-840f-4336-a203-c77e7395fedb",
      "from": null,
      "ticketId": "4512",
      "location": "United States, Denver",
      "score": 2,
      "scale": "CSAT5",
      "sentiment": "negative",
      "comment": "Waited three days for a reply.",
      "answers": [
        {
          "id": "fc0a1886-4d6b-483e-9326-8dc2efe71480",
          "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
          "question": "How satisfied are you with the help you got?",
          "type": "SCALE",
          "scale": "CSAT5",
          "score": 2,
          "text": null,
          "sentiment": "negative"
        },
        {
          "id": "8821e771-1a2a-48b6-8239-a1f31ebc80ba",
          "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "score": null,
          "text": "Waited three days for a reply.",
          "sentiment": null
        }
      ],
      "tags": [
        "Billing",
        "Follow up"
      ]
    },
    {
      "id": "018a5f20-4e1b-7c3d-8a2f-3c9e5d7b1a42",
      "createdAt": "2026-12-15T08:45:30+00:00",
      "updatedAt": "2026-12-15T08:45:30+00:00",
      "status": "CLOSED",
      "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "agent": "Katherine Sutton",
      "customerId": null,
      "from": null,
      "ticketId": "4498",
      "location": "",
      "score": 4,
      "scale": "CSAT5",
      "sentiment": "positive",
      "comment": "Good, but the docs were out of date.",
      "answers": [
        {
          "id": "610aacea-58d4-42ea-913a-f3d15d0bf319",
          "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
          "question": "How satisfied are you with the help you got?",
          "type": "SCALE",
          "scale": "CSAT5",
          "score": 4,
          "text": null,
          "sentiment": "positive"
        },
        {
          "id": "5b1e7d2a-3c4f-4e8a-9b6d-7f0a1c2e3d4b",
          "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "score": null,
          "text": "Good, but the docs were out of date.",
          "sentiment": null
        }
      ],
      "tags": [
        "Follow up"
      ]
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "group": "Customer Support",
  "from": "2026-12-01",
  "to": "2026-12-15",
  "minScore": 4
}
```

Sends 5 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /feedback-object-groups`, `GET /feedback-object-groups/39399c5a-c6e2-4654-800a-7241f643ea0b/responses`.

Response:

```json
{
  "total": 2,
  "pageSize": 100,
  "scanned": 2,
  "responses": [
    {
      "id": "018a5f20-4e1b-7c3d-8a2f-3c9e5d7b1a42",
      "createdAt": "2026-12-15T08:45:30+00:00",
      "updatedAt": "2026-12-15T08:45:30+00:00",
      "status": "CLOSED",
      "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "agent": "Katherine Sutton",
      "customerId": null,
      "from": null,
      "ticketId": "4498",
      "location": "",
      "score": 4,
      "scale": "CSAT5",
      "sentiment": "positive",
      "comment": "Good, but the docs were out of date.",
      "answers": [
        {
          "id": "610aacea-58d4-42ea-913a-f3d15d0bf319",
          "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
          "question": "How satisfied are you with the help you got?",
          "type": "SCALE",
          "scale": "CSAT5",
          "score": 4,
          "text": null,
          "sentiment": "positive"
        },
        {
          "id": "5b1e7d2a-3c4f-4e8a-9b6d-7f0a1c2e3d4b",
          "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "score": null,
          "text": "Good, but the docs were out of date.",
          "sentiment": null
        }
      ],
      "tags": [
        "Follow up"
      ]
    }
  ],
  "nextPage": null
}
```

Request:

```json
{
  "limit": 10,
  "page": 2
}
```

Sends 4 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /responses`.

Response:

```json
{
  "total": 15,
  "pageSize": 10,
  "scanned": 5,
  "responses": [
    {
      "id": "018a88f2-c3bf-777b-ac48-f53263563fe0",
      "createdAt": "2026-12-18T09:14:02+00:00",
      "updatedAt": "2026-12-18T09:14:02+00:00",
      "status": "CLOSED",
      "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "agent": "Katherine Sutton",
      "customerId": "9efc0780-840f-4336-a203-c77e7395fedb",
      "from": null,
      "ticketId": "4512",
      "location": "United States, Denver",
      "score": 2,
      "scale": "CSAT5",
      "sentiment": "negative",
      "comment": "Waited three days for a reply.",
      "answers": [
        {
          "id": "fc0a1886-4d6b-483e-9326-8dc2efe71480",
          "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
          "question": "How satisfied are you with the help you got?",
          "type": "SCALE",
          "scale": "CSAT5",
          "score": 2,
          "text": null,
          "sentiment": "negative"
        },
        {
          "id": "8821e771-1a2a-48b6-8239-a1f31ebc80ba",
          "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "score": null,
          "text": "Waited three days for a reply.",
          "sentiment": null
        }
      ],
      "tags": [
        "Billing",
        "Follow up"
      ]
    },
    {
      "id": "018a74fb-2c6d-7a77-a5cd-fa437b657974",
      "createdAt": "2026-12-17T15:28:52+00:00",
      "updatedAt": "2026-12-17T15:28:52+00:00",
      "status": "CLOSED",
      "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "agentId": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
      "agent": "Brandon Adams",
      "customerId": null,
      "from": null,
      "ticketId": null,
      "location": "",
      "score": 5,
      "scale": "CSAT5",
      "sentiment": "positive",
      "comment": null,
      "answers": [
        {
          "id": "3ea9c542-f83f-4d0d-8263-cda6ce38af07",
          "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
          "question": "How satisfied are you with the help you got?",
          "type": "SCALE",
          "scale": "CSAT5",
          "score": 5,
          "text": null,
          "sentiment": "positive"
        }
      ],
      "tags": []
    },
    {
      "id": "018a6c11-0d2e-7b5a-9f1c-2b8d4e6a7c90",
      "createdAt": "2026-12-16T10:02:11+00:00",
      "updatedAt": "2026-12-16T10:02:11+00:00",
      "status": "CLOSED",
      "surveyId": "9df60603-9453-41a2-a938-436fd603820d",
      "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "agent": "Katherine Sutton",
      "customerId": "7a236a57-c9e9-4357-8bf7-587c59fec4f9",
      "from": null,
      "ticketId": null,
      "location": "",
      "score": 9,
      "scale": "NPS",
      "sentiment": "positive",
      "comment": null,
      "answers": [
        {
          "id": "a7340aba-639d-4673-8ae6-54d5adc7ab3e",
          "questionId": "6d04f350-a7c3-4b7e-a6e8-6b129d79933f",
          "question": "How likely are you to recommend Acme to a friend or colleague?",
          "type": "SCALE",
          "scale": "NPS",
          "score": 9,
          "text": null,
          "sentiment": "positive"
        }
      ],
      "tags": []
    },
    {
      "id": "018a5f20-4e1b-7c3d-8a2f-3c9e5d7b1a42",
      "createdAt": "2026-12-15T08:45:30+00:00",
      "updatedAt": "2026-12-15T08:45:30+00:00",
      "status": "CLOSED",
      "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "agent": "Katherine Sutton",
      "customerId": null,
      "from": null,
      "ticketId": "4498",
      "location": "",
      "score": 4,
      "scale": "CSAT5",
      "sentiment": "positive",
      "comment": "Good, but the docs were out of date.",
      "answers": [
        {
          "id": "610aacea-58d4-42ea-913a-f3d15d0bf319",
          "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
          "question": "How satisfied are you with the help you got?",
          "type": "SCALE",
          "scale": "CSAT5",
          "score": 4,
          "text": null,
          "sentiment": "positive"
        },
        {
          "id": "5b1e7d2a-3c4f-4e8a-9b6d-7f0a1c2e3d4b",
          "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "score": null,
          "text": "Good, but the docs were out of date.",
          "sentiment": null
        }
      ],
      "tags": [
        "Follow up"
      ]
    },
    {
      "id": "018a51aa-6f3c-7d4e-9b1a-4d0f6e8c2b53",
      "createdAt": "2026-12-14T17:20:00+00:00",
      "updatedAt": "2026-12-14T17:20:00+00:00",
      "status": "CLOSED",
      "surveyId": "9df60603-9453-41a2-a938-436fd603820d",
      "agentId": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
      "agent": "Brandon Adams",
      "customerId": null,
      "from": "Dana Fox",
      "ticketId": null,
      "location": "",
      "score": 3,
      "scale": "NPS",
      "sentiment": "negative",
      "comment": "Too expensive for what it does.",
      "answers": [
        {
          "id": "9c8d7e6f-5a4b-4c3d-8e2f-1a0b9c8d7e6f",
          "questionId": "6d04f350-a7c3-4b7e-a6e8-6b129d79933f",
          "question": "How likely are you to recommend Acme to a friend or colleague?",
          "type": "SCALE",
          "scale": "NPS",
          "score": 3,
          "text": null,
          "sentiment": "negative"
        },
        {
          "id": "1d2c3b4a-5e6f-4a7b-8c9d-0e1f2a3b4c5d",
          "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "score": null,
          "text": "Too expensive for what it does.",
          "sentiment": null
        }
      ],
      "tags": []
    }
  ],
  "nextPage": null
}
```

## getResponse

Reads one response with its answers, tags, survey, customer, issue status and help desk ticket link.

Request:

```json
{
  "id": "018a88f2-c3bf-777b-ac48-f53263563fe0"
}
```

Sends 8 requests: `GET /responses/018a88f2-c3bf-777b-ac48-f53263563fe0`, `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /surveys/4e25a8aa-c810-49ae-95c3-01e03ac07e37`, `GET /customers/9efc0780-840f-4336-a203-c77e7395fedb`, `GET /responses/018a88f2-c3bf-777b-ac48-f53263563fe0/issue-status`, `GET /responses/018a88f2-c3bf-777b-ac48-f53263563fe0/ticket-link`.

Response:

```json
{
  "response": {
    "id": "018a88f2-c3bf-777b-ac48-f53263563fe0",
    "createdAt": "2026-12-18T09:14:02+00:00",
    "updatedAt": "2026-12-18T09:14:02+00:00",
    "status": "CLOSED",
    "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
    "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
    "agent": "Katherine Sutton",
    "customerId": "9efc0780-840f-4336-a203-c77e7395fedb",
    "from": null,
    "ticketId": "4512",
    "location": "United States, Denver",
    "score": 2,
    "scale": "CSAT5",
    "sentiment": "negative",
    "comment": "Waited three days for a reply.",
    "answers": [
      {
        "id": "fc0a1886-4d6b-483e-9326-8dc2efe71480",
        "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
        "question": "How satisfied are you with the help you got?",
        "type": "SCALE",
        "scale": "CSAT5",
        "score": 2,
        "text": null,
        "sentiment": "negative"
      },
      {
        "id": "8821e771-1a2a-48b6-8239-a1f31ebc80ba",
        "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
        "question": "Anything else you would like to tell us?",
        "type": "OPEN_ENDED",
        "scale": null,
        "score": null,
        "text": "Waited three days for a reply.",
        "sentiment": null
      }
    ],
    "tags": [
      "Billing",
      "Follow up"
    ]
  },
  "survey": {
    "id": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
    "name": "Help Desk survey",
    "distribution": "TEMPLATE"
  },
  "customer": {
    "id": "9efc0780-840f-4336-a203-c77e7395fedb",
    "fullName": "Mia Elliott",
    "email": "mia.elliott@example.com",
    "createdAt": "2026-05-26T09:48:22+02:00",
    "updatedAt": "2026-05-26T09:48:22+02:00"
  },
  "issueStatus": "UNRESOLVED",
  "ticketLink": "https://acme.zendesk.com/agent/tickets/4512"
}
```

Request:

```json
{
  "id": "018a74fb-2c6d-7a77-a5cd-fa437b657974"
}
```

Sends 6 requests: `GET /responses/018a74fb-2c6d-7a77-a5cd-fa437b657974`, `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /surveys/4e25a8aa-c810-49ae-95c3-01e03ac07e37`, `GET /responses/018a74fb-2c6d-7a77-a5cd-fa437b657974/issue-status`.

Response:

```json
{
  "response": {
    "id": "018a74fb-2c6d-7a77-a5cd-fa437b657974",
    "createdAt": "2026-12-17T15:28:52+00:00",
    "updatedAt": "2026-12-17T15:28:52+00:00",
    "status": "CLOSED",
    "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
    "agentId": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
    "agent": "Brandon Adams",
    "customerId": null,
    "from": null,
    "ticketId": null,
    "location": "",
    "score": 5,
    "scale": "CSAT5",
    "sentiment": "positive",
    "comment": null,
    "answers": [
      {
        "id": "3ea9c542-f83f-4d0d-8263-cda6ce38af07",
        "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
        "question": "How satisfied are you with the help you got?",
        "type": "SCALE",
        "scale": "CSAT5",
        "score": 5,
        "text": null,
        "sentiment": "positive"
      }
    ],
    "tags": []
  },
  "issueStatus": "NOT_ISSUE",
  "errors": {
    "survey": "Nicereply answered 404. Check the id: getAccount and findResponses list them"
  }
}
```

## getScoreSummary

Computes CSAT, NPS and CES (average, sentiment counts, score, distribution) from the responses in a window, for the account or by agent or survey.

Request:

```json
{}
```

Sends 4 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /responses`.

Response:

```json
{
  "from": "2026-11-19T00:00:00Z",
  "to": "2026-12-19T12:00:00Z",
  "responses": 5,
  "truncated": false,
  "scales": [
    {
      "scale": "CSAT5",
      "answers": 3,
      "average": 3.67,
      "positive": 2,
      "neutral": 0,
      "negative": 1,
      "score": 66.67,
      "scoreKind": "positivePercent",
      "positivePercent": 66.67,
      "negativePercent": 33.33,
      "distribution": [
        {
          "score": 2,
          "count": 1
        },
        {
          "score": 4,
          "count": 1
        },
        {
          "score": 5,
          "count": 1
        }
      ]
    },
    {
      "scale": "NPS",
      "answers": 2,
      "average": 6.0,
      "positive": 1,
      "neutral": 0,
      "negative": 1,
      "score": 0.0,
      "scoreKind": "nps",
      "positivePercent": 50.0,
      "negativePercent": 50.0,
      "distribution": [
        {
          "score": 3,
          "count": 1
        },
        {
          "score": 9,
          "count": 1
        }
      ]
    }
  ]
}
```

Request:

```json
{
  "survey": "Help Desk survey",
  "from": "2026-12-01",
  "to": "2026-12-18",
  "groupBy": "agent"
}
```

Sends 5 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /surveys`, `GET /surveys/4e25a8aa-c810-49ae-95c3-01e03ac07e37/responses`.

Response:

```json
{
  "from": "2026-12-01T00:00:00Z",
  "to": "2026-12-18T23:59:59Z",
  "responses": 3,
  "truncated": false,
  "scales": [
    {
      "scale": "CSAT5",
      "answers": 3,
      "average": 3.67,
      "positive": 2,
      "neutral": 0,
      "negative": 1,
      "score": 66.67,
      "scoreKind": "positivePercent",
      "positivePercent": 66.67,
      "negativePercent": 33.33,
      "distribution": [
        {
          "score": 2,
          "count": 1
        },
        {
          "score": 4,
          "count": 1
        },
        {
          "score": 5,
          "count": 1
        }
      ]
    }
  ],
  "groups": [
    {
      "id": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "name": "Katherine Sutton",
      "responses": 2,
      "scales": [
        {
          "scale": "CSAT5",
          "answers": 2,
          "average": 3.0,
          "positive": 1,
          "neutral": 0,
          "negative": 1,
          "score": 50.0,
          "scoreKind": "positivePercent",
          "positivePercent": 50.0,
          "negativePercent": 50.0,
          "distribution": [
            {
              "score": 2,
              "count": 1
            },
            {
              "score": 4,
              "count": 1
            }
          ]
        }
      ]
    },
    {
      "id": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
      "name": "Brandon Adams",
      "responses": 1,
      "scales": [
        {
          "scale": "CSAT5",
          "answers": 1,
          "average": 5.0,
          "positive": 1,
          "neutral": 0,
          "negative": 0,
          "score": 100.0,
          "scoreKind": "positivePercent",
          "positivePercent": 100.0,
          "negativePercent": 0.0,
          "distribution": [
            {
              "score": 5,
              "count": 1
            }
          ]
        }
      ]
    }
  ]
}
```

Request:

```json
{
  "agent": "brandon-adams",
  "groupBy": "survey"
}
```

Sends 5 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /feedback-objects/c705eac9-7f76-4785-a0c5-8713cfc672ce/responses`, `GET /surveys`.

Response:

```json
{
  "from": "2026-11-19T00:00:00Z",
  "to": "2026-12-19T12:00:00Z",
  "responses": 2,
  "truncated": false,
  "scales": [
    {
      "scale": "CSAT5",
      "answers": 1,
      "average": 5.0,
      "positive": 1,
      "neutral": 0,
      "negative": 0,
      "score": 100.0,
      "scoreKind": "positivePercent",
      "positivePercent": 100.0,
      "negativePercent": 0.0,
      "distribution": [
        {
          "score": 5,
          "count": 1
        }
      ]
    },
    {
      "scale": "NPS",
      "answers": 1,
      "average": 3.0,
      "positive": 0,
      "neutral": 0,
      "negative": 1,
      "score": -100.0,
      "scoreKind": "nps",
      "positivePercent": 0.0,
      "negativePercent": 100.0,
      "distribution": [
        {
          "score": 3,
          "count": 1
        }
      ]
    }
  ],
  "groups": [
    {
      "id": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "name": "Help Desk survey",
      "responses": 1,
      "scales": [
        {
          "scale": "CSAT5",
          "answers": 1,
          "average": 5.0,
          "positive": 1,
          "neutral": 0,
          "negative": 0,
          "score": 100.0,
          "scoreKind": "positivePercent",
          "positivePercent": 100.0,
          "negativePercent": 0.0,
          "distribution": [
            {
              "score": 5,
              "count": 1
            }
          ]
        }
      ]
    },
    {
      "id": "9df60603-9453-41a2-a938-436fd603820d",
      "name": "Quarterly NPS",
      "responses": 1,
      "scales": [
        {
          "scale": "NPS",
          "answers": 1,
          "average": 3.0,
          "positive": 0,
          "neutral": 0,
          "negative": 1,
          "score": -100.0,
          "scoreKind": "nps",
          "positivePercent": 0.0,
          "negativePercent": 100.0,
          "distribution": [
            {
              "score": 3,
              "count": 1
            }
          ]
        }
      ]
    }
  ]
}
```

## createResponse

Records a survey response for an agent: a score and comment for the survey's main questions, or answers by question id.

Request:

```json
{
  "survey": "Help Desk survey",
  "agent": "katherine.sutton@example.com",
  "score": 5,
  "comment": "Sorted in minutes, thanks!",
  "customerId": "9efc0780-840f-4336-a203-c77e7395fedb",
  "ticketId": "4519"
}
```

Sends 6 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /surveys`, `GET /surveys/4e25a8aa-c810-49ae-95c3-01e03ac07e37`, `POST /responses`.

Response:

```json
{
  "response": {
    "id": "bc4284a0-23fe-4d6e-92f8-323d50de8690",
    "createdAt": "2026-12-19T12:00:03+00:00",
    "updatedAt": "2026-12-19T12:00:03+00:00",
    "status": "CLOSED",
    "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
    "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
    "agent": "Katherine Sutton",
    "customerId": "9efc0780-840f-4336-a203-c77e7395fedb",
    "from": null,
    "ticketId": "4519",
    "location": "",
    "score": 5,
    "scale": "CSAT5",
    "sentiment": "positive",
    "comment": "Sorted in minutes, thanks!",
    "answers": [
      {
        "id": "09afa565-04ad-4184-9c96-a89dfa5ad9f4",
        "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
        "question": "How satisfied are you with the help you got?",
        "type": "SCALE",
        "scale": "CSAT5",
        "score": 5,
        "text": null,
        "sentiment": "positive"
      },
      {
        "id": "f6a497b4-786c-4085-87a1-6c9779d92b9f",
        "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
        "question": "Anything else you would like to tell us?",
        "type": "OPEN_ENDED",
        "scale": null,
        "score": null,
        "text": "Sorted in minutes, thanks!",
        "sentiment": null
      }
    ],
    "tags": []
  }
}
```

Request:

```json
{
  "survey": "9df60603-9453-41a2-a938-436fd603820d",
  "agent": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
  "answers": [
    {
      "questionId": "6d04f350-a7c3-4b7e-a6e8-6b129d79933f",
      "score": 10
    }
  ],
  "from": "Dana Fox"
}
```

Sends 4 requests: `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `POST /responses`.

Response:

```json
{
  "response": {
    "id": "0f3b2c1d-8e7a-4b6c-9d5e-1a2b3c4d5e6f",
    "createdAt": "2026-12-19T12:00:05+00:00",
    "updatedAt": "2026-12-19T12:00:05+00:00",
    "status": "CLOSED",
    "surveyId": "9df60603-9453-41a2-a938-436fd603820d",
    "agentId": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
    "agent": "Brandon Adams",
    "customerId": null,
    "from": "Dana Fox",
    "ticketId": null,
    "location": "",
    "score": 10,
    "scale": "NPS",
    "sentiment": "positive",
    "comment": null,
    "answers": [
      {
        "id": "4a5b6c7d-8e9f-4a0b-9c1d-2e3f4a5b6c7d",
        "questionId": "6d04f350-a7c3-4b7e-a6e8-6b129d79933f",
        "question": "How likely are you to recommend Acme to a friend or colleague?",
        "type": "SCALE",
        "scale": "NPS",
        "score": 10,
        "text": null,
        "sentiment": "positive"
      }
    ],
    "tags": []
  }
}
```

## updateResponse

Changes a response in one call: its score, comment or answers, tags (made when new), agent and issue status, then reads it back.

Request:

```json
{
  "id": "018a88f2-c3bf-777b-ac48-f53263563fe0",
  "addTags": [
    "Billing",
    "Refund"
  ],
  "removeTags": [
    "follow up"
  ],
  "issue": "resolve"
}
```

Sends 11 requests: `GET /responses/018a88f2-c3bf-777b-ac48-f53263563fe0`, `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /tags`, `POST /tags`, `POST /responses/018a88f2-c3bf-777b-ac48-f53263563fe0/tags/341ef63b-7598-4b8a-9346-2e7330418534`, `DELETE /responses/018a88f2-c3bf-777b-ac48-f53263563fe0/tags/b6857bfc-2ad5-411d-af39-8ce103d11294`, `POST /responses/018a88f2-c3bf-777b-ac48-f53263563fe0/issue-status/resolve`, `GET /responses/018a88f2-c3bf-777b-ac48-f53263563fe0`, `GET /responses/018a88f2-c3bf-777b-ac48-f53263563fe0/issue-status`.

Response:

```json
{
  "done": [
    "tag \"Refund\" created",
    "tag \"Refund\" added",
    "tag \"follow up\" removed",
    "issue resolved"
  ],
  "response": {
    "id": "018a88f2-c3bf-777b-ac48-f53263563fe0",
    "createdAt": "2026-12-18T09:14:02+00:00",
    "updatedAt": "2026-12-19T12:00:06+00:00",
    "status": "CLOSED",
    "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
    "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
    "agent": "Katherine Sutton",
    "customerId": "9efc0780-840f-4336-a203-c77e7395fedb",
    "from": null,
    "ticketId": "4512",
    "location": "United States, Denver",
    "score": 2,
    "scale": "CSAT5",
    "sentiment": "negative",
    "comment": "Waited three days for a reply.",
    "answers": [
      {
        "id": "fc0a1886-4d6b-483e-9326-8dc2efe71480",
        "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
        "question": "How satisfied are you with the help you got?",
        "type": "SCALE",
        "scale": "CSAT5",
        "score": 2,
        "text": null,
        "sentiment": "negative"
      },
      {
        "id": "8821e771-1a2a-48b6-8239-a1f31ebc80ba",
        "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
        "question": "Anything else you would like to tell us?",
        "type": "OPEN_ENDED",
        "scale": null,
        "score": null,
        "text": "Waited three days for a reply.",
        "sentiment": null
      }
    ],
    "tags": [
      "Billing",
      "Refund"
    ]
  },
  "issueStatus": "RESOLVED"
}
```

Request:

```json
{
  "id": "018a74fb-2c6d-7a77-a5cd-fa437b657974",
  "score": 4,
  "comment": "Fast, but I had to ask twice.",
  "agent": "Katherine Sutton"
}
```

Sends 9 requests: `GET /responses/018a74fb-2c6d-7a77-a5cd-fa437b657974`, `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /surveys/4e25a8aa-c810-49ae-95c3-01e03ac07e37`, `PUT /responses/018a74fb-2c6d-7a77-a5cd-fa437b657974/feedback-object`, `POST /answers/3ea9c542-f83f-4d0d-8263-cda6ce38af07`, `POST /answers`, `GET /responses/018a74fb-2c6d-7a77-a5cd-fa437b657974`.

Response:

```json
{
  "done": [
    "moved to agent Katherine Sutton",
    "answer to question 7a9ecf44-dfe1-4f7f-8f99-c612cd815033 saved",
    "answer to question f0f8b0f6-28e2-402c-9286-24db50120113 saved"
  ],
  "response": {
    "id": "018a74fb-2c6d-7a77-a5cd-fa437b657974",
    "createdAt": "2026-12-17T15:28:52+00:00",
    "updatedAt": "2026-12-17T15:28:52+00:00",
    "status": "CLOSED",
    "surveyId": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
    "agentId": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
    "agent": "Katherine Sutton",
    "customerId": null,
    "from": null,
    "ticketId": null,
    "location": "",
    "score": 4,
    "scale": "CSAT5",
    "sentiment": "positive",
    "comment": "Fast, but I had to ask twice.",
    "answers": [
      {
        "id": "3ea9c542-f83f-4d0d-8263-cda6ce38af07",
        "questionId": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
        "question": "How satisfied are you with the help you got?",
        "type": "SCALE",
        "scale": "CSAT5",
        "score": 4,
        "text": null,
        "sentiment": "positive"
      },
      {
        "id": "7e6d5c4b-3a29-4180-8f7e-6d5c4b3a2918",
        "questionId": "f0f8b0f6-28e2-402c-9286-24db50120113",
        "question": "Anything else you would like to tell us?",
        "type": "OPEN_ENDED",
        "scale": null,
        "score": null,
        "text": "Fast, but I had to ask twice.",
        "sentiment": null
      }
    ],
    "tags": []
  }
}
```

## createAgent

Adds an agent (a feedback object: the person, team or thing customers rate); the username is made from the name when left out.

Request:

```json
{
  "fullName": "Jamie Hill",
  "email": "jamie.hill@example.com"
}
```

Sends 1 request: `POST /feedback-objects`.

Response:

```json
{
  "agent": {
    "id": "2e169e1f-07ce-4089-a743-df973c6b1708",
    "type": "AGENT",
    "username": "jamie-hill",
    "fullName": "Jamie Hill",
    "email": "jamie.hill@example.com",
    "createdAt": "2026-12-19T13:00:09+01:00",
    "archived": false,
    "groups": [],
    "integrationUsernames": []
  }
}
```

## findCustomers

Finds customers (people who answered surveys) by id, by a text in their name or email, or the newest.

Request:

```json
{
  "query": "mia"
}
```

Sends 1 request: `GET /customers`.

Response:

```json
{
  "customers": [
    {
      "id": "9efc0780-840f-4336-a203-c77e7395fedb",
      "fullName": "Mia Elliott",
      "email": "mia.elliott@example.com",
      "createdAt": "2026-05-26T09:48:22+02:00",
      "updatedAt": "2026-05-26T09:48:22+02:00"
    }
  ],
  "scanned": 2,
  "truncated": false
}
```

Request:

```json
{
  "id": "7a236a57-c9e9-4357-8bf7-587c59fec4f9"
}
```

Sends 1 request: `GET /customers/7a236a57-c9e9-4357-8bf7-587c59fec4f9`.

Response:

```json
{
  "customers": [
    {
      "id": "7a236a57-c9e9-4357-8bf7-587c59fec4f9",
      "fullName": "Ashley Nicholson",
      "email": "ashley.nicholson@example.com",
      "createdAt": "2026-04-06T11:24:55+02:00",
      "updatedAt": "2026-05-26T09:01:43+02:00"
    }
  ],
  "scanned": 1,
  "truncated": false
}
```

Request:

```json
{
  "limit": 1
}
```

Sends 1 request: `GET /customers`.

Response:

```json
{
  "customers": [
    {
      "id": "9efc0780-840f-4336-a203-c77e7395fedb",
      "fullName": "Mia Elliott",
      "email": "mia.elliott@example.com",
      "createdAt": "2026-05-26T09:48:22+02:00",
      "updatedAt": "2026-05-26T09:48:22+02:00"
    }
  ],
  "scanned": 2,
  "truncated": true
}
```

## getAccount

Reads the account's surveys with their questions, rating thresholds, agents, agent groups, users, tags and integrations.

Request:

```json
{}
```

Sends 8 requests: `GET /surveys`, `GET /questions`, `GET /rating-values`, `GET /feedback-objects`, `GET /feedback-object-groups`, `GET /users`, `GET /tags`, `GET /integrations`.

Response:

```json
{
  "surveys": [
    {
      "id": "4e25a8aa-c810-49ae-95c3-01e03ac07e37",
      "name": "Help Desk survey",
      "distribution": "TEMPLATE",
      "integrationId": "2f83d275-374d-45ea-b2e8-674942026ba8",
      "ticketLink": "https://acme.zendesk.com/agent/tickets/<TICKET_ID>",
      "createdAt": "2025-03-02T10:46:55+01:00",
      "archived": false,
      "questions": [
        {
          "id": "7a9ecf44-dfe1-4f7f-8f99-c612cd815033",
          "question": "How satisfied are you with the help you got?",
          "type": "SCALE",
          "scale": "CSAT5",
          "position": 1,
          "required": true,
          "active": true,
          "main": true
        },
        {
          "id": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "position": 2,
          "required": false,
          "active": true,
          "main": false
        }
      ]
    },
    {
      "id": "9df60603-9453-41a2-a938-436fd603820d",
      "name": "Quarterly NPS",
      "distribution": "TRIGGER",
      "integrationId": "2f83d275-374d-45ea-b2e8-674942026ba8",
      "ticketLink": "",
      "createdAt": "2025-06-01T08:00:00+02:00",
      "archived": false,
      "questions": [
        {
          "id": "6d04f350-a7c3-4b7e-a6e8-6b129d79933f",
          "question": "How likely are you to recommend Acme to a friend or colleague?",
          "type": "SCALE",
          "scale": "NPS",
          "position": 1,
          "required": true,
          "active": true,
          "main": true
        },
        {
          "id": "f0f8b0f6-28e2-402c-9286-24db50120113",
          "question": "Anything else you would like to tell us?",
          "type": "OPEN_ENDED",
          "scale": null,
          "position": 2,
          "required": false,
          "active": true,
          "main": false
        }
      ]
    }
  ],
  "ratingValues": {
    "CSAT10": {
      "neutral": 5,
      "positive": 8
    },
    "CSAT5": {
      "neutral": 3,
      "positive": 4
    },
    "CSAT3": {
      "neutral": 2,
      "positive": 3
    },
    "CSAT2": {
      "positive": 2
    },
    "CES": {
      "neutral": 3,
      "positive": 5
    },
    "NPS": {
      "neutral": 7,
      "positive": 9
    }
  },
  "agents": [
    {
      "id": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "type": "AGENT",
      "username": "katherine-sutton",
      "fullName": "Katherine Sutton",
      "email": "katherine.sutton@example.com",
      "createdAt": "2025-03-06T13:39:45+01:00",
      "archived": false,
      "groups": [
        "Customer Support"
      ],
      "integrationUsernames": []
    },
    {
      "id": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
      "type": "AGENT",
      "username": "brandon-adams",
      "fullName": "Brandon Adams",
      "email": "brandon.adams@example.com",
      "createdAt": "2025-04-15T10:07:16+02:00",
      "archived": false,
      "groups": [
        "Customer Support"
      ],
      "integrationUsernames": [
        {
          "type": "zendesk",
          "username": "brandon.adams"
        }
      ]
    }
  ],
  "groups": [
    {
      "id": "39399c5a-c6e2-4654-800a-7241f643ea0b",
      "name": "Customer Support",
      "agentIds": [
        "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
        "c705eac9-7f76-4785-a0c5-8713cfc672ce"
      ]
    }
  ],
  "users": [
    {
      "id": "0422cc3f-5da8-403e-a9e8-e317cce0f4ed",
      "fullName": "Lydia Hall",
      "email": "lydia.hall@example.com",
      "role": "admin"
    },
    {
      "id": "28a9402a-f986-4613-bd58-4776f72b19f6",
      "fullName": "Brandon Adams",
      "email": "brandon.adams@example.com",
      "role": "team_member"
    }
  ],
  "tags": [
    {
      "id": "022b8b1d-5479-4332-a6c3-610295f9bccf",
      "name": "Billing"
    },
    {
      "id": "b6857bfc-2ad5-411d-af39-8ce103d11294",
      "name": "Follow up"
    }
  ],
  "integrations": [
    {
      "id": "2f83d275-374d-45ea-b2e8-674942026ba8",
      "name": "Zendesk",
      "type": "zendesk-oauth"
    }
  ]
}
```

Request:

```json
{
  "include": [
    "agents",
    "tags"
  ]
}
```

Sends 2 requests: `GET /feedback-objects`, `GET /tags`.

Response:

```json
{
  "agents": [
    {
      "id": "053c46d9-3fcb-4c25-815a-97d37e3cc80f",
      "type": "AGENT",
      "username": "katherine-sutton",
      "fullName": "Katherine Sutton",
      "email": "katherine.sutton@example.com",
      "createdAt": "2025-03-06T13:39:45+01:00",
      "archived": false,
      "groups": [
        "Customer Support"
      ],
      "integrationUsernames": []
    },
    {
      "id": "c705eac9-7f76-4785-a0c5-8713cfc672ce",
      "type": "AGENT",
      "username": "brandon-adams",
      "fullName": "Brandon Adams",
      "email": "brandon.adams@example.com",
      "createdAt": "2025-04-15T10:07:16+02:00",
      "archived": false,
      "groups": [
        "Customer Support"
      ],
      "integrationUsernames": [
        {
          "type": "zendesk",
          "username": "brandon.adams"
        }
      ]
    }
  ],
  "tags": [
    {
      "id": "022b8b1d-5479-4332-a6c3-610295f9bccf",
      "name": "Billing"
    },
    {
      "id": "b6857bfc-2ad5-411d-af39-8ce103d11294",
      "name": "Follow up"
    }
  ]
}
```
