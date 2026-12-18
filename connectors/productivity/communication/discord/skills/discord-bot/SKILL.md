---
name: discord-bot
description: "How to use the discord connector as a bot: set up the bot token, Message Content intent and invite, find servers, channels and roles, read and send messages (with embeds, files, replies and DMs), edit, delete and react, start threads and forum posts, change channel settings, find members and manage their roles, with worked request/response examples for listServers, readMessages, sendMessage, editMessage, deleteMessage, react, createThread, editChannel, findMembers and manageRoles. Use before acting in Discord through mesher, or when chaining its results in a workflow."
---

# Discord as a bot

| You want | Call | Read from the answer |
|---|---|---|
| The servers, channels and roles the bot sees | `listServers` (`guild`, `withRoles`) | `servers[].channels[].id`, `roles[]` |
| The latest messages in a channel | `readMessages` with `guild` + `channel` or `channelId` | `messages[]` (newest first) |
| Older messages | `readMessages` with `before` = the last `oldestId` | `messages[]`, `more` |
| Newer messages since one you saw | `readMessages` with `after` = the last `newestId` | `messages[]`, `more` |
| The context of one message | `readMessages` with `around` | `messages[]` |
| To post, reply or DM | `sendMessage` (`content`, `embeds`, `files`, `replyTo`, `userId`) | `id`, `channelId`, `url` |
| To fix what the bot posted | `editMessage` | `content`, `edited` |
| To remove a message | `deleteMessage` | `deleted` |
| To acknowledge a message | `react` with an emoji | `reacted` |
| A thread on a message, a new thread, a forum post | `createThread` | `id` (send into it with `sendMessage` `channelId`) |
| To archive or lock a thread, or set a topic | `editChannel` | `archived`, `locked`, `topic` |
| A member's id and roles | `findMembers` | `members[].id`, `roles[].name` |
| To give or take a role | `manageRoles` | `role`, `action` |

## Setup (once)

1. At https://discord.com/developers/applications create an application, open
   **Bot**, press **Reset Token** and copy the token. `mesher discord auth login`
   takes it; mesher sends it as `Authorization: Bot <token>`, so the token is
   never in a tool call.
2. On the same Bot page, under **Privileged Gateway Intents**, turn on
   **Message Content Intent**. Without it Discord sends the bot empty `content`,
   `embeds` and `attachments` for other people's messages (DMs, the bot's own
   messages and messages that mention it still come through);
   `readMessages` says so in `note`. Apps in 100 or more servers need Discord's
   review for it. The connector needs no other intent: member search works
   without **Server Members Intent**.
3. Invite the bot: **OAuth2 > URL Generator**, scope `bot`, and the
   permissions the tools need: View Channels, Read Message History, Send
   Messages, Send Messages in Threads, Create Public Threads, Create Private
   Threads, Add Reactions, Embed Links, Attach Files; Manage Messages to delete
   other people's messages; Manage Threads and Manage Channels for
   `editChannel`; Manage Roles for `manageRoles` (the bot can only give roles
   below its own highest role). Open the URL, pick the server, authorize.

## Guidance

