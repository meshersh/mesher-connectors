---
name: youtube
description: "How to use the youtube connector: your YouTube channel and its numbers, your uploads and any video by id or link (views, likes, comments, privacy, schedule), editing a video's title, description, tags, category, privacy or publish time, playlists (list, create, edit, delete, add and remove videos), comments (read across the channel or on a video, held for review too; reply, comment, edit, delete, publish, hold, reject and ban), YouTube search, and YouTube Analytics reports (views, watch time, subscribers, traffic sources, audience by day, video, country, device), with each call's quota cost and worked request/response examples for listChannels, listVideos, updateVideo, listPlaylists, managePlaylist, listComments, manageComments, searchYouTube and queryAnalytics. Use before working on a YouTube channel through mesher, or when chaining its results in a workflow."
---
# YouTube

| You want | Call | Read from the answer | Quota units |
|---|---|---|---|
| Your channel: subscribers, views, video count | `listChannels` | `channels[]` | 1 |
| Your latest uploads (private and scheduled too), or videos by id or link | `listVideos` | `videos[]`, `nextPageToken` | 1-3 |
| To change a title, description, tags, privacy or schedule | `updateVideo` | `video`, `changed` | 51 |
| Your playlists, or one playlist's videos | `listPlaylists` | `playlists[]`, `items[]` | 1-2 |
| To create, edit or delete a playlist, add or remove videos | `managePlaylist` | `playlist`, `results[]` | 50 a change (+1) |
| New comments, comments held for review, a whole thread | `listComments` | `threads[]` | 1-2 |
| To reply, comment, edit, delete, publish, hold or reject comments | `manageComments` | `results[]` | 50 an action |
| Videos, channels or playlists on YouTube, or your own videos by words | `searchYouTube` | `results[]` | 1 search + 1 |
| Views, watch time, subscribers by day, video, country, traffic source… | `queryAnalytics` | `rows[]` | 0 (+1 per 50 videos) |

- **Quota.** Google gives the Cloud project 10,000 Data API units a day, reset
  at midnight Pacific Time: reads cost 1, every write 50 (so about 200 writes
  a day). `search.list` has its own bucket of 100 calls a day. Every answer
  says what it spent in `quotaUnits` (and `searchYouTube` in `searchCalls`). The
  Analytics API has a separate quota. When a quota runs out, YouTube answers
  `403` with `quotaExceeded`: stop until the next day. Prefer `listVideos`
  (1-3 units, your whole upload list) over `searchYouTube` to find your own videos
  by date; use `searchYouTube` with `mine` to find them by words.
- **Naming things.** Videos are named by id (`dQw4w9WgXcQ`) or link
  (`youtube.com/watch?v=`, `youtu.be/`, `/shorts/`, `/live/`). Channels by id
  (`UC…`), `@handle` or link; left out, your own channel (the one the
  signed-in account owns). Playlists by id (`PL…`) or a link with `list=`.
- **Videos.** `listVideos` with nothing lists your uploads newest first, 25 a
  page (`limit` up to 50, then `pageToken`). Counts are numbers;
  `subscriberCount` is rounded by YouTube. `duration` is ISO 8601
  (`PT6M41S`).
- **Editing a video.** `updateVideo` reads the video, then writes back every
  field you did not name as it was, so nothing is cleared. `tags` replaces
  the whole list (read them with `listVideos` to add one). To schedule, give
  `publishAt` (the video stays private until then); to publish now, set
  `privacyStatus: "public"`, which also drops a schedule. Titles take at most
  100 characters and descriptions 5,000, neither with `<` or `>`. Uploading
  videos, thumbnails and captions is not in this connector.
- **Playlists.** `managePlaylist` takes `playlist` (an existing one) or
  `create` (a new one, private unless you say so), then makes `update`,
  `addVideos` (at the end, or from `position`), `removeVideos` (video ids or
  links, or `itemId`s from `listPlaylists`) in that order. Each change is
  reported in `results` with YouTube's `error` when refused (`failed` counts
  them); the rest go on. `delete: true` deletes the playlist (its videos stay
  on YouTube): confirm with the user first. Your uploads list
  (`uploadsPlaylistId`) cannot be edited.
