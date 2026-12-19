---
name: sell-crm
description: "How to use the zendesk-sell connector: look up users, pipelines and stages; find leads, contacts and deals by email, name, owner or stage; read one with its notes, open tasks, calls and deals; create, update or find-or-create records; move deals between stages (won, lost with a reason); add notes, create and complete tasks, log calls, and list overdue tasks, with worked request/response examples for getAccount, findRecords, getRecord, saveRecord, moveDeal, addNote, saveTask, logCall and findActivity. Use before working with Zendesk Sell (formerly Base CRM) through mesher, or when syncing people and deals into or out of it."
---

# Zendesk Sell

| You want | Call | Read from the answer |
|---|---|---|
| Users, pipelines with their stages, loss reasons, call outcomes | `getAccount` | `me.id`, `users[]`, `pipelines[].stages[]`, `lossReasons[]`, `callOutcomes[]` |
| A contact by email, leads by status, deals by owner or stage | `findRecords` | `records[]` (Sell's own attributes), `more` |
| Everything about one lead, contact or deal | `getRecord` | `record`, `notes`, `openTasks`, `calls`, `deals`, `stage`, `contact` |
| To add a person, company, lead or deal | `saveRecord` with `fields` | `action: "created"`, `record.id` |
| Find-or-create (a contact by email, a lead by an external id) | `saveRecord` with `match` and `fields` | `action`: `created`, `updated` or `found` |
| To change a record | `saveRecord` with `id` and `fields` | `action: "updated"` |
| To win, lose or advance a deal | `moveDeal` | `moved`, `from`, `to`, `lossReason` |
| To write down what happened | `addNote` | `note.id` |
| A to-do, or to complete or reassign one | `saveTask` | `action`, `task.id` |
| To record a phone call made outside Sell | `logCall` | `call.id`, `outcome` |
| My overdue tasks, a deal's notes, a contact's calls | `findActivity` | `items[]`, `more` |

- **Start with `getAccount`** when you need ids: users (for owners),
  pipelines and their stages (each with `category`: `incoming`,
  `in_progress`, `won`, `lost`, `unqualified`), loss reasons and call
  outcomes. `include` narrows it, such as `["pipelines"]`.
- **Sell's own names.** Records come back as Sell gives them, with Sell's
  snake_case attributes (`first_name`, `owner_id`, `stage_id`,
  `custom_fields`…). `filters`, `match` and `fields` take those same names,
  and the connector refuses a name the kind does not have before anything
  is sent, listing the ones it takes.
- **Kinds.** A lead is someone not yet qualified (`last_name` or
  `organization_name`). A contact is a person (`last_name`, optionally
  `contact_id`: their organization) or an organization
  (`is_organization: true` and `name`, set on create only). A deal needs a
  `name` and a primary `contact_id`, so create or find the contact first;
  `value` is best sent as a string with two decimals (`"25000.00"`).
- **Filters match exactly** (all of them, or any with `any: true`): an
  email, a name, a status. `owner` takes `me`, a user id, an email or a
  name; `stage` (deals) takes a stage's name, category or id, and needs
  `pipeline` when several pipelines have a stage of that name. Custom
  fields filter only when marked filterable in Sell's settings. Pages
  hold up to 100 records (`perPage`); `more: true` means ask for `page + 1`.
- **Find-or-create.** `saveRecord` with `match` looks the record up first:
  none creates it from `fields` plus `match`'s plain values and custom
  fields (so it is found next time); one is updated with `fields`
  (`updateExisting: false`, or no `fields`, leaves it as it is and answers
  `found`); several is an error listing their ids, so save one by `id`.
- **Tags replace.** `fields.tags` sets the record's whole tag list: read
  the record and send the old tags with the new ones to add one.
- **Moving deals.** `moveDeal` looks the stage up in the deal's own
  pipeline unless `pipeline` names another; `stage` may be a category, so
  `"won"` and `"lost"` work in any pipeline. `lossReason` (name or id)
  goes with a lost stage only. A deal already in the stage is not touched
  (`moved: false`).
- **Activity.** Notes go on leads, contacts and deals; tasks too, or float
  free; calls belong to a lead or contact, with deals in `dealIds`.
  Dates are ISO 8601 (`2026-12-22T17:00:00Z`); a task's `remindAt` must
  be before its `dueDate`. `findActivity` sorts notes newest first and
  tasks soonest due first.
- **Errors** quote Sell: `Zendesk Sell answered 422: last_name: can't be
  blank (blank)` names the attribute that is wrong; 401 means the token is
  missing, wrong or revoked; 429 means Sell's limit of 10 requests a
  second per token. A record you cannot see answers 404 or 403.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`zendesk-sell.tools` for `mesher zendesk-sell tools`.

### getAccount

```
zendesk-sell.tools getAccount -b '{}'
```

```json
{"me":{"id":501,"name":"Jo Park","email":"jo@acme.example","role":"admin","status":"active"},"users":[{"id":502,"name":"Ana Ruiz","email":"ana@acme.example","role":"user","status":"active"},{"id":501,"name":"Jo Park","email":"jo@acme.example","role":"admin","status":"active"}],"pipelines":[{"id":1,"name":"Sales Pipeline","disabled":false,"stages":[{"id":31,"name":"Incoming","category":"incoming","pipelineId":1,"position":1,"likelihood":10,"active":true},{"id":32,"name":"Qualified","category":"in_progress","pipelineId":1,"position":2,"likelihood":25,"active":true},{"id":35,"name":"Won","category":"won","pipelineId":1,"position":5,"active":false},{"id":36,"name":"Lost","category":"lost","pipelineId":1,"position":6,"active":false}]}],"lossReasons":[{"id":71,"name":"Price"},{"id":72,"name":"Went with a competitor"}],"callOutcomes":[{"id":3,"name":"Interested"},{"id":4,"name":"Left voicemail"}]}
```

### findRecords

My deals in the Qualified stage, largest first:

```
zendesk-sell.tools findRecords -b '{"type":"deal","owner":"me","stage":"Qualified","sortBy":"value:desc"}'
```

```json
{"type":"deal","records":[{"id":9001,"name":"Acme – 50 seats","contact_id":4011,"organization_id":4010,"owner_id":501,"value":"25000.00","currency":"USD","hot":true,"stage_id":32,"estimated_close_date":"2027-01-31","tags":["q1"],"created_at":"2026-11-20T10:00:00Z","updated_at":"2026-12-10T11:00:00Z"}],"page":1,"more":false}
```

A contact by email: `{"type":"contact","filters":{"email":"jane@acme.example"}}`;
leads from one city: `{"type":"lead","filters":{"address":{"city":"Berlin"}}}`.

### getRecord

```
zendesk-sell.tools getRecord -b '{"type":"deal","id":9001,"limit":5}'
```

```json
{"type":"deal","record":{"id":9001,"name":"Acme – 50 seats","contact_id":4011,"stage_id":32,"value":"25000.00","currency":"USD","owner_id":501},"notes":[{"id":551,"resource_type":"deal","resource_id":9001,"content":"Jane wants a security review before signing.","is_important":true,"created_at":"2026-12-18T16:45:00Z"}],"openTasks":[{"id":881,"content":"Send the security questionnaire","due_date":"2026-12-22T17:00:00Z","completed":false,"owner_id":501}],"stage":{"id":32,"name":"Qualified","category":"in_progress","pipelineId":1,"position":2,"likelihood":25,"active":true},"contact":{"id":4011,"name":"Jane Doe","first_name":"Jane","last_name":"Doe","email":"jane@acme.example","title":"CTO","contact_id":4010}}
```

A contact answers `notes`, `openTasks`, `calls` and `deals`; a lead
`notes`, `openTasks` and `calls`. `"related": false` gives the record alone.

### saveRecord

Find Jane by email, or create her:

```
zendesk-sell.tools saveRecord -b '{"type":"contact","match":{"email":"jane@acme.example"},"fields":{"first_name":"Jane","last_name":"Doe","title":"CTO","contact_id":4010}}'
```

```json
{"action":"created","type":"contact","record":{"id":4011,"is_organization":false,"name":"Jane Doe","first_name":"Jane","last_name":"Doe","title":"CTO","email":"jane@acme.example","contact_id":4010,"owner_id":501,"tags":[],"custom_fields":{},"created_at":"2026-12-19T09:00:00Z","updated_at":"2026-12-19T09:00:00Z"}}
```

Then a deal with her:

```
zendesk-sell.tools saveRecord -b '{"type":"deal","fields":{"name":"Acme – 50 seats","contact_id":4011,"value":"25000.00","currency":"USD","estimated_close_date":"2027-01-31"}}'
```

```json
{"action":"created","type":"deal","record":{"id":9001,"name":"Acme – 50 seats","contact_id":4011,"organization_id":4010,"owner_id":501,"value":"25000.00","currency":"USD","hot":false,"stage_id":31,"estimated_close_date":"2027-01-31","tags":[]}}
```

Several matches answer an error such as `2 contacts match: 4011 (Jane
Doe), 4019 (Jane Doe); save one by its id`.

### moveDeal

```
zendesk-sell.tools moveDeal -b '{"dealId":9001,"stage":"lost","lossReason":"Price"}'
```

```json
{"moved":true,"deal":{"id":9001,"name":"Acme – 50 seats","stage_id":36,"loss_reason_id":71,"last_stage_change_at":"2026-12-19T09:05:00Z"},"from":{"id":32,"name":"Qualified","category":"in_progress","pipelineId":1,"position":2,"likelihood":25,"active":true},"to":{"id":36,"name":"Lost","category":"lost","pipelineId":1,"position":6,"active":false},"lossReason":{"id":71,"name":"Price"}}
```

An unknown stage lists the pipeline's stages: `no stage in pipeline 1 is
named "Closing"; there are "Incoming", "Qualified", "Quote", "Closure",
"Won", "Lost", "Unqualified"`.

### addNote

```
zendesk-sell.tools addNote -b '{"type":"deal","id":9001,"content":"Jane wants a security review before signing.","important":true}'
```

```json
{"note":{"id":551,"creator_id":501,"resource_type":"deal","resource_id":9001,"content":"Jane wants a security review before signing.","is_important":true,"type":"regular","tags":[],"created_at":"2026-12-18T16:45:00Z","updated_at":"2026-12-18T16:45:00Z"}}
```

### saveTask

Create one for Ana:

```
zendesk-sell.tools saveTask -b '{"type":"deal","id":9001,"content":"Send the security questionnaire","dueDate":"2026-12-22T17:00:00Z","owner":"ana@acme.example"}'
```

```json
{"action":"created","task":{"id":881,"creator_id":501,"owner_id":502,"resource_type":"deal","resource_id":9001,"content":"Send the security questionnaire","due_date":"2026-12-22T17:00:00Z","completed":false,"overdue":false}}
```

Complete it: `{"taskId":881,"completed":true}` answers
`{"action":"updated","task":{"id":881,…,"completed":true,"completed_at":"2026-12-21T10:00:00Z"}}`.

### logCall

```
zendesk-sell.tools logCall -b '{"phoneNumber":"+1 415 555 0100","type":"contact","id":4011,"madeAt":"2026-12-18T15:00:00Z","duration":540,"outcome":"Interested","summary":"Walked through pricing; follow up Monday.","dealIds":[9001]}'
```

```json
{"call":{"id":661,"user_id":501,"resource_type":"contact","resource_id":4011,"phone_number":"+1 415 555 0100","incoming":false,"missed":false,"duration":540,"made_at":"2026-12-18T15:00:00Z","outcome_id":3,"summary":"Walked through pricing; follow up Monday.","associated_deal_ids":[9001]},"outcome":{"id":3,"name":"Interested"}}
```

### findActivity

```
zendesk-sell.tools findActivity -b '{"kind":"tasks","owner":"me","overdue":true}'
```

```json
{"kind":"tasks","items":[{"id":881,"owner_id":501,"resource_type":"deal","resource_id":9001,"content":"Send the security questionnaire","due_date":"2026-12-15T17:00:00Z","completed":false,"overdue":true}],"page":1,"more":false}
```

A deal's notes: `{"kind":"notes","type":"deal","id":9001}`; notes that
mention pricing: `{"kind":"notes","q":"pricing"}`; a contact's calls:
`{"kind":"calls","type":"contact","id":4011}`.