- **Naming things.** Every id is a snowflake: a string of digits. A channel is
  `channelId`, or `channel` (its name, `#` optional, any case) with `guild`
  (the server's id or name). Without `guild` the name is looked up in every
  server when the bot is in at most 10. Names cost one or two extra calls; ids
  from `listServers` or an earlier answer cost none. Threads are found by id
  only (`threadId` in `readMessages`, `id` from `createThread`).
- **Reading.** `limit` 1 to 500 (default 50); pages of 100 are followed for
  you. `before`, `after` and `around` exclude each other (`around`: at most
  100). Messages always come newest first. `more: true` means another call
  with `before: oldestId` (or `after: newestId`) reads on. `replyTo` is the
  message a reply answers; `reactions[].emoji` is the emoji or `name:id`.
- **Sending.** `content` is Discord markdown of at most 2000 characters:
  longer text is refused, never split, so split it yourself or attach it as a
  file. Mention a user as `<@id>`, a role as `<@&id>`, a channel as `<#id>`.
  `mentions` says which mentions notify: default `["users","roles"]`, so
  `@everyone` and `@here` stay silent unless you add `"everyone"` (the bot also
  needs Mention Everyone). `replyTo` replies in the same channel; `pingReply`
  notifies its author. `silent` sends without push notifications. `embeds`
  take up to 10 rich embeds (title 256, description 4096, 25 fields of
  256/1024, footer 2048, 6000 characters in all). `files` take up to 10 files,
  base64, 25 MiB in all; an embed can show one as
  `"image": {"url": "attachment://chart.png"}`. `userId` opens (or reuses) the
  DM channel and sends there; the user must share a server with the bot and
  allow DMs. `url` opens the message; it is left out for a `channelId` whose
  server is unknown (give `guild` as an id to get it).
- **Editing and deleting.** `editMessage` changes only the bot's own messages;
  `"embeds": []` removes embeds. `deleteMessage` deletes for good: the bot's
  own messages, or anyone's with Manage Messages.
- **Reactions.** `emoji` is the character itself (`"👍"`), or a custom emoji
  as `name:id` or `<:name:id>`; `:thumbsup:` codes are refused. `remove: true`
  takes the bot's reaction back.
- **Threads.** With `messageId` the thread hangs off that message (public, its
  id is the message's). Without it, a text channel gets a new public thread
  (`private: true` for a private one), an announcement channel an announcement
  thread, and a forum or media channel a post, which needs `content`,
  `embeds` or `files` and may carry `tags` by name. Elsewhere `content` becomes
  the thread's first message.
- **Members and roles.** `findMembers` matches the start of usernames and
  nicknames. `manageRoles` takes the role by id or name.
- **Errors.** A refusal quotes Discord: `Discord answered 403: Missing
  Permissions (code 50013)` (give the bot that permission in the channel or
  server), `Discord answered 400: Invalid Form Body (code 50035): embeds.0.title:
  …` (the field that is wrong), `Discord answered 429: …; retry after 1.5 s`
  (wait that long), `Discord answered 401` (log in again with a fresh token).
  A name that matches nothing, or several things, comes back as a tool error
  listing what there is.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`discord.tools` for `mesher discord tools`.

### listServers

```
discord.tools listServers -b '{"guild":"Acme","withRoles":true}'
```

```json
{"servers":[{"id":"1000000000000000001","name":"Acme","memberCount":42,"channels":[{"id":"1100000000000000001","name":"general","type":"text","topic":"Anything goes"},{"id":"1100000000000000002","name":"deploys","type":"text","category":"Engineering"},{"id":"1100000000000000003","name":"ideas","type":"forum","category":"Engineering"}],"roles":[{"id":"1200000000000000001","name":"Admin","mentionable":false,"managed":false},{"id":"1200000000000000002","name":"Engineering","mentionable":true,"managed":false}]}]}
```

### readMessages

```
discord.tools readMessages -b '{"guild":"Acme","channel":"general","limit":2}'
```

```json
{"channelId":"1100000000000000001","messages":[{"id":"1300000000000000002","author":{"id":"1400000000000000001","username":"ada","globalName":"Ada","bot":false},"content":"Same here, thanks!","timestamp":"2026-12-18T09:15:00.000000+00:00","replyTo":"1300000000000000001","reactions":[{"emoji":"👍","count":2,"me":false}]},{"id":"1300000000000000001","author":{"id":"1400000000000000002","username":"grace","bot":false},"content":"The release notes are up","timestamp":"2026-12-18T09:10:00.000000+00:00","attachments":[{"filename":"notes.pdf","url":"https://cdn.discordapp.com/attachments/1100000000000000001/1500000000000000001/notes.pdf","contentType":"application/pdf","size":48213}],"threadId":"1300000000000000001"}],"more":true,"oldestId":"1300000000000000001","newestId":"1300000000000000002"}
```

The next page: `{"channelId":"1100000000000000001","before":"1300000000000000001","limit":200}`.

### sendMessage

A reply with an embed, to a channel named by name:

```
discord.tools sendMessage -b '{"guild":"Acme","channel":"deploys","content":"Deployed, see below.","replyTo":"1300000000000000001","embeds":[{"title":"v2.4.1","description":"Live on all regions","color":5763719,"fields":[{"name":"Duration","value":"4m 12s","inline":true}]}]}'
```

```json
{"id":"1300000000000000003","channelId":"1100000000000000002","timestamp":"2026-12-18T09:20:00.000000+00:00","url":"https://discord.com/channels/1000000000000000001/1100000000000000002/1300000000000000003"}
```

A direct message with a local file (the CLI reads `files[0].data` from it):

```
mesher discord tools sendMessage -b '{"userId":"1400000000000000001","content":"Your report is attached.","files":[{"filename":"report.csv"}]}' -f files[0].data=./report.csv
```

```json
{"id":"1300000000000000004","channelId":"1900000000000000001","timestamp":"2026-12-18T09:21:00.000000+00:00","url":"https://discord.com/channels/@me/1900000000000000001/1300000000000000004"}
```

### editMessage

```
discord.tools editMessage -b '{"channelId":"1100000000000000002","messageId":"1300000000000000003","content":"Deployed v2.4.2 (hotfix)."}'
```

```json
{"id":"1300000000000000003","channelId":"1100000000000000002","content":"Deployed v2.4.2 (hotfix).","edited":"2026-12-18T09:25:00.000000+00:00"}
```

### deleteMessage

```
discord.tools deleteMessage -b '{"channelId":"1100000000000000002","messageId":"1300000000000000003"}'
```

```json
{"deleted":"1300000000000000003","channelId":"1100000000000000002"}
```

### react

```
discord.tools react -b '{"channelId":"1100000000000000001","messageId":"1300000000000000001","emoji":"✅"}'
```

```json
{"channelId":"1100000000000000001","messageId":"1300000000000000001","emoji":"✅","reacted":true}
```

A custom emoji: `"emoji":"shipit:1600000000000000001"`; take it back with `"remove":true`.

### createThread

A forum post with a tag:

```
discord.tools createThread -b '{"guild":"Acme","channel":"ideas","name":"Dark mode","content":"Who else wants it?","tags":["feature"]}'
```

```json
{"id":"1700000000000000001","name":"Dark mode","type":"public-thread","parentId":"1100000000000000003","messageId":"1700000000000000001","url":"https://discord.com/channels/1000000000000000001/1700000000000000001"}
```

A thread on a message: `{"channelId":"1100000000000000001","messageId":"1300000000000000001","name":"Release notes discussion"}`
answers `{"id":"1300000000000000001","name":"Release notes discussion","type":"public-thread","parentId":"1100000000000000001","url":"https://discord.com/channels/1000000000000000001/1300000000000000001"}`.

### editChannel

```
discord.tools editChannel -b '{"channelId":"1700000000000000001","archived":true}'
```

```json
{"id":"1700000000000000001","name":"Dark mode","type":"public-thread","archived":true,"locked":false,"url":"https://discord.com/channels/1000000000000000001/1700000000000000001"}
```

### findMembers

```
discord.tools findMembers -b '{"guild":"Acme","query":"ada"}'
```

```json
{"guildId":"1000000000000000001","members":[{"id":"1400000000000000001","username":"ada","globalName":"Ada","nick":"Ada L.","bot":false,"joinedAt":"2025-03-01T12:00:00.000000+00:00","roles":[{"id":"1200000000000000002","name":"Engineering"}]}]}
```

### manageRoles

```
discord.tools manageRoles -b '{"guild":"Acme","userId":"1400000000000000001","role":"Engineering","action":"add"}'
```

```json
{"guildId":"1000000000000000001","userId":"1400000000000000001","role":{"id":"1200000000000000002","name":"Engineering"},"action":"add"}
```
