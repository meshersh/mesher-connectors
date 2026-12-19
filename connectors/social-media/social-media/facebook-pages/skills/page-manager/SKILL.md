---
name: page-manager
description: "How to use the facebook-pages connector: find your Facebook Pages, list published or scheduled posts with their engagement, publish or schedule text, link and photo posts, edit or delete posts, read comments across a Page's newest posts and reply to, hide or delete them, read Page and post insights, and read and answer Messenger conversations, with worked request/response examples for listPages, listPosts, publishPost, managePost, listComments, manageComment, getInsights, listConversations and sendMessage. Use before managing a Facebook Page, its community or its inbox through mesher, or reporting on a Page's reach and engagement."
---

# Facebook Pages

| You want | Call | Read from the answer |
|---|---|---|
| Your Pages and what you may do on each | `listPages` | `pages[].id`, `tasks`, `followers` |
| A Page's latest posts and how they did | `listPosts` | `posts[].comments`, `reactions`, `shares`, `next` |
| What is queued to go out | `listPosts` with `which: "scheduled"` | `posts[].scheduledPublishTime` |
| A post now or later, with text, a link or photos | `publishPost` (`scheduledTime` to schedule) | `postId`, `permalinkUrl` |
| To fix a post's text or remove it | `managePost` `edit` / `delete` | `success` |
| What people are saying on the newest posts | `listComments` with `pageId` alone | `comments[]` (with `postId`), `posts[].moreComments` |
| All comments on one post | `listComments` with `objectId` | `comments[]`, `next` |
| To answer, hide or remove a comment | `manageComment` `reply` / `hide` / `unhide` / `delete` | `replyId` |
| Reach, views, engagement and new follows | `getInsights` (`since`/`until` or `datePreset`) | `metrics[].sum`, `latest`, `values` |
| How one post performed | `getInsights` with `postId` | `metrics[].latest` |
| The Messenger inbox | `listConversations` | `conversations[].customer.id`, `unreadCount`, `messages` |
| To answer a person, or a commenter in private | `sendMessage` with `recipientId` (or `commentId`) | `messageId` |

- **Start with `listPages`** and pass its `id` as `pageId` to every other
  tool. Each tool fetches that Page's own access token in the same call
  (Meta asks for Page tokens on Page work), so the Page must be one you
  manage. `tasks` says what you may do there: `CREATE_CONTENT` to post,
  `MODERATE` for comments, `MESSAGING` for Messenger, `ANALYZE` for
  insights.
- **Posts.** `publishPost` takes a `message`, a `link` (shared with a
  preview), or 1 to 10 `photoUrls` (public image URLs Facebook downloads;
  a link and photos do not mix: put the link in the message). With
  `scheduledTime` (Unix seconds or ISO 8601, at least 10 minutes and at most
  30 days ahead) the post waits in `listPosts` `which: "scheduled"`. Post ids
  look like `<pageId>_<n>`. `managePost` `edit` changes the text (Facebook
  lets an app edit only posts that same app created) or sets
  `isAiGenerated`; `delete` is final.
- **Comments.** `listComments` without `objectId` reads the `posts` newest
  posts (default 5) and up to `limit` comments on each, newest first,
  replies included (`filter: "toplevel"` skips them). A comment's `from`
  needs `pages_read_user_content`. `manageComment` `reply` with a post id as
  `commentId` comments on the post itself. To answer in private, use
  `sendMessage` with `commentId` when `canReplyPrivately` is true.
- **Insights.** `getInsights` reads the Page's daily `page_media_view`
  (times content was shown), `page_total_media_view_unique` (people
  reached), `page_post_engagements`, `page_daily_follows_unique`,
  `page_views_total` and `page_video_views` for the last 7 days unless you
  pass `since`/`until` (at most 90 days apart) or a `datePreset`. Meta
  retired `page_impressions*`, `page_fans*` and `post_impressions*` in
  2025: use the `*_media_view` metrics instead, and `listPages`' `followers`
  for the follower total. `sum` adds daily values up (people seen on
  several days count again). A Page needs 100 followers for insights, and
  values update about once a day.