- **Comments.** `listComments` with nothing lists the newest threads across
  your channel's videos, each with up to 5 replies; `replyCount` says how
  many there are: pass `thread` (the `threadId`) to read them all.
  `status: "heldForReview"` lists comments waiting for your approval
  (`likelySpam` those YouTube flagged). Reply with `manageComments`
  `reply` and the `threadId` as `commentId` (YouTube has one level of
  replies). `publish` approves held comments, `hold` takes them back for
  review, `reject` hides them (and, with `banAuthor`, every later comment by
  their authors): up to 50 ids an action. `edit` and `delete` work on the
  user's own comments only. Ask before rejecting, banning or deleting.
- **Search.** `searchYouTube` results are YouTube's public search; with `mine: true` only
  your own videos, private ones included (then leave out `channel` and
  `type`). Videos come with `viewCount`, `likeCount`, `duration`. Dates are
  `YYYY-MM-DD` or an ISO 8601 date-time.
- **Analytics.** Reports are about your own channel. Dates are `YYYY-MM-DD`,
  `today`, `yesterday` or `NdaysAgo` in Pacific Time (default the last 28
  days); the newest 2-3 days come in late. Useful metrics: `views`,
  `engagedViews`, `estimatedMinutesWatched`, `averageViewDuration`
  (seconds), `averageViewPercentage`, `likes`, `dislikes`, `comments`,
  `shares`, `subscribersGained`, `subscribersLost`, `videosAddedToPlaylists`,
  `viewerPercentage` (with `ageGroup`/`gender` only). Dimensions: `day`,
  `month` (the tool moves both dates to the 1st of their month, as YouTube
  requires; rows are `YYYY-MM`), `video` (top videos: needs a sort,
  given as `-<first metric>` by default, and at most 200 rows, default 10),
  `playlist`, `country`, `province` (with a `country: US` filter),
  `deviceType`, `operatingSystem`, `insightTrafficSourceType` (`YT_SEARCH`,
  `SUGGESTED`, `EXT_URL`…), `insightTrafficSourceDetail` (at most 25 rows),
  `insightPlaybackLocationType`, `subscribedStatus`, `creatorContentType`
  (`SHORTS`, `VIDEO_ON_DEMAND`, `LIVE_STREAM`), `liveOrOnDemand`,
  `sharingService`, `ageGroup`, `gender`. `filters` keep rows where a
  dimension has a value (or any of a list): `{"video": [ids]}`,
  `{"country": "US"}`. Not every metric goes with every dimension: YouTube
  says which in its `400` answer. Rows for `video` get `videoTitle`. Revenue
  metrics need the `yt-analytics-monetary.readonly` scope, which this
  connector does not ask for.
- **Errors.** A refusal quotes YouTube: `YouTube answered 403: The request
  cannot be completed because you have exceeded your quota.` (wait for the
  daily reset), `403 … insufficient authentication scopes` (sign in again
  and grant every permission), `404 … video not found`, `400` naming the bad
  parameter. A tool that makes several changes reports each one's `error`
  and goes on.

## listChannels

Request: your channel.

```json
{}
```

Response:

```json
{
  "channels": [
    {
      "id": "UCx8bZ3mesherDemo0000001",
      "title": "Mesher Demo",
      "handle": "@mesherdemo",
      "description": "Short tutorials on wiring tools into agents.",
      "country": "US",
      "publishedAt": "2021-03-14T09:26:53Z",
      "hiddenSubscriberCount": false,
      "uploadsPlaylistId": "UUx8bZ3mesherDemo0000001",
      "privacyStatus": "public",
      "madeForKids": false,
      "subscriberCount": 12400,
      "viewCount": 1830554,
      "videoCount": 87,
      "thumbnail": "https://yt3.ggpht.com/mesher-demo=s800",
      "url": "https://www.youtube.com/channel/UCx8bZ3mesherDemo0000001"
    }
  ],
  "quotaUnits": 1
}
```

