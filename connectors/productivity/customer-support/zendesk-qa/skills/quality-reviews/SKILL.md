---
name: quality-reviews
description: "How to use the zendesk-qa connector (Zendesk QA, formerly Klaus): workspaces, users and scorecards; manual reviews by agent, reviewer, scorecard, pass/fail or score; the IQS (average review score), pass rate and score range per agent, reviewer, scorecard or workspace; disputes; calibration sessions; CSAT; AutoQA reviews and per-category ratings; a customer's conversations; quizzes and the leaderboard; and importing conversations and agents from any help desk, with worked request/response examples for listWorkspaces, findUsers, listReviews, reviewStats, listDisputes, listCalibrationSessions, listCsat, listAutoqa, searchConversations, getQuizzes, importTickets, getImportedTicket and deleteImportedTickets. Use before working with Zendesk QA through mesher, for QA dashboards and coaching (who scores lowest, which category fails), or when feeding conversations into Zendesk QA for review."
---

# Zendesk QA

| You want | Call | Read from the answer |
|---|---|---|
| Workspace ids, their users and scorecards (categories, weights, scales) | `listWorkspaces` | `workspaces[].id`, `users[]`, `scorecards[].categories[]` |
| Someone's user id or email from part of a name | `findUsers` | `users[]` |
| The IQS and pass rate of each agent (or reviewer, scorecard, workspace) | `reviewStats` | `overall.iqs`, `groups[]` (best IQS first) |
| The reviews behind a number: an agent's failed or low-scoring reviews | `listReviews` | `reviews[]` with `score`, `passed`, `conversation.externalUrl` |
| Open disputes, or all of one workspace's | `listDisputes` | `disputes[]`, `byStatus` |
| How far reviewers disagree in calibration | `listCalibrationSessions` | `sessions[].conversations[].scores` |
| Customer satisfaction scores and their average | `listCsat` | `tickets[]`, `summary.averageScore`, `summary.byScore` |
| AutoQA results: per conversation, or per category with root causes | `listAutoqa` (`kind`) | `rows[]`, `byCategory[]`, `nextCursor` |
| Every conversation of a customer | `searchConversations` | `conversations[].externalLink` |
| Quizzes, the leaderboard, or who passed a quiz | `getQuizzes` | `quizzes[]`, `leaderboard[]`, `responses[]` |
| To get conversations from an unsupported help desk reviewed | `importTickets` | `importedTickets`, `ticketIds` |
| An imported conversation, or to remove some | `getImportedTicket`, `deleteImportedTickets` | `found`, `ticket`; `deleted` |

- **Setup.** The token is a Zendesk QA custom integration's API token
  (Zendesk QA > Settings > Connections > Add custom integration, then copy
  its token; admins only), not a Zendesk Support API token. Login also asks
  for the subdomain: the `acme` of `acme.zendesk.com`. A 401 (`doorman
  unauthorized`) means the token or the subdomain is wrong.
- **IQS.** Zendesk QA's Internal Quality Score is the average review score
  (0 to 100). `reviewStats` computes it from the review export: reviews with
  no score (every category N/A) count in `reviews` but not in `scored` or
  the `iqs`; `passRate` counts only reviews on scorecards with a pass
  threshold. There is no other stats endpoint, so a dashboard number comes
  from `reviewStats` with the same window and filters as the dashboard.
- **Windows.** Every export takes a date window: `fromDate` and `toDate`
  as dates (`2026-11-01`: from its first second, `2026-11-30`: to its
  last, UTC) or RFC 3339 timestamps, at most 366 days apart. Without
  `toDate` the API counts to now, so an old `fromDate` alone is refused
  ("maximum date range must not exceed a year"). Reviews are those created
  or updated in the window; CSAT and AutoQA go by the conversation's
  creation.
- **Workspaces.** Reviews, disputes and calibration are read per workspace
  (the per-workspace export names the reviewee and the scorecard). Without
  `workspaceId` a tool lists the workspaces and reads each one. One call
  sends at most 60 requests: when a list is cut short, `truncated: true`
  and `note` say so. Narrow the window, name a workspace or raise `limit`.
