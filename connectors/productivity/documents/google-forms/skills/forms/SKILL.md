---
name: forms
description: "How to use the google-forms connector: create a Google Form with its questions in one call, read it, add, change and delete questions by id or title, publish or close it, and read its responses keyed by question title, with worked request/response examples for createForm, getForm, addQuestions, updateFormInfo, updateQuestion, deleteQuestion, publishForm and getResponses. Use before building a survey, quiz-like questionnaire, sign-up or feedback form in Google Forms through mesher, or when reading or summarising its responses in a workflow."
---

# Google Forms

| You want | Call | Read from the answer |
|---|---|---|
| A new form with its questions | `createForm` with `title`, `questions` (and `publish: true` to open it now) | `formId`, `responderUri`, `questions[].id` |
| A form's questions, links and state | `getForm` | `questions`, `responderUri`, `published` |
| More questions at the end | `addQuestions` | `added[].id` |
| A new title or description | `updateFormInfo` | the form |
| A question reworded, required, or with new choices | `updateQuestion` with `question` (id or title) | `question` |
| A question gone | `deleteQuestion` with `question` (id or title) | `deleted` |
| The form open, closed or unpublished | `publishForm` | `published`, `acceptingResponses` |
| What people answered | `getResponses` (with `since` for the new ones) | `responses[].answers` by question title |

- **Question types.** Give each question a simple `type`: `text` (one
  line), `paragraph`, `multipleChoice` (one answer), `checkboxes` (several),
  `dropdown`, `scale`, `date` or `time`. Choice types need `options`; a
  `scale` takes `low` and `high` (default 1 to 5; low below high) and
  `lowLabel`/`highLabel`. `required` defaults to false. Every
  question is checked before anything is sent, so a bad one creates nothing.
- **Publishing.** Forms made through the API start unpublished: nobody can
  respond until the form is published. `createForm` leaves it unpublished
  unless `publish: true`, and publishes only once its questions are on it.
  `publishForm` with `published: true` opens it; add
  `acceptingResponses: false` to show it closed while it stays published;
  `published: false` unpublishes it. Legacy forms (made before publishing
  existed) have no `published` field and cannot be published through the API.
- **Sharing.** `responderUri` is the link to send. Who may open it (anyone
  with the link, or only your organisation or named people) follows the
  form's sharing in Google Drive, which these tools leave alone; a Drive
  connector changes it. Deleting the whole form is a Drive operation too.
- **Finding a question.** `question` takes the item id from `getForm`
  (`questions[].id`), the question id, or the title in any case. A title
  that matches nothing is refused with the form's questions; one that
  matches several is refused with their ids: pass one of them.
- **Changing choices.** `updateQuestion` `options` replaces every choice
  (an "Other:" box too) and keeps the question's type and shuffle setting.
  A question's type cannot change: delete it and add a new one. Grids,
  ratings and file uploads are read (`type` `grid`, `checkboxGrid`,
  `rating`, `fileUpload`) but made in Google Forms itself.
- **Responses.** `answers` are keyed by question title in form order, each
  as text: several checkbox choices joined by ", ", a scale as its number, a
  date as `YYYY-MM-DD`, a time as `HH:MM`, a grid row under `"grid [row]"`, an
  uploaded file as `name (Drive file id)`. A repeated or blank title gets the
  question id after it. One call answers up to 5000 responses; with
  `nextPageToken`, call again with it as `pageToken` (and the same `since`).
  `since` is RFC 3339 in UTC, such as `2026-12-01T00:00:00Z`: store the time
  of your last read to fetch only new responses.
- **Errors.** A refused call comes back as a tool error quoting Google, such
  as `Google Forms answered 404: Requested entity was not found.` (a wrong
  form id, or a form the user cannot open) or `Google Forms answered 403:
  Request had insufficient authentication scopes.` (sign in again and grant
  both scopes). `Google Forms API has not been used in project …` means the
  admin must enable the API in the OAuth client's Google Cloud project.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`google-forms.tools` for `mesher google-forms tools`.

### createForm

```
google-forms.tools createForm -b '{"title":"Team lunch","description":"Pick a day and tell us how the last one went.","questions":[{"type":"multipleChoice","title":"Which day suits you?","options":["Monday","Wednesday","Friday"],"required":true},{"type":"scale","title":"How was the last lunch?","low":1,"high":5,"lowLabel":"Poor","highLabel":"Excellent"},{"type":"paragraph","title":"Anything else?"}],"publish":true}'
```

