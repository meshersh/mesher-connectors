---
name: lead-ads
description: "How to use the facebook-lead-ads connector: find your Pages and their lead forms, read a form's questions, pull leads by form or ad (with time filters and paging) or one lead from a webhook's leadgen_id, create, archive and reactivate lead forms, and subscribe your app to a Page's leadgen webhook, with worked request/response examples for listPages, listForms, getLeads, getLead, createForm, setFormStatus and leadWebhook. Use before working with Facebook or Instagram lead ads through mesher, or when syncing leads into a CRM, sheet or email workflow."
---

# Facebook Lead Ads

| You want | Call | Read from the answer |
|---|---|---|
| Your Pages and which forms they have | `listPages` | `pages[].id`, `pages[].forms[].id`, `leadsCount` |
| A form's questions (the keys its answers carry) | `listForms` with `pageId` (and `formId`) | `forms[].questions[].key`, `label`, `options` |
| The leads of a form | `getLeads` with `formId` and `pageId` | `leads[].answers.<key>`, `next` |
| New leads since a time | `getLeads` with `since` | `leads[]` (newest first) |
| The leads one ad brought | `getLeads` with `adId` | `leads[]` |
| The lead a webhook named | `getLead` with `leadId` (`leadgen_id`) and `pageId` (`page_id`) | `answers`, `adName`, `campaignName` |
| A new lead form | `createForm` | `formId`, `questions[].key` |
| To retire or revive a form | `setFormStatus` `ARCHIVED` / `ACTIVE` | `success` |
| Leads pushed to your server as they come | `leadWebhook` with `subscribe: true` | `subscribed`, `apps` |

- **Start with `listPages`.** It lists the Pages the signed-in person (or
  the pasted system user) can manage, `tasks` on each (`ADVERTISE` is needed
  for forms and leads, `MANAGE`, `CREATE_CONTENT` or `MODERATE` for
  webhooks), and each Page's newest forms with their lead counts. A Page
  whose forms cannot be read carries `formsError` with Facebook's reason.
- **Pass `pageId`.** Meta asks for a Page access token for Page work and
  rate-limits user tokens by the app's active users (usually one), so every
  tool given a `pageId` first gets that Page's token and acts with it.
  `listForms`, `createForm`, `setFormStatus` and `leadWebhook` need it;
  `getLeads` and `getLead` work without it but should have it.