Another request: a channel by handle.

```json
{
  "channel": "@mesherdemo"
}
```

## listVideos

Request: your latest two uploads, private and scheduled ones included.

```json
{
  "limit": 2
}
```

Response:

```json
{
  "playlistId": "UUx8bZ3mesherDemo0000001",
  "videos": [
    {
      "id": "aBcDeFgHiJ1",
      "title": "Connect a CRM to your agent",
      "description": "In this video: connecting a CRM to an agent in five minutes.",
      "publishedAt": "2026-12-10T15:00:00Z",
      "channelId": "UCx8bZ3mesherDemo0000001",
      "channelTitle": "Mesher Demo",
      "tags": [
        "agents",
        "tutorial"
      ],
      "categoryId": "28",
      "liveBroadcastContent": "none",
      "duration": "PT6M41S",
      "definition": "hd",
      "caption": "false",
      "privacyStatus": "public",
      "uploadStatus": "processed",
      "madeForKids": false,
      "embeddable": true,
      "license": "youtube",
      "viewCount": 15230,
      "likeCount": 841,
      "commentCount": 96,
      "thumbnail": "https://i.ytimg.com/vi/aBcDeFgHiJ1/maxresdefault.jpg",
      "url": "https://www.youtube.com/watch?v=aBcDeFgHiJ1"
    },
    {
      "id": "kLmNoPqRsT2",
      "title": "Agents and spreadsheets",
      "description": "In this video: connecting a CRM to an agent in five minutes.",
      "publishedAt": "2026-12-18T11:02:40Z",
      "channelId": "UCx8bZ3mesherDemo0000001",
      "channelTitle": "Mesher Demo",
      "tags": [
        "agents",
        "tutorial"
      ],
      "categoryId": "28",
      "liveBroadcastContent": "none",
      "duration": "PT6M41S",
      "definition": "hd",
      "caption": "false",
      "privacyStatus": "private",
      "uploadStatus": "processed",
      "madeForKids": false,
      "embeddable": true,
      "license": "youtube",
      "publishAt": "2026-12-24T09:00:00Z",
      "viewCount": 0,
      "likeCount": 0,
      "commentCount": 0,
      "thumbnail": "https://i.ytimg.com/vi/kLmNoPqRsT2/maxresdefault.jpg",
      "url": "https://www.youtube.com/watch?v=kLmNoPqRsT2"
    }
  ],
  "totalResults": 87,
  "nextPageToken": "EAAaBlBUOkNBSQ",
  "quotaUnits": 3
}
```

Another request: two videos by id and link.

```json
{
  "videos": [
    "aBcDeFgHiJ1",
    "https://youtu.be/kLmNoPqRsT2"
  ]
}
```

## updateVideo

Request: a new title and tags; the description and the rest stay.

```json
{
  "video": "aBcDeFgHiJ1",
  "title": "Connect a CRM to your agent in 5 minutes",
  "tags": [
    "agents",
    "tutorial",
    "crm"
  ]
}
```

Response:

```json
{
  "video": {
    "id": "aBcDeFgHiJ1",
    "title": "Connect a CRM to your agent in 5 minutes",
    "description": "In this video: connecting a CRM to an agent in five minutes.",
    "publishedAt": "2026-12-10T15:00:00Z",
    "channelId": "UCx8bZ3mesherDemo0000001",
    "channelTitle": "Mesher Demo",
    "tags": [
      "agents",
      "tutorial",
      "crm"
    ],
    "categoryId": "28",
    "liveBroadcastContent": "none",
    "privacyStatus": "public",
    "uploadStatus": "processed",
    "madeForKids": false,
    "embeddable": true,
    "license": "youtube",
    "thumbnail": "https://i.ytimg.com/vi/aBcDeFgHiJ1/maxresdefault.jpg",
    "url": "https://www.youtube.com/watch?v=aBcDeFgHiJ1"
  },
  "changed": [
    "title",
    "tags"
  ],
  "quotaUnits": 51
}
```