- **Filters** match exactly, ignoring case: `reviewee` and `reviewer` take
  an email or a full name, and `scorecard` an id or a name. Use `findUsers`
  to get the exact email.
- **Ids** are strings of digits (the API sends 64-bit numbers as strings).
  A number also works as input.
- **AutoQA.** `kind: "reviews"` (the default) gives one row per
  conversation and agent. `kind: "ratings"` gives one per category, with
  `rootCauses`, `isCritical`, and `byCategory` averages. The rating filters
  (`ratingCategoryId`, `rootCauseCode`, `autoqaCategoryType`) need
  `ratings`. To read on, send `nextCursor` back as `cursor` with the same
  other inputs. `revieweeExternalId` is the agent's id in the help desk,
  as rows show it.
- **Importing.** `importTickets` is for help desks Zendesk QA has no
  integration for: an account whose conversations come from Zendesk
  Support answers "Please use Zendesk Ticket Import API". Each ticket needs
  `id` (its id in your help desk; importing it again replaces it),
  `subject` and `assigneeEmail`. Timestamps are full RFC 3339. Up to 500
  tickets go in one call, sent 100 at a time; a comment needs `id` and
  `comment`, and `authorIsNotClient: true` marks an agent's comment. Zendesk
  QA's limits page says 500 comments per ticket, its import page 5000.
  Users go first, so agents exist before their tickets.
- **Errors** quote Zendesk QA: `Zendesk QA answered 400: fromDate is
  required`. 429 is the limit of 1,500 requests a minute per IP. Input the
  API would refuse (bad dates, a window over 366 days, a ticket without an
  assignee) is refused before anything is sent.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`zendesk-qa.tools` for `mesher zendesk-qa tools`.

### listWorkspaces

