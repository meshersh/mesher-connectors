---
name: instagram-manager
description: "How to use the instagram-business connector: find your Instagram business and creator accounts, list posts, reels and stories with likes and comments, publish an image, a carousel, a reel or a story from public URLs (container, processing and publish in one call), turn comments off or delete a post, read comments across the newest posts and reply to, hide or delete them, read account and post insights, see media you were tagged in, search public posts by hashtag and look up other business accounts, with worked request/response examples for listAccounts, listMedia, publishPost, manageMedia, listComments, manageComment, getInsights, searchHashtag and lookupAccount. Use before managing an Instagram account, its content or its community through mesher, or reporting on its reach and engagement."
---

# Instagram Business

| You want | Call | Read from the answer |
|---|---|---|
| Your Instagram accounts and their followers | `listAccounts` | `accounts[].id`, `username`, `followers` |
| The latest posts and reels and how they did | `listMedia` | `media[].likes`, `comments`, `permalink`, `next` |
| Today's stories | `listMedia` with `source: "stories"` | `media[]` |
| Posts others tagged you in | `listMedia` with `source: "tagged"` | `media[].username`, `permalink` |
| To post a photo, a carousel, a reel or a story | `publishPost` | `status`, `mediaId`, `permalink` |
| To turn comments off, or remove a post | `manageMedia` | `success` |
| What people are saying on the newest posts | `listComments` without `mediaId` | `comments[]` (with `mediaId`, `replies`) |
| All comments on one post | `listComments` with `mediaId` | `comments[]`, `next` |
| To answer, hide or remove a comment | `manageComment` `reply` / `hide` / `unhide` / `delete` | `replyId` |
| Views, reach, engagement, follows, audience | `getInsights` | `metrics[].total`, `values`, `breakdowns` |
| How one post or reel performed | `getInsights` with `mediaId` | `metrics[].total` |
| Public posts with a hashtag | `searchHashtag` | `media[]`, `hashtagId` |
| Another business account's profile and posts | `lookupAccount` | `account.followers`, `media[]` |

- **Start with `listAccounts`** and pass its `id` as `accountId`. Tools that
  need an account work without it when the token reaches exactly one;
  with several they answer which ids to choose from. `listAccounts`
  finds the accounts a system-user token was given (`source: "assigned"`),
  else the accounts linked to your Facebook Pages (`"pages"`), else a Page
  token's own account (`"page"`).
- **Publishing.** `publishPost` takes public URLs Instagram downloads:
  images must be JPEG (at most 8 MB, aspect ratio 4:5 to 1.91:1), videos
  MP4 or MOV (reels 3 seconds to 15 minutes, at most 300 MB). `kind: "feed"`
  (the default) posts one image, or a carousel of 2 to 20 images and videos
  (cropped like the first item), and posts one video as a reel shown in the
  feed. `kind: "reel"` takes one video (`shareToFeed`, `coverUrl` or
  `thumbOffset`, `audioName`), `kind: "story"` one image or video (no
  caption, location or collaborators). `userTags` on an item tags public
  accounts (`x`/`y` from 0 to 1 are required on feed images). It creates
  the containers, waits up to `waitSeconds` (default 120) while Instagram
  processes videos, publishes, and answers the `permalink`. When videos
  take longer it answers `status: "IN_PROGRESS"` with a `containerId` (or,
  for a carousel whose videos are still processing, `childContainerIds`):
  call `publishPost` again with just that and the `accountId` (and, for
  `childContainerIds`, the caption and other carousel options) to finish.
  Containers expire after 24 hours. An account may create 400 containers
  and publish 50 posts in 24 hours (Meta's guide says 100; a carousel
  counts once). `configIssue`
  means the post went out without its caption or tags.
- **Media.** `listMedia` reads posts and reels newest first (`since` and
  `until` narrow them), with `children` for carousels; `mediaUrl` is
  missing on videos with licensed music. Stories are listed only while
  live (24 hours). `manageMedia` `delete` is final and works on posts,
  reels, stories and whole carousels (not ads).