- **Messenger.** `listConversations` shows each conversation's `customer`
  (their `id` is the `recipientId` for `sendMessage`), unread count and
  newest messages (`fromPage` marks the Page's own). Meta lets a Page
  answer within 24 hours of the person's last message; `humanAgent: true`
  (a person answering, not automation) extends it to 7 days. Messenger
  needs `pages_messaging` and `pages_manage_metadata`.
- **Permissions.** Every pages_* scope and `read_insights` need Meta's App
  Review before people without a role on your Meta app can grant them; in
  Development mode the app works for you and anyone with a role on it.
  Meta has no refresh tokens: when a call answers `code 190`, sign in again.
- **Errors** quote Facebook: `Facebook answered 400: … (code 190)` is an
  expired or wrong token, `code 200` or `code 10` a missing permission or
  Page task, `code 100` a bad parameter (such as a retired metric: "The
  value must be a valid insights metric"), `code 368` a blocked action;
  `— title: message` after it is Meta's own advice.

## Examples

Over MCP, call `callTool` with the command; on the CLI, drop
`facebook-pages.tools` for `mesher facebook-pages tools`.

### listPages

```
facebook-pages.tools listPages -b '{}'
```

```json
{"count":2,"pages":[{"id":"104729381234567","name":"Example Bakery","category":"Bakery","username":"examplebakery","link":"https://www.facebook.com/examplebakery","followers":12480,"fans":11950,"tasks":["ADVERTISE","ANALYZE","CREATE_CONTENT","MESSAGING","MODERATE","MANAGE"]},{"id":"104729381234999","name":"Example Bakery Berlin","category":"Bakery","link":"https://www.facebook.com/104729381234999","followers":830,"fans":802,"tasks":["ANALYZE","MODERATE"]}]}
```

### listPosts

```
facebook-pages.tools listPosts -b '{"pageId":"104729381234567","limit":2}'
```

```json
{"pageId":"104729381234567","which":"published","count":2,"posts":[{"id":"104729381234567_122101234567890123","message":"Our winter stollen is back: order by Friday for Christmas Eve pick-up.","createdTime":"2026-12-17T08:00:12+0000","updatedTime":"2026-12-17T08:00:12+0000","permalinkUrl":"https://www.facebook.com/examplebakery/posts/pfbid02Xyz","picture":"https://scontent.xx.fbcdn.net/v/t39.30808-6/stollen.jpg","type":"added_photos","published":true,"comments":14,"reactions":212,"shares":9},{"id":"104729381234567_122101234567890456","message":"Closed on 25 and 26 December. Happy holidays!","createdTime":"2026-12-15T16:30:00+0000","updatedTime":"2026-12-15T16:30:00+0000","permalinkUrl":"https://www.facebook.com/examplebakery/posts/pfbid02Abc","type":"mobile_status_update","published":true,"comments":3,"reactions":87}],"next":"QVFIUmlwX3VyVXlFTU5PdGJR"}
```

`which: "scheduled"` lists posts waiting to go out (with `scheduledPublishTime`, no engagement yet); `which: "feed"` adds posts visitors wrote on the Page.

### publishPost

```
facebook-pages.tools publishPost -b '{"pageId":"104729381234567","message":"Fresh stollen every morning until Christmas Eve.","photoUrls":["https://example.com/stollen-1.jpg","https://example.com/stollen-2.jpg"],"scheduledTime":"2026-12-24T07:00:00+01:00"}'
```

```json
{"pageId":"104729381234567","postId":"104729381234567_122101234567899999","photoIds":["122101234567891111","122101234567892222"],"scheduled":true,"scheduledPublishTime":1798092000}
```

Without `scheduledTime` it publishes now and answers `permalinkUrl`. Text only: `{"pageId":"104729381234567","message":"Our holiday opening hours","link":"https://example.com/hours"}` answers `{"pageId":"104729381234567","postId":"104729381234567_122101234567898888","scheduled":false,"permalinkUrl":"https://www.facebook.com/104729381234567_122101234567898888"}`.

### managePost

```
facebook-pages.tools managePost -b '{"pageId":"104729381234567","postId":"104729381234567_122101234567890123","action":"edit","message":"Our winter stollen is back: order by Saturday for Christmas Eve pick-up."}'
```

```json
{"pageId":"104729381234567","postId":"104729381234567_122101234567890123","action":"edit","success":true}
```

Facebook lets an app edit only the posts that app created; `delete` removes the post for good.

### listComments

```
facebook-pages.tools listComments -b '{"pageId":"104729381234567","posts":1,"limit":2}'
```

```json
{"pageId":"104729381234567","filter":"stream","order":"reverse_chronological","count":2,"comments":[{"id":"122101234567890123_987654321098777","postId":"104729381234567_122101234567890123","message":"Is there a gluten-free one?","createdTime":"2026-12-17T10:02:40+0000","from":{"id":"7301234567890123","name":"Ana Muster"},"likes":2,"replies":0,"hidden":false,"canHide":true,"canRemove":true,"canReplyPrivately":true,"permalinkUrl":"https://www.facebook.com/examplebakery/posts/pfbid02Xyz?comment_id=987654321098777"},{"id":"122101234567890123_987654321098765","postId":"104729381234567_122101234567890123","message":"Can I pick up on the 23rd?","createdTime":"2026-12-17T09:15:03+0000","from":{"id":"7301234567890456","name":"Joe Example"},"likes":0,"replies":1,"hidden":false,"canHide":true,"canRemove":true,"canReplyPrivately":true,"permalinkUrl":"https://www.facebook.com/examplebakery/posts/pfbid02Xyz?comment_id=987654321098765"}],"posts":[{"id":"104729381234567_122101234567890123","message":"Our winter stollen is back: order by Friday for Christmas Eve pick-up.","createdTime":"2026-12-17T08:00:12+0000","permalinkUrl":"https://www.facebook.com/examplebakery/posts/pfbid02Xyz","totalComments":14,"moreComments":true}]}
```

With `objectId` it reads one post's comments (or a comment's replies) and pages with `next`/`after`.

### manageComment

```
facebook-pages.tools manageComment -b '{"pageId":"104729381234567","commentId":"122101234567890123_987654321098765","action":"reply","message":"Yes, pick-up runs 8:00 to 18:00 on the 23rd."}'
```

```json
{"pageId":"104729381234567","commentId":"122101234567890123_987654321098765","action":"reply","success":true,"replyId":"122101234567890123_987654321099001"}
```

### getInsights

```
facebook-pages.tools getInsights -b '{"pageId":"104729381234567","metrics":["page_media_view","page_daily_follows_unique"],"since":"2026-12-15","until":"2026-12-18"}'
```

```json
{"pageId":"104729381234567","count":2,"metrics":[{"name":"page_media_view","period":"day","title":"Daily Media Views","description":"Daily: The number of times your content was played or displayed.","sum":4630,"latest":1910,"values":[{"endTime":"2026-12-16T08:00:00+0000","value":1250},{"endTime":"2026-12-17T08:00:00+0000","value":1470},{"endTime":"2026-12-18T08:00:00+0000","value":1910}]},{"name":"page_daily_follows_unique","period":"day","title":"Daily New Follows","description":"Daily: The number of new follows of your Page.","sum":41,"latest":19,"values":[{"endTime":"2026-12-16T08:00:00+0000","value":9},{"endTime":"2026-12-17T08:00:00+0000","value":13},{"endTime":"2026-12-18T08:00:00+0000","value":19}]}]}
```

Each value covers the period that ends at its `endTime`. With `postId` the values have no `endTime`, and `post_reactions_by_type_total` gives an object such as `{"like":180,"love":32}`.

### listConversations

```
facebook-pages.tools listConversations -b '{"pageId":"104729381234567","limit":1,"messages":2}'
```

```json
{"pageId":"104729381234567","count":1,"conversations":[{"id":"t_10161234567890123","customer":{"id":"7301234567890123","name":"Ana Muster"},"updatedTime":"2026-12-18T09:41:07+0000","snippet":"Do you deliver to Kreuzberg?","messageCount":4,"unreadCount":1,"canReply":true,"link":"/examplebakery/inbox/10161234567890123","messages":[{"id":"m_AbCdEf1","createdTime":"2026-12-18T09:41:07+0000","from":{"id":"7301234567890123","name":"Ana Muster"},"fromPage":false,"text":"Do you deliver to Kreuzberg?"},{"id":"m_AbCdEf0","createdTime":"2026-12-18T09:30:55+0000","from":{"id":"104729381234567","name":"Example Bakery"},"fromPage":true,"text":"Hi Ana, the stollen is 18 € and keeps for three weeks."}]}],"next":"QVFIUjZAOX3F6dFZA"}
```

### sendMessage

```
facebook-pages.tools sendMessage -b '{"pageId":"104729381234567","recipientId":"7301234567890123","text":"Yes, we deliver to Kreuzberg on Tuesdays and Fridays."}'
```

```json
{"pageId":"104729381234567","recipientId":"7301234567890123","messageId":"m_AbCdEf2","messagingType":"RESPONSE"}
```

Messenger allows a reply within 24 hours of the person's last message; `humanAgent: true` stretches that to 7 days for a person (not a bot) answering. A private reply (`commentId` or `postId`) goes once per comment or post.