One workspace with its users and scorecards (`{}` lists every workspace's id and name):

```
zendesk-qa.tools listWorkspaces -b '{"workspaceId":"12345","include":["users","scorecards"]}'
```

```json
{"workspaces":[{"id":"12345","name":"Support Team","users":[{"id":"1001","name":"Jane Agent","email":"jane@acme.example"}],"scorecards":[{"id":"111","name":"Support Quality","scoringMode":"WEIGHTED","passThreshold":80,"basePoints":null,"minTotalPoints":null,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-10-15T12:00:00Z","groups":[],"categories":[{"ratingCategoryId":"5002","name":"Resolution accuracy","position":0,"weight":2,"scale":"SCALE_4","skippable":false,"ratingOptions":[{"label":"1","rating":0},{"label":"2","rating":33},{"label":"3","rating":67},{"label":"4","rating":100}]}]}]}]}
```

### findUsers

Someone called Jane:

```
zendesk-qa.tools findUsers -b '{"query":"jane"}'
```

```json
{"users":[{"id":"1001","name":"Jane Agent","email":"jane@acme.example"}],"count":1}
```

### listReviews

Jane's reviews scoring 70 or less since November 1:

```
zendesk-qa.tools listReviews -b '{"fromDate":"2026-11-01","reviewee":"jane@acme.example","maxScore":70,"limit":20}'
```

```json
{"reviews":[{"id":"98765","score":62.5,"passed":false,"points":null,"scoringMode":"WEIGHTED","received":true,"reviewer":{"email":"lee@acme.example","name":"Lee Manager"},"reviewee":{"email":"jane@acme.example","name":"Jane Agent"},"scorecard":{"id":"111","name":"Support Quality"},"created":"2026-11-16T09:00:00Z","updated":"2026-11-16T09:30:00Z","conversation":{"externalId":"48213","externalUrl":"https://acme.zendesk.com/agent/tickets/48213","url":"https://acme.zendesk.com/qa/conversations/48213","sourceType":"zendesk","workspaceId":"12345","workspaceName":"Support Team","createdAt":"2026-11-15T10:30:00Z"}}],"count":1,"truncated":false}
```

Up to 100 reviews come back by default (`limit` takes up to 2000).

### reviewStats

November's IQS by agent across every workspace:

```
zendesk-qa.tools reviewStats -b '{"fromDate":"2026-11-01","toDate":"2026-11-30"}'
```

```json
{"fromDate":"2026-11-01T00:00:00Z","toDate":"2026-11-30T23:59:59Z","groupBy":"reviewee","overall":{"reviews":3,"scored":3,"iqs":80.83,"passRate":66.67,"lowest":62.5,"highest":95},"groups":[{"id":"sam@acme.example","name":"Sam Agent","reviews":1,"scored":1,"iqs":95,"passRate":100,"lowest":95,"highest":95},{"id":"jane@acme.example","name":"Jane Agent","reviews":2,"scored":2,"iqs":73.75,"passRate":50,"lowest":62.5,"highest":85}],"truncated":false}
```

`groupBy` takes `reviewer`, `scorecard` or `workspace` too; `reviewee`, `reviewer` and `scorecard` narrow the reviews counted.

### listDisputes

Every open dispute:

```
zendesk-qa.tools listDisputes -b '{"status":"open"}'
```

```json
{"disputes":[{"disputeId":"8812","status":"open","type":"rating_disagreement","reviewId":"98765","conversationId":"48213","score":62.5,"passed":false,"points":null,"scoringMode":"WEIGHTED","createdAt":"2026-11-17T10:00:00Z","createdBy":{"id":"1001","name":"Jane Agent","avatar":"https://acme.example/jane.png"},"connectionId":"5001","workspaceId":"12345","workspaceName":"Support Team"}],"count":1,"byStatus":{"open":1},"truncated":false}
```

### listCalibrationSessions

Calibration sessions since October in one workspace:

```
zendesk-qa.tools listCalibrationSessions -b '{"fromDate":"2026-10-01","workspaceId":"12345"}'
```

```json
{"sessions":[{"id":"301","title":"November calibration","createdAt":"2026-11-10T08:00:00Z","createdBy":"1003","dueAt":"2026-11-20T17:00:00Z","updatedAt":"2026-11-12T10:00:00Z","workspaceId":"12345","workspaceName":"Support Team","conversations":[{"externalId":"48213","createdAt":"2026-11-10T09:00:00Z","createdBy":"1003","reviews":[{"id":"99001","score":90,"passed":null,"points":null,"comment":"Clear and kind","scoringMode":"WEIGHTED"},{"id":"99002","score":70,"passed":null,"points":null,"comment":"Missed the refund policy","scoringMode":"WEIGHTED"}],"scores":{"reviews":2,"average":80,"lowest":70,"highest":90}}]}],"count":1,"truncated":false}
```

### listCsat

November's CSAT:

```
zendesk-qa.tools listCsat -b '{"fromDate":"2026-11-01","toDate":"2026-11-30"}'
```

```json
{"tickets":[{"agentEmail":"jane@acme.example","agentName":"Jane Agent","conversationSource":"zendesk","conversationUrl":"https://acme.zendesk.com/qa/conversations/48213","csatAnsweredAt":"2026-11-15T14:05:00Z","csatCreatedAt":"2026-11-15T14:00:00Z","csatRawScore":"good","csatScore":"5","customerEmail":"alice@example.com","customerName":"Alice Customer","externalTicketId":"48213","ticketCreatedAt":"2026-11-15T10:30:00Z"}],"count":1,"summary":{"responses":1,"averageScore":5,"byScore":{"5":1}},"truncated":false}
```

### listAutoqa

November's AutoQA ratings, latest review per conversation, with averages by category:

```
zendesk-qa.tools listAutoqa -b '{"kind":"ratings","fromDate":"2026-11-01","toDate":"2026-11-30","latestOnly":true}'
```

```json
{"kind":"ratings","rows":[{"accountId":"100","autoqaRatingId":"550e8400-e29b-41d4-a716-446655440123","autoqaReviewId":"550e8400-e29b-41d4-a716-446655440456","categoryDisplayName":"Tone","connectionId":"300","conversationCreatedAt":"2026-11-15T14:20:00Z","createdAt":"2026-11-16T09:00:00Z","evaluated":true,"externalTicketId":"48213","isCritical":false,"ratingCategoryId":"10","ratingCategoryName":"Tone","ratingMax":100,"revieweeEmail":"jane@acme.example","revieweeExternalId":"381992","revieweeName":"Jane Agent","rootCauseCodes":[],"rootCauses":[],"score":85,"scorecardId":"50","scorecardName":"AutoQA","updatedAt":"2026-11-16T09:30:00Z","weight":1,"workspaceId":"12345","workspaceName":"Support Team"}],"count":1,"byCategory":[{"ratingCategoryId":"10","name":"Tone","ratings":1,"evaluated":1,"critical":0,"averageScore":85,"ratingMax":100}],"truncated":false}
```

When `truncated` is true and `nextCursor` is set, call again with `"cursor": "<nextCursor>"`.

### searchConversations

A customer's conversations:

```
zendesk-qa.tools searchConversations -b '{"customerEmail":"alice@example.com"}'
```

```json
{"count":1,"conversations":[{"externalId":"48213","externalLink":"https://acme.zendesk.com/agent/tickets/48213"}]}
```

### getQuizzes

Every quiz with the leaderboard (`{"quizId":"5001"}` gives one quiz's overview and responses):

```
zendesk-qa.tools getQuizzes -b '{}'
```

```json
{"quizzes":[{"authorId":"1003","authorName":"Lee Manager","averageScorePercentage":"78","id":"5001","name":"Refund policy","numberOfParticipants":"25","publishedDate":"2026-11-01T00:00:00Z","status":"PUBLISHED"}],"leaderboard":[{"averageScorePercentage":"92","id":"1001","name":"Jane Agent","quizzesTaken":"5","ranking":"1","requesterCanManageAnyQuiz":true}]}
```

### importTickets

An agent and one solved ticket with two comments, from another help desk:

```
zendesk-qa.tools importTickets -b '{"users":[{"email":"jane@acme.example","name":"Jane Agent"}],"tickets":[{"id":"HD-1042","subject":"Refund for a double charge","assigneeEmail":"jane@acme.example","assigneeName":"Jane Agent","customerEmail":"alice@example.com","customerName":"Alice Customer","status":"solved","created":"2026-11-15T10:30:00Z","updated":"2026-11-15T14:20:00Z","url":"https://help.acme.example/tickets/1042","tags":["billing"],"comments":[{"id":"c1","comment":"I was charged twice.","authorEmail":"alice@example.com","authorName":"Alice Customer","authorIsNotClient":false,"public":true,"created":"2026-11-15T10:30:00Z"},{"id":"c2","comment":"Refunded the second charge, sorry!","authorEmail":"jane@acme.example","authorName":"Jane Agent","authorIsNotClient":true,"public":true,"created":"2026-11-15T14:20:00Z"}]}]}'
```

```json
{"importedUsers":1,"importedTickets":1,"ticketIds":["HD-1042"],"requests":2}
```

### getImportedTicket

The ticket imported above:

```
zendesk-qa.tools getImportedTicket -b '{"externalId":"HD-1042"}'
```

```json
{"externalId":"HD-1042","found":true,"ticket":{"assigneeEmail":"jane@acme.example","assigneeName":"Jane Agent","comments":[{"authorEmail":"alice@example.com","authorName":"Alice Customer","comment":"I was charged twice.","created":"2026-11-15T10:30:00Z","externalId":"c1","imported":"2026-11-16T08:00:00Z","internalId":0,"public":true}],"created":"2026-11-15T10:30:00Z","customerEmail":"alice@example.com","customerName":"Alice Customer","externalId":"HD-1042","imported":"2026-11-16T08:00:00Z","internalId":98765,"status":"solved","subject":"Refund for a double charge","tags":["billing"],"updated":"2026-11-15T14:20:00Z","url":"https://help.acme.example/tickets/1042"}}
```

A ticket that is not there answers `{"externalId":"HD-9999","found":false}`.

### deleteImportedTickets

Remove two imported tickets:

```
zendesk-qa.tools deleteImportedTickets -b '{"externalIds":["HD-1042","HD-1043"]}'
```

```json
{"deleted":["HD-1042","HD-1043"],"count":2}
```
