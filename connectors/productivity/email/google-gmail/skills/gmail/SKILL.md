---
name: gmail
description: "How to use the google-gmail connector: which tool to call to search and read mail, send, reply, reply to all and forward (with attachments), keep drafts for review, archive, trash, mark read, star or label mail by id or by search, download attachments and manage labels, with Gmail search syntax and worked request/response examples for searchEmails, readThread, sendEmail, replyToEmail, forwardEmail, saveDraft, sendDraft, discardDraft, organizeEmail, getAttachment, manageLabels and getProfile. Use before working in a Gmail mailbox through mesher, or when chaining its results in a workflow."
---

# Gmail

| You want | Call | Read from the answer |
|---|---|---|
| Mail matching a search, whole | `searchEmails` with `query` | `messages[]` (`id`, `threadId`, `from`, `subject`, `bodyText`, `attachments`) |
| More of the same search | `searchEmails` with `pageToken` | `messages[]`, `nextPageToken` |
| A whole conversation | `readThread` with `threadId` | `messages[]`, oldest first |
| To send a new email | `sendEmail` | `id`, `threadId` |
| To answer an email | `replyToEmail` with `messageId` (`replyAll` for everyone) | `id`, `threadId` |
| To pass an email on | `forwardEmail` with `messageId` and `to` | `id` |
| The user to check before it goes | `saveDraft`, then `sendDraft` (or `discardDraft`) | `draftId` |
| To archive, trash, mark read, star or label | `organizeEmail` with `action` and ids or a `query` | `messagesChanged`, `threadsChanged`, `more` |
| A file from an email | `getAttachment` with `messageId` and `filename` | `contentBase64` |
| Label ids, or a new label | `manageLabels` `list` / `create` | `labels[].id`, `label.id` |
| Whose mailbox it is | `getProfile` | `emailAddress` |

- **Search syntax.** `query` is what the Gmail search box takes:
  `from:ana@example.com`, `to:me`, `subject:invoice`, `is:unread`,
  `is:starred`, `in:inbox`, `in:sent`, `in:anywhere`, `label:clients-acme`,
  `has:attachment`, `filename:pdf`, `newer_than:7d`, `older_than:1y`,
  `after:2026/12/01`, `before:2026/12/18`, `category:promotions`,
  `larger:5M`, `"exact phrase"`, `OR`, `-word` to leave out. Spam and trash
  are left out unless the query names them (`in:trash`). An empty query
  lists everything, newest first.
- **Reading.** `searchEmails` returns up to 50 whole messages per call
  (`maxResults`, default 10): headers as strings, `labelIds` (`UNREAD`
  means unread), `bodyText` (made from the HTML when the mail has no text)
  and `attachments` with their `attachmentId`. Ask for `includeHtml` only
  when you need the layout. `readThread` gives the conversation by the
  `threadId` of any of its messages.
- **Sending is immediate.** `sendEmail`, `replyToEmail` and `forwardEmail`
  send at once. When the user should see the mail first, or you are not
  sure of the recipients, use `saveDraft` and tell them it is in Drafts;
  `sendDraft` sends it after they agree.
- **Addresses.** `to`, `cc` and `bcc` take `name@example.com` or
  `Name <name@example.com>`, any language in the name. Subjects are one
  line, any language. The connector builds the MIME message; `htmlBody`
  is sent as the alternative of `body`, which should be the same text.
- **Replies.** `replyToEmail` answers the `Reply-To` (else the sender) in
  the same thread, with `Re:` and `In-Reply-To`/`References` set; a reply
  to the user's own message goes to its recipients. `replyAll: true` also
  copies everyone else on it, never the user. `saveDraft` with
  `inReplyToMessageId` drafts a reply the same way.
- **Forwards** carry the original's text, HTML and attachments
  (`includeAttachments: false` leaves the files).
