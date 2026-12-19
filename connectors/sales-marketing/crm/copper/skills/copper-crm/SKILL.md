---
name: copper-crm
description: "How to use the copper connector: look up users, pipelines and stages, statuses, sources, loss reasons and custom fields; search people, companies, leads, opportunities, tasks and projects by Copper's filters; read one with its custom fields by name, related records and activities; create, update, find-or-create a person by email or upsert a lead; move opportunities between stages and pipelines or mark them won or lost; convert leads; log notes, calls and meetings and search activities, with worked request/response examples for getAccount, findRecords, getRecord, saveRecord, moveOpportunity, convertLead, logActivity and findActivities. Use before working with Copper CRM (formerly ProsperWorks) through mesher, or when syncing people and deals into or out of it."
---

# Copper CRM

| You want | Call | Read from the answer |
|---|---|---|
| Users, pipelines with stages, statuses, sources, loss reasons, activity types, custom fields | `getAccount` | `me.id`, `users[]`, `pipelines[].stages[]`, `lossReasons[]`, `activityTypes[]`, `customFields[]` |
| A person by email, open opportunities in a stage, my open tasks, new leads | `findRecords` | `records[]` (Copper's own fields), `total`, `more` |
| Everything about one record | `getRecord` | `record`, `customFields` (by name), `related.opportunity`/`task`/`company`/`person`, `activities` |
| To add a person, company, lead, opportunity, task or project | `saveRecord` with `fields` | `action: "created"`, `record.id` |
| Find-or-create a person by email, or upsert a lead | `saveRecord` with `match` | `action`: `created`, `updated`, `found` or `upserted` |
| To change a record, complete a task | `saveRecord` with `id` and `fields` | `action: "updated"` |
| To advance, win or lose an opportunity | `moveOpportunity` | `moved`, `from`, `to` |
| To turn a qualified lead into a person (and company and opportunity) | `convertLead` | `person.id`, `company.id`, `opportunity.id` |
| To write down a note, call or meeting | `logActivity` | `activity.id` |
| A record's calls, this week's meetings | `findActivities` | `activities[]` (with `type.name`), `more` |

- **Start with `getAccount`** when you need ids: users (for `assignee_id`),
  pipelines and their stages, lead statuses, customer sources, loss
  reasons, contact types, activity types and custom field definitions.
  `include` narrows it, such as `["pipelines"]`; each section is one request.
- **Copper's own names.** Records come back as Copper gives them, with its
  snake_case fields (`assignee_id`, `pipeline_stage_id`, `emails`,
  `custom_fields`…). `filters` and `fields` take those same names, as
  developer.copper.com lists them; a name Copper does not know is ignored
  or refused by Copper, so check the spelling against the examples here.
- **Dates.** Copper keeps dates as Unix seconds. Every `*_date` key in
  `filters` and `fields` (and `activityDate`, `from`, `to`) takes ISO 8601
  (`2026-12-22`, midnight UTC, or `2026-12-22T17:00:00Z`) or seconds and is
  sent as seconds. An opportunity's `close_date` is the exception: text as
  the account shows it (`1/31/2027`), passed on as given.
- **Searching.** Filters all must match. Ids filter as lists
  (`assignee_ids`, `pipeline_stage_ids`; `-2` means none), opportunity
  `status_ids` are 0 Open, 1 Won, 2 Lost, 3 Abandoned, task `statuses` are
  `Open` and `Completed`. Pages hold up to 200 records (`pageSize`);
  `more: true` means ask for `page + 1`; `total` is Copper's upper bound.
  A search reaches only the first 100,000 records.
- **Records.** Emails are unique among people: creating a second person
  with an email fails, so use `match` by email. A person's `emails` is a
  list of `{email, category}`; a lead's `email` is one such object. An
  opportunity needs `name` and should have `primary_contact_id`; without
  `pipeline_id` and `pipeline_stage_id` Copper puts it in the default
  pipeline's first stage. A task relates to a record by
  `related_resource: {type, id}`; completing it is `status: "Completed"`.
  Updates change only the fields sent; `null` clears one, and `tags` sets
  the whole list. Copper's docs change a person's company only through its
  Related Items API, which this connector does not call.
- **Custom fields** are `custom_fields: [{custom_field_definition_id,
  value}]`; a dropdown's value is the option id. `getRecord` answers them
  by name in `customFields` (with `label`, the option names).
- **Moving opportunities.** `moveOpportunity` finds the stage in the
  opportunity's own pipeline unless `pipeline` names another; `pipeline`
  alone moves to its first stage. `status` is `Won`, `Lost` (with
  `lossReason`, a name or id) or `Abandoned`. An opportunity already there
  is not touched (`moved: false`).
- **Converting leads.** `convertLead` creates the person (and with
  `company`, joins or creates a company; with `opportunity`, creates one in
  the named pipeline and stage) and removes the lead. Without `company`
  Copper uses the lead's company name; `{"name": ""}` makes no company.
- **Activity.** `logActivity` logs a Note unless `type` names another
  enabled user type (Phone Call, Meeting, or the account's own).
  `findActivities` takes user and system type names (Property Changed,
  Pipeline Stage Changed…) and a date range; activities come back newest
  first with `type.name`.
- **Errors** quote Copper: `Copper answered 422: …` says what is wrong;
  401 means the key or its owner's email is wrong (log in again with
  `mesher copper auth login`); 429 means Copper's limit of 180 requests a
  minute. A record you cannot see answers 404 or 403.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`copper.tools` for `mesher copper tools`.

### getAccount

```
copper.tools getAccount -b '{}'
```

```json
{"account":{"id":10049,"name":"Acme Sales","primary_timezone":"America/Los_Angeles","settings":{"setting_team_permissions_enabled":false,"setting_enable_leads":true}},"me":{"id":137658,"name":"Jo Park","email":"jo@acme.example","groups":[{"id":1,"name":"Sales"}]},"users":[{"id":137658,"name":"Jo Park","email":"jo@acme.example"},{"id":137659,"name":"Ana Ruiz","email":"ana@acme.example"}],"pipelines":[{"id":213214,"name":"Sales","type":"opportunity","is_revenue":true,"stages":[{"id":987790,"name":"Qualified","win_probability":5},{"id":987791,"name":"Follow-up","win_probability":10},{"id":987792,"name":"Presentation","win_probability":20},{"id":987793,"name":"Contract Sent","win_probability":40},{"id":987794,"name":"Negotiation","win_probability":80}]},{"id":213215,"name":"Renewals","type":"opportunity","is_revenue":true,"stages":[{"id":987800,"name":"Upcoming","win_probability":50},{"id":987801,"name":"Negotiation","win_probability":80}]}],"leadStatuses":[{"id":208231,"name":"New","order":1,"is_default":true},{"id":208232,"name":"Unqualified","order":2,"is_default":false}],"customerSources":[{"id":331242,"name":"Email"},{"id":331243,"name":"Cold Call"}],"lossReasons":[{"id":75341,"name":"Price"},{"id":75342,"name":"Competitor"}],"contactTypes":[{"id":451490,"name":"Potential Customer"},{"id":451492,"name":"Current Customer"}],"activityTypes":[{"id":0,"category":"user","name":"Note","is_disabled":false,"count_as_interaction":false},{"id":190711,"category":"user","name":"Phone Call","is_disabled":false,"count_as_interaction":true},{"id":190712,"category":"user","name":"Meeting","is_disabled":false,"count_as_interaction":true},{"id":1,"category":"system","name":"Property Changed","is_disabled":false,"count_as_interaction":false}],"customFields":[{"id":100764,"name":"Source detail","data_type":"String","available_on":["person","lead"]},{"id":126240,"name":"Tier","data_type":"Dropdown","available_on":["person","company"],"options":[{"id":167776,"name":"Gold","rank":1},{"id":167777,"name":"Silver","rank":2}]}]}
```

Just your user, the pipelines and activity types: `{"include":["me","pipelines","activityTypes"]}`; the custom field
definitions alone: `{"include":["customFields"]}`.

### findRecords

My open opportunities in the Presentation stage, largest first:

```
copper.tools findRecords -b '{"type":"opportunity","filters":{"pipeline_stage_ids":[987792],"assignee_ids":[137658],"status_ids":[0]},"sortBy":"monetary_value","sortDirection":"desc"}'
```

```json
{"type":"opportunity","page":1,"pageSize":20,"more":false,"records":[{"id":4956209,"name":"Acme - 50 seats","assignee_id":137658,"close_date":"1/31/2027","company_id":13349319,"company_name":"Acme","customer_source_id":331242,"details":null,"loss_reason_id":null,"pipeline_id":213214,"pipeline_stage_id":987792,"pipeline_type":"opportunity","primary_contact_id":27140359,"priority":"High","status":"Open","tags":["q1"],"interaction_count":3,"monetary_value":25000,"monetary_unit":"USD","win_probability":20,"date_last_contacted":1798490000,"date_created":1798210000,"date_modified":1798490000,"custom_fields":[]}],"total":1}
```

More searches:

- A person by email: `{"type":"person","filters":{"emails":["jane@acme.example"]}}`
- Open tasks due by the end of the year: `{"type":"task","filters":{"statuses":["Open"],"maximum_due_date":"2026-12-31"},"sortBy":"due_date"}`
- Leads created this month, second page of 50: `{"type":"lead","filters":{"minimum_created_date":"2026-12-01T00:00:00Z"},"page":2,"pageSize":50}`

### getRecord

```
copper.tools getRecord -b '{"type":"person","id":27140359,"activities":5}'
```

```json
{"type":"person","customFields":[{"id":100764,"name":"Source detail","type":"String","value":"Webinar"},{"id":126240,"name":"Tier","type":"Dropdown","value":167776,"label":"Gold"}],"related":{"company":[{"id":13349319,"name":"Acme","email_domain":"acme.example","assignee_id":137658}],"opportunity":[{"id":4956209,"name":"Acme - 50 seats","assignee_id":137658,"close_date":"1/31/2027","company_id":13349319,"company_name":"Acme","customer_source_id":331242,"details":null,"loss_reason_id":null,"pipeline_id":213214,"pipeline_stage_id":987792,"pipeline_type":"opportunity","primary_contact_id":27140359,"priority":"High","status":"Open","tags":["q1"],"interaction_count":3,"monetary_value":25000,"monetary_unit":"USD","win_probability":20,"date_last_contacted":1798490000,"date_created":1798210000,"date_modified":1798490000,"custom_fields":[]}],"task":[{"id":81449125,"name":"Send the security questionnaire","related_resource":{"id":4956209,"type":"opportunity"},"assignee_id":137658,"due_date":1798563600,"reminder_date":null,"completed_date":null,"priority":"High","status":"Open","details":null,"tags":[],"custom_fields":[],"date_created":1798500100,"date_modified":1798500100}]},"activities":[{"id":3064242278,"parent":{"id":27140359,"type":"person"},"type":{"id":190711,"category":"user","name":"Phone Call"},"user_id":137658,"details":"Demo call: wants SSO before signing.","activity_date":1798490000,"old_value":null,"new_value":null,"date_created":1798490100,"date_modified":1798490100}],"record":{"id":27140359,"name":"Jane Doe","prefix":null,"first_name":"Jane","middle_name":null,"last_name":"Doe","suffix":null,"address":{"street":"1 Market St","city":"San Francisco","state":"CA","postal_code":"94105","country":"US"},"assignee_id":137658,"company_id":13349319,"company_name":"Acme","contact_type_id":451492,"details":null,"emails":[{"email":"jane@acme.example","category":"work"}],"phone_numbers":[{"number":"+1 415 555 0100","category":"mobile"}],"socials":[],"tags":["vip"],"title":"CTO","websites":[],"custom_fields":[{"custom_field_definition_id":100764,"value":"Webinar"},{"custom_field_definition_id":126240,"value":167776}],"date_created":1798200000,"date_modified":1798500000,"interaction_count":4}}
```

A person by email: `{"type":"person","email":"jane@acme.example"}`; an opportunity alone:
`{"type":"opportunity","id":4956209,"related":false,"activities":0}`. Leads have no related records.

### saveRecord

Find Jane by email, or create her (with that email):

```
copper.tools saveRecord -b '{"type":"person","match":{"field":"email","value":"jane@acme.example"},"fields":{"name":"Jane Doe","title":"CTO","phone_numbers":[{"number":"+1 415 555 0100","category":"mobile"}]}}'
```

```json
{"type":"person","action":"created","record":{"id":27140359,"name":"Jane Doe","prefix":null,"first_name":"Jane","middle_name":null,"last_name":"Doe","suffix":null,"address":{"street":"1 Market St","city":"San Francisco","state":"CA","postal_code":"94105","country":"US"},"assignee_id":137658,"company_id":13349319,"company_name":"Acme","contact_type_id":451492,"details":null,"emails":[{"email":"jane@acme.example","category":"work"}],"phone_numbers":[{"number":"+1 415 555 0100","category":"mobile"}],"socials":[],"tags":["vip"],"title":"CTO","websites":[],"custom_fields":[{"custom_field_definition_id":100764,"value":"Webinar"},{"custom_field_definition_id":126240,"value":167776}],"date_created":1798200000,"date_modified":1798500000,"interaction_count":4}}
```

More saves:

- An opportunity with her: `{"type":"opportunity","fields":{"name":"Acme - 50 seats","primary_contact_id":27140359,"pipeline_id":213214,"monetary_value":25000,"close_date":"1/31/2027"}}`
- A task on it: `{"type":"task","fields":{"name":"Send the security questionnaire","related_resource":{"type":"opportunity","id":4956209},"due_date":"2026-12-22T17:00:00Z","priority":"High"}}`
- Complete the task: `{"type":"task","id":81449125,"fields":{"status":"Completed"}}`
- Upsert a lead by email: `{"type":"lead","match":{"field":"email","value":"sam@globex.example"},"fields":{"name":"Sam Lee","email":{"email":"sam@globex.example","category":"work"},"company_name":"Globex","tags":["webinar"]}}`

An existing person found by email is updated with `fields` (`action:
"updated"`), or answered as it is when there are none (`"found"`). A
lead upsert answers `"upserted"`; several leads matching is Copper's 422
with their ids.

### moveOpportunity

```
copper.tools moveOpportunity -b '{"id":4956209,"stage":"Contract Sent"}'
```

```json
{"moved":true,"from":{"pipelineId":213214,"stageId":987792,"status":"Open"},"to":{"pipelineId":213214,"stageId":987793,"status":"Open","pipeline":"Sales","stage":"Contract Sent"},"opportunity":{"id":4956209,"name":"Acme - 50 seats","assignee_id":137658,"close_date":"1/31/2027","company_id":13349319,"company_name":"Acme","customer_source_id":331242,"details":null,"loss_reason_id":null,"pipeline_id":213214,"pipeline_stage_id":987793,"pipeline_type":"opportunity","primary_contact_id":27140359,"priority":"High","status":"Open","tags":["q1"],"interaction_count":3,"monetary_value":25000,"monetary_unit":"USD","win_probability":40,"date_last_contacted":1798490000,"date_created":1798210000,"date_modified":1798580000,"custom_fields":[]}}
```

More moves:

- Lost on price: `{"id":4956209,"status":"Lost","lossReason":"Price"}`
- Into another pipeline's stage: `{"id":4956209,"pipeline":"Renewals","stage":"Negotiation"}`
- Won: `{"id":4956209,"status":"Won"}`

A stage name that is not in the pipeline answers an error listing the
stages there, such as `no stage "Demo"; there is: Qualified (987790), …`.

### convertLead

Convert Sam's lead into a person at Globex, with an opportunity in Sales > Qualified:

```
copper.tools convertLead -b '{"id":8982702,"company":{"name":"Globex","exactMatch":true},"opportunity":{"name":"Globex - pilot","pipeline":"Sales","stage":"Qualified","monetaryValue":12000}}'
```

```json
{"person":{"id":27140400,"first_name":"Sam","last_name":"Lee","assignee_id":137658,"contact_type_id":451492,"emails":[{"email":"sam@globex.example","category":"work"}],"tags":["webinar"],"title":"Head of Ops","date_created":1798200000,"date_modified":1798500000,"name":"Sam Lee","company_id":13349400,"company_name":"Globex"},"company":{"id":13349400,"name":"Globex","assignee_id":137658,"email_domain":"globex.example","date_created":1798580000,"date_modified":1798580000},"opportunity":{"id":4956300,"name":"Globex - pilot","company_id":13349400,"primary_contact_id":27140400,"pipeline_id":213214,"pipeline_stage_id":987790,"monetary_value":12000,"status":"Open","date_created":1798580000,"date_modified":1798580000},"leadId":8982702}
```

Convert with no company, as another user's contact:
`{"id":8982702,"person":{"contactTypeId":451490,"assigneeId":137659},"company":{"name":""}}`. A stage name in several pipelines needs `pipeline`.

### logActivity

A note on the opportunity:

```
copper.tools logActivity -b '{"parent":{"type":"opportunity","id":4956209},"details":"Security review booked for Monday."}'
```

```json
{"activity":{"id":3064242301,"parent":{"id":4956209,"type":"opportunity"},"type":{"id":0,"category":"user","name":"Note"},"user_id":137658,"details":"Security review booked for Monday.","activity_date":1798500000,"old_value":null,"new_value":null,"date_created":1798500000,"date_modified":1798500000}}
```

A call with Jane yesterday: `{"parent":{"type":"person","id":27140359},"type":"Phone Call","details":"Demo call: wants SSO before signing.","activityDate":"2026-12-18T15:00:00Z"}` (the answer's
`type.name` is `Phone Call`). A disabled or unknown type answers an error
listing the enabled ones.

### findActivities

Jane's calls and meetings:

```
copper.tools findActivities -b '{"parent":{"type":"person","id":27140359},"types":["Phone Call","Meeting"]}'
```

```json
{"page":1,"pageSize":20,"more":false,"activities":[{"id":3064242278,"parent":{"id":27140359,"type":"person"},"type":{"id":190711,"category":"user","name":"Phone Call"},"user_id":137658,"details":"Demo call: wants SSO before signing.","activity_date":1798490000,"old_value":null,"new_value":null,"date_created":1798490100,"date_modified":1798490100}]}
```

Every call logged this week: `{"types":["Phone Call"],"from":"2026-12-14","to":"2026-12-20T23:59:59Z","pageSize":100}`.