- **Comments.** `listComments` without `mediaId` reads the `posts` newest
  posts (default 5) and up to `limit` comments on each (newest first, at
  most 50 per post), with their `replies`. `manageComment` `reply` answers
  a top-level comment (a reply to a reply lands on the top-level one), or
  with `mediaId` instead of `commentId` comments on the post. You cannot
  reply to a hidden comment. `hide` keeps a comment from everyone but its
  author; delete only works on comments on your own posts.
- **Insights.** `getInsights` for an account reads `views`, `reach`,
  `accounts_engaged`, `total_interactions`, `profile_views` and
  `website_clicks` as totals over the last 24 hours unless you pass
  `since`/`until`. Other metrics: `likes`, `comments`, `shares`, `saves`,
  `replies`, `reposts`, `follows_and_unfollows` (with
  `breakdown: ["follow_type"]`), `profile_links_taps`, `viewers`,
  `total_views`, `follower_count` and `active_follower_count`
  (`metricType: "time_series"` gives one value per day) and the audience
  metrics
  `follower_demographics`, `engaged_audience_demographics`,
  `reached_audience_demographics` (`period: "lifetime"`, a `timeframe` and
  one `breakdown` of age, city, country or gender) or
  `follower_demographics_percentage` (no timeframe). `impressions` was
  retired in 2025: use `views`. A breakdown a metric does not support is an
  error, so ask such metrics separately. Many metrics need 100 followers,
  and data can be 48 hours late. For one post (`mediaId`) the default is
  `views`, `reach`, `total_interactions` and `shares`; posts and reels also
  have `likes`, `comments`, `saved`, `profile_visits`, `follows`; reels
  `ig_reels_avg_watch_time`, `ig_reels_video_view_total_time`,
  `reels_skip_rate`; stories `replies`, `navigation`, `link_clicks` (a story
  under 5 viewers answers code 10). Carousel children have none.
- **Hashtags and other accounts.** `searchHashtag` finds the hashtag's id
  and reads its `top` or `recent` (last 24 hours) public posts; an account
  may search 30 different hashtags in 7 days, and reading a hashtag counts.
  It needs Meta's Instagram Public Content Access feature. `lookupAccount`
  reads a business or creator account by username (personal and age-gated
  accounts are not found).
- **Permissions.** Sign in with Facebook Login (Instagram accounts linked to
  a Facebook Page you manage) or paste a token, such as a system-user token
  from your Meta app's Instagram "API setup with Unified login" (no Page
  needed). Without Meta's App Review only people with a role on your app
  can grant the scopes, which is enough for your own accounts. Meta has no
  refresh tokens: when a call answers `code 190`, sign in again.
- **Errors** quote Instagram: `Instagram answered 400: … (code 190)` is an
  expired or wrong token, `code 10` or `code 200` a missing permission or
  Page task, `code 100` a bad parameter or metric, `code 9` (subcode
  2207042) the daily publishing limit, `code 9004` (subcode 2207052) a URL
  Instagram could not download; `— title: message` after it is Meta's own
  advice.

## Examples

Over MCP, call the tool with the request as its arguments; on the CLI,
`mesher instagram-business tools <tool> -b '<request>'`.

### listAccounts

List the Instagram professional accounts your token reaches, with their profile and follower counts.

Request:

```json
{}
```

Response:

```json
{
  "source": "pages",
  "count": 1,
  "accounts": [
    {
      "id": "17841405822304914",
      "username": "examplebakery",
      "name": "Example Bakery",
      "biography": "Sourdough, stollen and coffee. Berlin.",
      "website": "https://examplebakery.test",
      "followers": 12840,
      "follows": 311,
      "mediaCount": 642,
      "profilePictureUrl": "https://scontent.cdninstagram.com/v/t51/profile.jpg",
      "pageId": "104729381234567",
      "pageName": "Example Bakery"
    }
  ]
}
```

### listMedia

List an account's posts and reels with likes and comments, its live stories, or the media others tagged it in.

Request:

```json
{
  "accountId": "17841405822304914",
  "limit": 1
}
```

Response:

```json
{
  "accountId": "17841405822304914",
  "source": "media",
  "count": 1,
  "media": [
    {
      "id": "17918920912340654",
      "caption": "Stollen season is here #stollen #berlin",
      "mediaType": "CAROUSEL_ALBUM",
      "productType": "FEED",
      "permalink": "https://www.instagram.com/p/DSx1AbCdEfG/",
      "timestamp": "2026-12-17T08:00:12+0000",
      "likes": 418,
      "comments": 23,
      "commentsEnabled": true,
      "children": [
        {
          "id": "17918920912340655",
          "mediaType": "IMAGE",
          "mediaUrl": "https://scontent.cdninstagram.com/v/t51/stollen-1.jpg"
        },
        {
          "id": "17918920912340656",
          "mediaType": "IMAGE",
          "mediaUrl": "https://scontent.cdninstagram.com/v/t51/stollen-2.jpg"
        }
      ]
    }
  ],
  "next": "QVFIUmlwbnFsM3N2cV9lZAFdC"
}
```

Request (another):

```json
{
  "accountId": "17841405822304914",
  "source": "tagged",
  "limit": 10
}
```

### publishPost

Publish an image, a carousel of 2 to 20 images and videos, a reel or a story from public URLs, waiting while Instagram processes it.

Request (a carousel):

```json
{
  "accountId": "17841405822304914",
  "media": [
    {
      "imageUrl": "https://examplebakery.test/img/stollen-1.jpg",
      "altText": "A sliced stollen on a board"
    },
    {
      "imageUrl": "https://examplebakery.test/img/stollen-2.jpg"
    }
  ],
  "caption": "Stollen season is here #stollen #berlin",
  "locationId": "110843418940484"
}
```

Response:

```json
{
  "accountId": "17841405822304914",
  "kind": "feed",
  "status": "PUBLISHED",
  "mediaId": "17918920912340654",
  "permalink": "https://www.instagram.com/p/DSx1AbCdEfG/",
  "containerId": "17889455560051444",
  "childContainerIds": [
    "17889455560051442",
    "17889455560051443"
  ],
  "waitedSeconds": 3
}
```

Request (a reel):

```json
{
  "accountId": "17841405822304914",
  "kind": "reel",
  "media": [
    {
      "videoUrl": "https://examplebakery.test/video/shaping.mp4"
    }
  ],
  "caption": "How we shape 400 loaves a morning",
  "shareToFeed": true
}
```

Response (still processing after `waitSeconds`):

```json
{
  "accountId": "17841405822304914",
  "kind": "reel",
  "status": "IN_PROGRESS",
  "containerId": "17889455560051447",
  "waitedSeconds": 123
}
```

Request (resume later):

```json
{
  "accountId": "17841405822304914",
  "containerId": "17889455560051444"
}
```

The answer is the first response's shape, with `status: "PUBLISHED"`.

### manageMedia

Turn comments on or off on a post or reel, or delete a post, reel, story or whole carousel.

Request:

```json
{
  "mediaId": "17918920912340654",
  "action": "disableComments"
}
```

Response:

```json
{
  "mediaId": "17918920912340654",
  "action": "disableComments",
  "success": true
}
```

### listComments

Read the comments and replies on one post, or on an account's newest posts at once.

Request:

```json
{
  "accountId": "17841405822304914",
  "posts": 3
}
```

Response:

```json
{
  "accountId": "17841405822304914",
  "count": 1,
  "comments": [
    {
      "id": "17870913679156914",
      "mediaId": "17918920912340654",
      "text": "Do you ship to Hamburg?",
      "timestamp": "2026-12-17T09:12:44+0000",
      "from": {
        "id": "17841400000000001",
        "username": "hamburg.foodie"
      },
      "likes": 2,
      "hidden": false,
      "replies": [
        {
          "id": "17873440459141021",
          "text": "@hamburg.foodie Yes, every Tuesday!",
          "timestamp": "2026-12-17T09:40:02+0000",
          "from": {
            "id": "17841405822304914",
            "username": "examplebakery"
          },
          "likes": 0,
          "hidden": false,
          "parentId": "17870913679156914"
        }
      ]
    }
  ],
  "media": [
    {
      "id": "17918920912340654",
      "caption": "Stollen season is here #stollen #berlin",
      "permalink": "https://www.instagram.com/p/DSx1AbCdEfG/",
      "timestamp": "2026-12-17T08:00:12+0000",
      "totalComments": 2,
      "moreComments": false
    }
  ]
}
```