Another request: schedule a private video to go public on Christmas Eve.

```json
{
  "video": "kLmNoPqRsT2",
  "publishAt": "2026-12-24T09:00:00Z"
}
```

## listPlaylists

Request: your playlists.

```json
{}
```

Response:

```json
{
  "playlists": [
    {
      "id": "PLmesherDemoTutorials01",
      "title": "Tutorials",
      "description": "Every tutorial, newest first.",
      "publishedAt": "2025-02-01T10:00:00Z",
      "channelId": "UCx8bZ3mesherDemo0000001",
      "channelTitle": "Mesher Demo",
      "privacyStatus": "public",
      "itemCount": 24,
      "thumbnail": "https://i.ytimg.com/vi/aBcDeFgHiJ1/hqdefault.jpg",
      "url": "https://www.youtube.com/playlist?list=PLmesherDemoTutorials01"
    }
  ],
  "quotaUnits": 1
}
```

Another request: one playlist with its videos.

```json
{
  "playlist": "PLmesherDemoTutorials01",
  "limit": 1
}
```

Response:

```json
{
  "playlists": [
    {
      "id": "PLmesherDemoTutorials01",
      "title": "Tutorials",
      "description": "Every tutorial, newest first.",
      "publishedAt": "2025-02-01T10:00:00Z",
      "channelId": "UCx8bZ3mesherDemo0000001",
      "channelTitle": "Mesher Demo",
      "privacyStatus": "public",
      "itemCount": 24,
      "thumbnail": "https://i.ytimg.com/vi/aBcDeFgHiJ1/hqdefault.jpg",
      "url": "https://www.youtube.com/playlist?list=PLmesherDemoTutorials01"
    }
  ],
  "items": [
    {
      "itemId": "UExtZXNoZXJEZW1vVHV0b3JpYWxzMDEuNTZCNDRGNkQxMDU1N0NDNg",
      "videoId": "aBcDeFgHiJ1",
      "title": "Connect a CRM to your agent",
      "position": 0,
      "addedAt": "2026-12-10T15:05:12Z",
      "videoOwnerChannelId": "UCx8bZ3mesherDemo0000001",
      "videoOwnerChannelTitle": "Mesher Demo",
      "videoPublishedAt": "2026-12-10T15:00:00Z",
      "privacyStatus": "public",
      "thumbnail": "https://i.ytimg.com/vi/aBcDeFgHiJ1/hqdefault.jpg"
    }
  ],
  "nextPageToken": "EAAaBlBUOkNESQ",
  "quotaUnits": 2
}
```

## managePlaylist

Request: create an unlisted playlist with two videos.

```json
{
  "create": {
    "title": "Best of 2026",
    "description": "Our most watched videos this year.",
    "privacyStatus": "unlisted"
  },
  "addVideos": [
    "aBcDeFgHiJ1",
    "uVwXyZaBcD3"
  ]
}
```

Response:

```json
{
  "playlist": {
    "id": "PLmesherDemoBestOf2026",
    "title": "Best of 2026",
    "description": "Our most watched videos this year.",
    "publishedAt": "2026-12-19T08:00:00Z",
    "channelId": "UCx8bZ3mesherDemo0000001",
    "channelTitle": "Mesher Demo",
    "privacyStatus": "unlisted",
    "itemCount": 2,
    "thumbnail": "https://i.ytimg.com/vi/aBcDeFgHiJ1/hqdefault.jpg",
    "url": "https://www.youtube.com/playlist?list=PLmesherDemoBestOf2026"
  },
  "results": [
    {
      "action": "created",
      "target": "PLmesherDemoBestOf2026",
      "ok": true
    },
    {
      "action": "added",
      "target": "aBcDeFgHiJ1",
      "ok": true
    },
    {
      "action": "added",
      "target": "uVwXyZaBcD3",
      "ok": true
    }
  ],
  "failed": 0,
  "quotaUnits": 151
}
```

Another request: take a video out of a playlist and make it public.