```json
{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","title":"Team lunch","description":"Pick a day and tell us how the last one went.","documentTitle":"Team lunch","responderUri":"https://docs.google.com/forms/d/e/1FAIpQLSf3vX9bQ2mK8rT5yW1nZ7cJ4hL6pD0aE/viewform","published":true,"acceptingResponses":true,"questions":[{"id":"4c1e9b2a","title":"Which day suits you?","type":"multipleChoice","required":true,"options":["Monday","Wednesday","Friday"]},{"id":"1d7f03e5","title":"How was the last lunch?","type":"scale","required":false,"low":1,"high":5,"lowLabel":"Poor","highLabel":"Excellent"},{"id":"6a2b8c41","title":"Anything else?","type":"paragraph","required":false}]}
```

Without `publish`, the same answer has `"published":false,"acceptingResponses":false`.

### getForm

```
google-forms.tools getForm -b '{"formId":"https://docs.google.com/forms/d/1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ/edit"}'
```

```json
{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","title":"Team lunch","description":"Pick a day and tell us how the last one went.","documentTitle":"Team lunch","responderUri":"https://docs.google.com/forms/d/e/1FAIpQLSf3vX9bQ2mK8rT5yW1nZ7cJ4hL6pD0aE/viewform","published":true,"acceptingResponses":true,"questions":[{"id":"4c1e9b2a","title":"Which day suits you?","type":"multipleChoice","required":true,"options":["Monday","Wednesday","Friday"]},{"id":"1d7f03e5","title":"How was the last lunch?","type":"scale","required":false,"low":1,"high":5,"lowLabel":"Poor","highLabel":"Excellent"},{"id":"6a2b8c41","title":"Anything else?","type":"paragraph","required":false}]}
```

### addQuestions

```
google-forms.tools addQuestions -b '{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","questions":[{"type":"checkboxes","title":"Dietary needs","options":["Vegetarian","Vegan","Gluten-free"]},{"type":"date","title":"Earliest date you can make","required":true}]}'
```

```json
{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","added":[{"id":"2e9d4f70","title":"Dietary needs","type":"checkboxes","required":false,"options":["Vegetarian","Vegan","Gluten-free"]},{"id":"7b3a1c58","title":"Earliest date you can make","type":"date","required":true}]}
```

### updateFormInfo

```
google-forms.tools updateFormInfo -b '{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","title":"Team lunch: March","description":"Vote by Friday."}'
```

```json
{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","title":"Team lunch: March","description":"Vote by Friday.","documentTitle":"Team lunch","responderUri":"https://docs.google.com/forms/d/e/1FAIpQLSf3vX9bQ2mK8rT5yW1nZ7cJ4hL6pD0aE/viewform","published":true,"acceptingResponses":true,"questions":[{"id":"4c1e9b2a","title":"Which day suits you?","type":"multipleChoice","required":true,"options":["Monday","Wednesday","Friday"]}]}
```

(`questions` lists every question; cut short here.) The Drive file keeps
its name (`documentTitle`).

### updateQuestion

```
google-forms.tools updateQuestion -b '{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","question":"which day suits you?","options":["Monday","Tuesday","Thursday"],"required":true}'
```

```json
{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","question":{"id":"4c1e9b2a","title":"Which day suits you?","type":"multipleChoice","required":true,"options":["Monday","Tuesday","Thursday"]}}
```

### deleteQuestion

```
google-forms.tools deleteQuestion -b '{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","question":"6a2b8c41"}'
```

```json
{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","deleted":"6a2b8c41","title":"Anything else?"}
```

### publishForm

```
google-forms.tools publishForm -b '{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","published":true,"acceptingResponses":false}'
```

```json
{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","published":true,"acceptingResponses":false}
```

The form stays online but shows that it takes no more responses.

### getResponses

```
google-forms.tools getResponses -b '{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","since":"2026-12-01T00:00:00Z","pageSize":2}'
```

```json
{"formId":"1FAIpQLSdXkq0n2-mR7bY3kXcVq9tL0eW8uJm4hZ5aNpQ","responses":[{"responseId":"ACYDBNj8kX2","submittedAt":"2026-12-02T09:14:31.208Z","answers":{"Which day suits you?":"Wednesday","How was the last lunch?":"4","Dietary needs":"Vegetarian, Gluten-free","Anything else?":"More vegetarian options, please."}},{"responseId":"ACYDBNh3Lq7","submittedAt":"2026-12-02T11:40:02.517Z","respondentEmail":"sam@example.com","answers":{"Which day suits you?":"Friday","How was the last lunch?":"5"}}],"nextPageToken":"ACYDBNi0pW"}
```

## In a workflow

Every answer is structured JSON matching the tool's `outputSchema`: pass
`createForm.formId` to the next step and `responderUri` to whoever sends
the invitations; run `getResponses` on a schedule with `since` set to the
last run's time and branch on `responses` being empty; or hand
`responses[].answers` to a model to summarise.