- **Attachments.** Attach one file with `attachment` (`filename`,
  `contentBase64`, and `mimeType` when the extension does not say it) and
  more with `attachments`. The whole message, files base64-encoded, may be
  at most 35 MB: about 26 MB of files. `getAttachment` returns a file as
  standard base64 in `contentBase64`, which `attachment.contentBase64`
  takes as it is.
- **Organizing.** `organizeEmail` actions: `archive` (out of the inbox),
  `moveToInbox`, `trash` (kept 30 days), `untrash`, `markRead`,
  `markUnread`, `star`, `unstar`, `addLabels` and `removeLabels` (with
  `labelIds` from `manageLabels` `list`; system ids such as `IMPORTANT`
  work too). Pick mail by `messageIds`, by `threadIds` (the whole
  conversation) or by `query` (every match; 5000 per call, and `more: true`
  says call again). Prefer archiving to trashing; nothing here deletes
  mail for good. Search first and tell the user how many messages a
  bulk change will touch.
- **Drafts.** `saveDraft` with `draftId` replaces the whole draft: send
  every field again. `discardDraft` deletes a draft for good.
- **Labels.** Label names nest with `/` (`Clients/Acme`); `query` names a
  label by its name in lowercase with `-` for spaces and `/`
  (`label:clients-acme`). System labels cannot be renamed or deleted.
- `userId` is `me` (the signed-in user) unless a delegated mailbox is
  meant.
- A refused call comes back as a tool error quoting Gmail, such as
  `Gmail answered 404: Requested entity was not found.` (a wrong id) or
  `Gmail answered 403: Request had insufficient authentication scopes.`
  (sign in again). 429 is a rate limit: wait, then retry once.

## Files on the command line

`-f attachment.contentBase64=<file>` attaches a file (give
`attachment.filename` in `-b`); `-o <file>` saves what `getAttachment`
returns.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`google-gmail.tools` for `mesher google-gmail tools`.

### searchEmails

```
google-gmail.tools searchEmails -b '{"query":"from:ana@example.com is:unread newer_than:7d","maxResults":5}'
```

```json
{"messages":[{"id":"19a2b3c4d5e6f708","threadId":"19a2b3c4d5e6f708","labelIds":["INBOX","UNREAD","IMPORTANT"],"from":"Ana Ruiz <ana@example.com>","to":"you@example.com","cc":"","subject":"Q3 report","date":"Tue, 15 Dec 2026 09:12:03 +0100","snippet":"Hi, the Q3 report is attached. Can you review it by Friday?","bodyText":"Hi,\r\n\r\nThe Q3 report is attached. Can you review it by Friday?\r\n\r\nAna\r\n","attachments":[{"attachmentId":"ANGjdJ8w…","filename":"q3-report.pdf","mimeType":"application/pdf","size":48213}]}],"resultSizeEstimate":1}
```

### readThread

```
google-gmail.tools readThread -b '{"threadId":"19a2b3c4d5e6f708"}'
```

```json
{"id":"19a2b3c4d5e6f708","subject":"Q3 report","messages":[{"id":"19a2b3c4d5e6f708","threadId":"19a2b3c4d5e6f708","labelIds":["INBOX"],"from":"Ana Ruiz <ana@example.com>","to":"you@example.com","cc":"","subject":"Q3 report","date":"Tue, 15 Dec 2026 09:12:03 +0100","snippet":"Hi, the Q3 report is attached.","bodyText":"Hi,\r\n\r\nThe Q3 report is attached.\r\n","attachments":[]},{"id":"19a2b4f0c1d2e3f4","threadId":"19a2b3c4d5e6f708","labelIds":["SENT"],"from":"You <you@example.com>","to":"Ana Ruiz <ana@example.com>","cc":"","subject":"Re: Q3 report","date":"Tue, 15 Dec 2026 10:02:41 +0100","snippet":"Thanks Ana, I will review it by Friday.","bodyText":"Thanks Ana, I will review it by Friday.\r\n","attachments":[]}]}
```

### sendEmail