```json
{
  "playlist": "PLmesherDemoTutorials01",
  "removeVideos": [
    "kLmNoPqRsT2"
  ],
  "update": {
    "privacyStatus": "public"
  }
}
```

Another request: delete a playlist.

```json
{
  "playlist": "PLmesherDemoOld",
  "delete": true
}
```

Response:

```json
{
  "results": [
    {
      "action": "deleted",
      "target": "PLmesherDemoOld",
      "ok": true
    }
  ],
  "failed": 0,
  "quotaUnits": 50
}
```

## listComments

Request: the newest comments across your channel.

```json
{
  "limit": 2
}
```

Response:

```json
{
  "threads": [
    {
      "threadId": "UgzKp3wQ8mesher1AaABAg",
      "commentId": "UgzKp3wQ8mesher1AaABAg",
      "author": "@ada",
      "authorChannelId": "UCada0000000000000000001",
      "text": "Does this work with self-hosted CRMs too?",
      "likeCount": 4,
      "publishedAt": "2026-12-11T08:12:00Z",
      "updatedAt": "2026-12-11T08:12:00Z",
      "videoId": "aBcDeFgHiJ1",
      "replyCount": 1,
      "canReply": true,
      "replies": [
        {
          "commentId": "UgzKp3wQ8mesher1AaABAg.9xYz1mesherR1",
          "author": "@mesherdemo",
          "authorChannelId": "UCx8bZ3mesherDemo0000001",
          "text": "Yes: point base_url at your server.",
          "likeCount": 1,
          "publishedAt": "2026-12-11T09:00:00Z",
          "updatedAt": "2026-12-11T09:00:00Z",
          "parentId": "UgzKp3wQ8mesher1AaABAg"
        }
      ]
    },
    {
      "threadId": "UgwHeLd4ReViewMesh2AaABAg",
      "commentId": "UgwHeLd4ReViewMesh2AaABAg",
      "author": "@promo-bot",
      "authorChannelId": "UCbot0000000000000000001",
      "text": "Free followers at example.net",
      "likeCount": 0,
      "publishedAt": "2026-12-12T02:00:00Z",
      "updatedAt": "2026-12-12T02:00:00Z",
      "moderationStatus": "heldForReview",
      "videoId": "aBcDeFgHiJ1",
      "replyCount": 0,
      "canReply": true,
      "replies": []
    }
  ],
  "nextPageToken": "QURTSl9pMk1mZXNoZXI",
  "quotaUnits": 2
}
```

Another request: comments held for review on one video.

```json
{
  "video": "aBcDeFgHiJ1",
  "status": "heldForReview"
}
```

## manageComments

Request: reply to a question and reject a spam comment, banning its author.

```json
{
  "actions": [
    {
      "action": "reply",
      "commentId": "UgzKp3wQ8mesher1AaABAg",
      "text": "Yes: point base_url at your server."
    },
    {
      "action": "reject",
      "commentIds": [
        "UgwHeLd4ReViewMesh2AaABAg"
      ],
      "banAuthor": true
    }
  ]
}
```

Response:

```json
{
  "results": [
    {
      "action": "reply",
      "target": "UgzKp3wQ8mesher1AaABAg",
      "ok": true,
      "comment": {
        "commentId": "UgzKp3wQ8mesher1AaABAg.9xYz1mesherR1",
        "author": "@mesherdemo",
        "authorChannelId": "UCx8bZ3mesherDemo0000001",
        "text": "Yes: point base_url at your server.",
        "likeCount": 0,
        "publishedAt": "2026-12-19T08:30:00Z",
        "updatedAt": "2026-12-19T08:30:00Z",
        "parentId": "UgzKp3wQ8mesher1AaABAg"
      }
    },
    {
      "action": "reject",
      "target": "UgwHeLd4ReViewMesh2AaABAg",
      "ok": true
    }
  ],
  "failed": 0,
  "quotaUnits": 100
}
```

Another request: publish two held comments.

```json
{
  "actions": [
    {
      "action": "publish",
      "commentIds": [
        "UgwHeLd4ReViewMesh2AaABAg",
        "UgxAnother0000000000AaABAg"
      ]
    }
  ]
}
```