Request (another):

```json
{
  "mediaId": "17918920912340654",
  "limit": 100
}
```

### manageComment

Reply to a comment (or comment on a post) as the account, or hide, unhide or delete a comment.

Request:

```json
{
  "action": "reply",
  "commentId": "17870913679156914",
  "message": "@hamburg.foodie Yes, every Tuesday!"
}
```

Response:

```json
{
  "action": "reply",
  "commentId": "17870913679156914",
  "success": true,
  "replyId": "17873440459141021"
}
```

Request (another):

```json
{
  "action": "hide",
  "commentId": "17870913679156999"
}
```

### getInsights

Read an account's views, reach, engagement, follows and audience, or one post's or reel's metrics.

Request:

```json
{
  "accountId": "17841405822304914",
  "metrics": [
    "views",
    "reach",
    "total_interactions"
  ],
  "since": "2026-12-11",
  "until": "2026-12-18"
}
```

Response:

```json
{
  "accountId": "17841405822304914",
  "metrics": [
    {
      "name": "views",
      "period": "day",
      "title": "Views",
      "total": 48211
    },
    {
      "name": "reach",
      "period": "day",
      "title": "Accounts reached",
      "total": 9310,
      "breakdowns": [
        {
          "dimensions": [
            "media_product_type"
          ],
          "results": [
            {
              "dimensions": {
                "media_product_type": "POST"
              },
              "value": 5120
            },
            {
              "dimensions": {
                "media_product_type": "REEL"
              },
              "value": 4190
            }
          ]
        }
      ]
    },
    {
      "name": "total_interactions",
      "period": "day",
      "title": "Content interactions",
      "total": 1873
    }
  ]
}
```

Request (another):

```json
{
  "accountId": "17841405822304914",
  "metrics": [
    "follower_demographics"
  ],
  "period": "lifetime",
  "timeframe": "this_month",
  "breakdown": [
    "country"
  ]
}
```

Request (another):

```json
{
  "mediaId": "17918920912340654"
}
```

### searchHashtag

Find the top or most recent public posts tagged with a hashtag.

Request:

```json
{
  "accountId": "17841405822304914",
  "hashtag": "stollen",
  "sort": "recent",
  "limit": 10
}
```

Response:

```json
{
  "accountId": "17841405822304914",
  "hashtag": "stollen",
  "hashtagId": "17843857450040591",
  "sort": "recent",
  "count": 1,
  "media": [
    {
      "id": "17880997618081620",
      "caption": "First stollen of the year #stollen",
      "mediaType": "IMAGE",
      "mediaUrl": "https://scontent.cdninstagram.com/v/t51/first-stollen.jpg",
      "permalink": "https://www.instagram.com/p/DSyQ2xYzAbC/",
      "timestamp": "2026-12-18T07:31:09+0000",
      "likes": 57,
      "comments": 4
    }
  ],
  "next": "NTAyYmE4"
}
```

### lookupAccount

Read another Instagram business or creator account's public profile, follower count and recent posts by username.

Request:

```json
{
  "accountId": "17841405822304914",
  "username": "bluebottle",
  "limit": 1
}
```

Response:

```json
{
  "accountId": "17841405822304914",
  "account": {
    "id": "17841401441775531",
    "username": "bluebottle",
    "name": "Blue Bottle Coffee",
    "biography": "Coffee roaster since 2002.",
    "website": "https://bluebottlecoffee.com",
    "followers": 267788,
    "follows": 140,
    "mediaCount": 1205
  },
  "count": 1,
  "media": [
    {
      "id": "17858843269216389",
      "caption": "New single origin from Huila",
      "mediaType": "VIDEO",
      "productType": "REELS",
      "permalink": "https://www.instagram.com/reel/DSv0aBcDeFg/",
      "timestamp": "2026-12-16T15:02:41+0000",
      "likes": 5837,
      "comments": 50,
      "views": 77570
    }
  ],
  "next": "QVFIUjRtc2VmTW"
}
```