```
google-gmail.tools sendEmail -b '{"to":["Ana Ruiz <ana@example.com>"],"cc":["team@example.com"],"subject":"Q3 figures","body":"Hi Ana,\n\nThe figures are attached.\n\nBo","attachment":{"filename":"q3.csv","contentBase64":"cmVnaW9uLHNhbGVzCkVVLDEyMDAK"}}'
```

A local file instead: `mesher google-gmail tools sendEmail -b '{"to":["ana@example.com"],"subject":"Q3","body":"Attached.","attachment":{"filename":"q3.pdf"}}' -f attachment.contentBase64=./q3.pdf`.

```json
{"id":"19a2b4f0c1d2e3f4","threadId":"19a2b4f0c1d2e3f4","labelIds":["SENT"]}
```

### replyToEmail

```
google-gmail.tools replyToEmail -b '{"messageId":"19a2b3c4d5e6f708","body":"Thanks Ana, I will review it by Friday.","replyAll":true}'
```

```json
{"id":"19a2b4f0c1d2e3f4","threadId":"19a2b3c4d5e6f708","labelIds":["SENT"]}
```

### forwardEmail

```
google-gmail.tools forwardEmail -b '{"messageId":"19a2b3c4d5e6f708","to":["finance@example.com"],"body":"FYI, see the report below."}'
```

```json
{"id":"19a2b5a6b7c8d9e0","threadId":"19a2b5a6b7c8d9e0","labelIds":["SENT"]}
```

### saveDraft

```
google-gmail.tools saveDraft -b '{"inReplyToMessageId":"19a2b3c4d5e6f708","body":"Hi Ana,\n\nLooks good; two small comments inline.\n\nBo"}'
```

```json
{"draftId":"r-5521437301295146473","messageId":"19a2b6c7d8e9f0a1","threadId":"19a2b3c4d5e6f708"}
```

### sendDraft

```
google-gmail.tools sendDraft -b '{"draftId":"r-5521437301295146473"}'
```

```json
{"id":"19a2b6c7d8e9f0a1","threadId":"19a2b3c4d5e6f708","labelIds":["SENT"]}
```

### discardDraft

```
google-gmail.tools discardDraft -b '{"draftId":"r-5521437301295146473"}'
```

```json
{"draftId":"r-5521437301295146473","discarded":true}
```

### organizeEmail

```
google-gmail.tools organizeEmail -b '{"action":"archive","query":"in:inbox category:promotions older_than:30d"}'
```

```json
{"action":"archive","messagesChanged":214,"threadsChanged":0,"more":false}
```

Label a conversation: `{"action":"addLabels","threadIds":["19a2b3c4d5e6f708"],"labelIds":["Label_3"]}`.

### getAttachment

```
mesher google-gmail tools getAttachment -b '{"messageId":"19a2b3c4d5e6f708","filename":"q3.csv"}'
```

```json
{"messageId":"19a2b3c4d5e6f708","filename":"q3.csv","mimeType":"text/csv","size":20,"contentBase64":"cmVnaW9uLHNhbGVzCkVVLDEyMDAK"}
```

Add `-o ./q3.csv` to save the file instead.

### manageLabels

```
google-gmail.tools manageLabels -b '{"action":"create","name":"Clients/Acme","color":{"textColor":"#ffffff","backgroundColor":"#16a766"}}'
```

```json
{"label":{"id":"Label_3","name":"Clients/Acme","type":"user","messageListVisibility":"show","labelListVisibility":"labelShow","color":{"textColor":"#ffffff","backgroundColor":"#16a766"}}}
```

`{"action":"list"}` answers `{"labels":[{"id":"INBOX","name":"INBOX","type":"system"},{"id":"Label_3","name":"Clients/Acme","type":"user"}]}`; `{"action":"update","labelId":"Label_3","name":"Clients/Acme Corp"}` renames; `{"action":"delete","labelId":"Label_3"}` answers `{"deleted":"Label_3"}`.

### getProfile

```
google-gmail.tools getProfile -b '{}'
```

```json
{"emailAddress":"you@example.com","messagesTotal":48213,"threadsTotal":30122,"historyId":"5821943"}
```