## searchYouTube

Request: the most viewed recent videos about AI agents.

```json
{
  "query": "ai agents tutorial",
  "order": "viewCount",
  "publishedAfter": "2026-11-01",
  "limit": 1
}
```

Response:

```json
{
  "results": [
    {
      "kind": "video",
      "id": "uVwXyZaBcD3",
      "title": "Build an agent that answers support tickets",
      "description": "A walk-through of a support agent…",
      "channelId": "UCother000000000000000001",
      "channelTitle": "Agent Lab",
      "publishedAt": "2026-11-02T16:00:00Z",
      "liveBroadcastContent": "none",
      "thumbnail": "https://i.ytimg.com/vi/uVwXyZaBcD3/hqdefault.jpg",
      "url": "https://www.youtube.com/watch?v=uVwXyZaBcD3",
      "duration": "PT14M2S",
      "privacyStatus": "public",
      "viewCount": 48210,
      "likeCount": 2210,
      "commentCount": 188
    }
  ],
  "totalResults": 1000000,
  "nextPageToken": "CAEQAA",
  "searchCalls": 1,
  "quotaUnits": 1
}
```

Another request: your own videos about spreadsheets.

```json
{
  "query": "spreadsheets",
  "mine": true
}
```

## queryAnalytics

Request: daily views, watch time and new subscribers for the last 28 days.

```json
{
  "metrics": [
    "views",
    "estimatedMinutesWatched",
    "subscribersGained"
  ],
  "dimensions": [
    "day"
  ]
}
```

Response:

```json
{
  "startDate": "2026-11-21",
  "endDate": "2026-12-18",
  "columns": [
    {
      "name": "day",
      "columnType": "DIMENSION",
      "dataType": "STRING"
    },
    {
      "name": "views",
      "columnType": "METRIC",
      "dataType": "INTEGER"
    },
    {
      "name": "estimatedMinutesWatched",
      "columnType": "METRIC",
      "dataType": "INTEGER"
    },
    {
      "name": "subscribersGained",
      "columnType": "METRIC",
      "dataType": "INTEGER"
    }
  ],
  "rows": [
    {
      "day": "2026-11-21",
      "views": 1204,
      "estimatedMinutesWatched": 5310,
      "subscribersGained": 18
    },
    {
      "day": "2026-11-22",
      "views": 1388,
      "estimatedMinutesWatched": 6022,
      "subscribersGained": 25
    }
  ],
  "quotaUnits": 0
}
```

Another request: your top videos of the last 30 days.

```json
{
  "metrics": [
    "views",
    "averageViewDuration",
    "likes"
  ],
  "dimensions": [
    "video"
  ],
  "startDate": "30daysAgo",
  "limit": 2
}
```

Response:

```json
{
  "startDate": "2026-11-19",
  "endDate": "2026-12-18",
  "columns": [
    {
      "name": "video",
      "columnType": "DIMENSION",
      "dataType": "STRING"
    },
    {
      "name": "views",
      "columnType": "METRIC",
      "dataType": "INTEGER"
    },
    {
      "name": "averageViewDuration",
      "columnType": "METRIC",
      "dataType": "INTEGER"
    },
    {
      "name": "likes",
      "columnType": "METRIC",
      "dataType": "INTEGER"
    }
  ],
  "rows": [
    {
      "video": "aBcDeFgHiJ1",
      "views": 15230,
      "averageViewDuration": 212,
      "likes": 841,
      "videoTitle": "Connect a CRM to your agent"
    },
    {
      "video": "uVwXyZaBcD3",
      "views": 9012,
      "averageViewDuration": 187,
      "likes": 402,
      "videoTitle": "Agents and email"
    }
  ],
  "quotaUnits": 1
}
```

Another request: where one video's views came from.

```json
{
  "metrics": [
    "views"
  ],
  "dimensions": [
    "insightTrafficSourceType"
  ],
  "filters": {
    "video": [
      "aBcDeFgHiJ1"
    ]
  }
}
```