- **Answers.** Each lead's `answers` maps a question key to its answer
  (several values joined by `", "`): the key the form gave the question
  (in Ads Manager forms, Facebook's names such as `full_name` and `email`);
  `listForms` shows every key. `fields` keeps every
  value and the question's `label` (one extra call per form; `labels:
  false` skips it). `disclaimers` says which consent boxes were ticked.
  `adId`, `adName`, `adsetName`, `campaignName` are missing for organic
  leads (`isOrganic: true`), Ad Preview tests, or when the person has no
  advertiser access to the ad account.
- **Time and paging.** `since` (inclusive) and `until` (exclusive) take
  Unix seconds or ISO 8601 (`2026-12-01`, `2026-12-01T09:00:00Z`,
  `2026-12-01T10:00+01:00`; UTC without a zone). `getLeads` follows pages up
  to `limit` (default 100, at most 5000); `next` means there are more: pass
  it as `after` with the same form and filters. To sync, keep the newest
  `createdTime` you saw and pass it as `since` next time.
- **Forms.** A standard question needs only its `type` (`FULL_NAME`,
  `EMAIL`, `PHONE`, `CITY`, `ZIP`, `COMPANY_NAME`, `JOB_TITLE`…); a
  `CUSTOM` one needs a `key` and a `label`, and `options` make it multiple
  choice; a standard question without a key gets its type in lower case
  (`EMAIL` → `email`, `PHONE` → `phone`). Give a `privacyPolicyUrl`: a lead
  ad needs one to run. Forms cannot be deleted, only archived
  (`setFormStatus`), and Graph changes nothing else on a form: to change
  questions, archive it and create a new one.
- **Webhooks.** `leadWebhook` with `subscribe: true` subscribes your Meta
  app to the Page's `leadgen` field, keeping the app's other fields. Meta
  then calls the callback URL set in your App Dashboard (Webhooks › Page ›
  leadgen) with `leadgen_id` and `page_id`; read the lead with `getLead`.
  The tool finds your app by the `app_id` input, else the OAuth client id,
  else `appId`.
- **Errors** quote Facebook: `Facebook answered 400: … (code 190)` is an
  expired or wrong token (sign in again), `code 200` or `code 10` a missing
  permission or Page role, `code 100` a bad parameter; `— title: message`
  after it is Meta's own advice.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`facebook-lead-ads.tools` for `mesher facebook-lead-ads tools`.

### listPages

```
facebook-lead-ads.tools listPages -b '{"formsPerPage":5}'
```

```json
{"count":2,"pages":[{"id":"104729381234567","name":"Example Motors","category":"Car dealership","tasks":["ADVERTISE","ANALYZE","CREATE_CONTENT","MESSAGING","MODERATE","MANAGE"],"forms":[{"id":"987654321098765","name":"Test drive – winter","status":"ACTIVE","locale":"EN_US","createdTime":"2026-11-20T10:15:00+0000","leadsCount":214}],"moreForms":false},{"id":"104729381234999","name":"Example Bikes","category":"Bicycle shop","tasks":["ANALYZE"],"formsError":"Facebook answered 403: (#200) The user does not have permission to access this Page's lead forms (code 200)"}]}
```

### listForms

```
facebook-lead-ads.tools listForms -b '{"pageId":"104729381234567","formId":"987654321098765"}'
```

```json
{"pageId":"104729381234567","count":1,"forms":[{"id":"987654321098765","name":"Test drive – winter","status":"ACTIVE","locale":"EN_US","createdTime":"2026-11-20T10:15:00+0000","leadsCount":214,"privacyPolicyUrl":"https://example.com/privacy","followUpActionUrl":"https://example.com/cars","questions":[{"key":"full_name","label":"Full name","type":"FULL_NAME"},{"key":"email","label":"Email","type":"EMAIL"},{"key":"car_model","label":"Which model would you like to drive?","type":"CUSTOM","options":[{"key":"car_model_1","value":"Model 3"},{"key":"car_model_2","value":"Model Y"}]}]}]}
```

Without `formId` it lists every form of the Page (`limit`, `next`/`after`).

### getLeads

```
facebook-lead-ads.tools getLeads -b '{"formId":"987654321098765","pageId":"104729381234567","since":"2026-12-16","limit":2}'
```

```json
{"formId":"987654321098765","count":2,"leads":[{"id":"1209876543210987","createdTime":"2026-12-17T09:30:12+0000","formId":"987654321098765","adId":"120210000000000001","adName":"Winter test drive","adsetId":"120210000000000002","adsetName":"Berlin 25-54","campaignId":"120210000000000003","campaignName":"Test drives Q4","isOrganic":false,"platform":"fb","answers":{"full_name":"Joe Example","email":"joe@example.com","car_model":"Model Y"},"fields":[{"key":"full_name","label":"Full name","values":["Joe Example"]},{"key":"email","label":"Email","values":["joe@example.com"]},{"key":"car_model","label":"Which model would you like to drive?","values":["Model Y"]}],"disclaimers":[{"key":"newsletter","checked":true}]},{"id":"1209876543210988","createdTime":"2026-12-16T18:02:45+0000","formId":"987654321098765","isOrganic":true,"platform":"ig","answers":{"full_name":"Ana Muster","email":"ana@example.org","car_model":"Model 3"},"fields":[{"key":"full_name","label":"Full name","values":["Ana Muster"]},{"key":"email","label":"Email","values":["ana@example.org"]},{"key":"car_model","label":"Which model would you like to drive?","values":["Model 3"]}],"disclaimers":[{"key":"newsletter","checked":false}]}],"next":"QVFIUmx1WTBpMGpJWXprYzVYaVhabEx4"}
```

`next` is there because `limit` stopped it: call again with
`"after":"QVFIUmx1WTBpMGpJWXprYzVYaVhabEx4"`. With `adId` instead of
`formId` it reads one ad's leads (the answer then has `adId`).

### getLead

```
facebook-lead-ads.tools getLead -b '{"leadId":"1209876543210987","pageId":"104729381234567"}'
```

```json
{"id":"1209876543210987","createdTime":"2026-12-17T09:30:12+0000","formId":"987654321098765","adId":"120210000000000001","adName":"Winter test drive","adsetId":"120210000000000002","adsetName":"Berlin 25-54","campaignId":"120210000000000003","campaignName":"Test drives Q4","isOrganic":false,"platform":"fb","answers":{"full_name":"Joe Example","email":"joe@example.com","car_model":"Model Y"},"fields":[{"key":"full_name","label":"Full name","values":["Joe Example"]},{"key":"email","label":"Email","values":["joe@example.com"]},{"key":"car_model","label":"Which model would you like to drive?","values":["Model Y"]}],"disclaimers":[{"key":"newsletter","checked":true}]}
```

### createForm

```
facebook-lead-ads.tools createForm -b '{"pageId":"104729381234567","name":"Test drive – winter","questions":[{"type":"FULL_NAME"},{"type":"EMAIL"},{"type":"PHONE"},{"type":"CUSTOM","key":"car_model","label":"Which model would you like to drive?","options":["Model 3","Model Y"]}],"privacyPolicyUrl":"https://example.com/privacy","locale":"EN_US","thankYouPage":{"title":"Thanks! We will call you within a day.","websiteUrl":"https://example.com/cars","buttonText":"See the cars"}}'
```

```json
{"formId":"987654321098765","pageId":"104729381234567","name":"Test drive – winter","questions":[{"key":"full_name","type":"FULL_NAME"},{"key":"email","type":"EMAIL"},{"key":"phone","type":"PHONE"},{"key":"car_model","type":"CUSTOM","label":"Which model would you like to drive?"}]}
```

Options given as text get keys `<question key>_1`, `_2`…; give
`{"key":"m3","value":"Model 3"}` to choose them. Also: `intro` (a first
screen: `title`, `style` `PARAGRAPH_STYLE` or `LIST_STYLE`, `content`),
`disclaimer` (`body` and consent `checkboxes` with `key`, `text`,
`required`), `followUpActionUrl`, `questionPageHeadline`, `blockOrganic`
(only people shown the ad can send it), `higherIntent` (a review step) and
`trackingParameters`. The thank-you button is `VIEW_WEBSITE` with a
`websiteUrl`, else `NONE`, unless `buttonType` says (`CALL_BUSINESS` with
`businessPhoneNumber`, `DOWNLOAD`, `MESSAGE_BUSINESS`…).

### setFormStatus

```
facebook-lead-ads.tools setFormStatus -b '{"formId":"987654321098765","pageId":"104729381234567","status":"ARCHIVED"}'
```

```json
{"formId":"987654321098765","status":"ARCHIVED","success":true}
```

`"status":"ACTIVE"` brings an archived form back.

### leadWebhook

```
facebook-lead-ads.tools leadWebhook -b '{"pageId":"104729381234567","subscribe":true}'
```

```json
{"pageId":"104729381234567","appId":"1234567890123456","subscribed":true,"changed":true,"fields":["leadgen"],"apps":[{"id":"1234567890123456","name":"Example CRM sync","fields":["leadgen"]}]}
```

Without `subscribe` it only reports; `"subscribe":false` removes `leadgen`
(and takes the app off the Page when it had no other field).

## In a workflow

Every answer is structured JSON matching the tool's `outputSchema`. A
nightly sync: `listPages` → for each `pages[].forms[]` with `leadsCount`,
`getLeads` with `formId`, `pageId` and `since` set to the last run → map
`leads[].answers.email`, `answers.full_name` and `campaignName` into the
CRM. A real-time one: a webhook step receives `leadgen_id` and `page_id`
and passes them to `getLead`.
