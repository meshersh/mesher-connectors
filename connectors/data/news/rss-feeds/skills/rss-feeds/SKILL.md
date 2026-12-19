---
name: rss-feeds
description: "How to use the rss-feeds connector: read any RSS 2.0, RSS 1.0, Atom or JSON Feed by URL as normalised items, find a site's feeds from its home page, merge what is new across many feeds, follow paged and archived feeds, poll with ETag/Last-Modified and filter by date or text, with worked request/response examples for findFeeds, readFeed and latestItems. Use before reading blogs, news sites, status pages, changelogs, podcasts or any feed through mesher, or when chaining feed items in a workflow."
---

# RSS & Atom feeds

| You want | Call | Read from the answer |
|---|---|---|
| The feeds a site offers | `findFeeds` with the site's address | `feeds[].url`, `title`, `format` |
| A feed's latest items | `readFeed` with the feed's address | `items[]` (newest first) |
| The same from a site's page, without finding the feed first | `readFeed` with the page's address | `feedUrl`, `discoveredFrom`, `items[]` |
| Items since a date, or about something | `readFeed` with `since` / `until` / `contains` | `matched`, `items[]` |
| The whole text (or HTML) of each item | `readFeed` with `content: "text"` (or `"html"`) | `items[].content` |
| Older items of a paged or archived feed | `readFeed` with `pages`, or with `url` set to the last `next` | `next` |
| To check whether a feed changed since last time | `readFeed` with the last `etag` and `lastModified` | `notModified` |
| What is new across many feeds | `latestItems` with `feeds` and `since` | `items[].feed`, `feeds[].status` |
| A podcast's episodes and their audio | `readFeed` | `items[].enclosures[].url` |

- **Addresses.** Give a feed's address, or a page that advertises one
  (`<link rel="alternate" type="application/rss+xml">`, also Atom and JSON
  Feed types): `readFeed` and `latestItems` then read the first feed the
  page names (the site's main one) and say where it came from. `findFeeds`
  lists them all, and when a page names none it tries `/feed`, `/rss`,
  `/feed.xml`, `/rss.xml`, `/atom.xml`, `/index.xml` and `/feed.json` on the
  site (`guess: false` to skip). Answers carry `feedUrl`, the feed read after
  redirects and discovery: use it in later calls.
- **What can be reached.** Every address is read over https on port 443:
  `http://`, `feed://` and a bare host (`status.example.io`) are read as
  `https://`. A site that serves only plain http, an IP address or another
  port cannot be reached (the address is refused before anything is sent).
  Up to 5 redirects are followed.
- **One shape for every format.** RSS 2.0 (and 0.9x), RSS 1.0 (RDF), Atom
  1.0 (and 0.3) and JSON Feed 1.1 (and 1.0) all answer `title`, `link`,
  `published`, `updated`, `authors`, `categories`, `summary`, `id`, `image`
  and `enclosures` per item, with the extensions feeds use (Dublin Core,
  `content:encoded`, Media RSS, iTunes images). Dates are RFC 3339 in UTC,
  whatever the feed wrote (`Mon, 14 Dec 2026 12:30:00 EST` reads
  `2026-12-14T17:30:00Z`). HTML in titles and summaries is reduced to text;
  relative links are made absolute. `format` says which format it was.
- **Malformed feeds.** Feeds are read leniently: undeclared prefixes, HTML
  entities (`&nbsp;`, `&rsquo;`), tags left open, a missing namespace, any
  charset (`ISO-8859-1`, `Shift_JIS`…) by byte-order mark, `Content-Type` or
  XML declaration. An address that is neither a feed nor a page that names
  one answers a tool error that says what it is.
- **Filtering and order.** Items come newest first (by published date, else
  updated; undated items last). `since` and `until` take an ISO 8601 date or
  date-time, Unix seconds, `today`, `yesterday`, `7daysAgo` or `24hoursAgo`
  (days start at midnight UTC) and leave out undated items. `contains`
  matches the title, summary and categories in any case. `limit` (default
  50, at most 500) cuts the list; `matched` counts every item that passed and
  `truncated` says some were cut.
- **Content.** By default an item has a plain-text `summary` of at most 500
  characters. `content: "text"` adds the whole content as plain text (up to
  20,000 characters), `content: "html"` as the feed has it (up to 50,000).
- **Paged and archived feeds (RFC 5005).** A feed that links `next` (paged)
  or `prev-archive` (archived) has more items elsewhere: `pages` (1 to 10)
  reads that many pages, stopping as soon as items reach back before `since`.
  `next` in the answer is the page not read yet; JSON Feed's `next_url` works
  the same way.
- **Polling.** Each answer has the feed's `etag` and `lastModified`. Send
  them back (`readFeed`, or as `{url, etag, lastModified}` in `latestItems`'
  `feeds`) and a feed that has not changed answers `notModified: true` with
  no items and costs no download. Use `since` as well: a site that ignores
  the validators sends the whole feed again.
- **Many feeds.** `latestItems` reads up to 25 feeds one after the other,
  one page each, and merges their items. Each item carries its `feed` and
  `feedUrl`; `feeds[]` lists every feed in the order given with `status`
  (`ok`, `notModified` or `error`), its matching `items` count, the
  validators for the next poll and, for an error, what the site answered.
- **Errors.** A site's refusal reads `<host> answered <status>: <text>`
  (the text of an HTML error page), with the address. A tool error also says
  when an address redirects too often or somewhere that cannot be reached.
  Input that cannot work (no URL, an `ftp:` address, `limit` 0, `until`
  before `since`) is refused before anything is sent.

## findFeeds

The feeds a site offers. A page's `<link rel="alternate">` feeds come with `source: "link"` and the format their type names (`rss`, `atom`, `jsonfeed`); an address that is itself a feed answers `source: "self"` with its exact format; when a page advertises none, the usual addresses are tried in turn and the first feed found answers `source: "guess"`.

Request 1 (A blog's home page advertises its feeds):

```json
{
  "url": "https://blog.example.com"
}
```

Response:

```json
{
  "url": "https://blog.example.com/",
  "title": "Example Engineering – Notes from the Example team",
  "feeds": [
    {
      "url": "https://blog.example.com/feed/",
      "title": "Example Engineering » Feed",
      "format": "rss",
      "source": "link"
    },
    {
      "url": "https://blog.example.com/feed/atom/",
      "title": "Example Engineering (Atom)",
      "format": "atom",
      "source": "link"
    }
  ]
}
```

Request 2 (A page that advertises none: the usual addresses are tried):

```json
{
  "url": "www.example.org/news"
}
```

Response:

```json
{
  "url": "https://www.example.org/news",
  "title": "Example Org - News",
  "feeds": [
    {
      "url": "https://www.example.org/rss",
      "title": "Example Org News",
      "format": "rss0.92",
      "source": "guess"
    }
  ]
}
```

Request 3 (An http address that redirects to a feed):

```json
{
  "url": "http://example.com/feed.xml"
}
```

Response:

```json
{
  "url": "https://www.example.com/rss.xml",
  "feeds": [
    {
      "url": "https://www.example.com/rss.xml",
      "title": "Example Café",
      "format": "rss2.0",
      "source": "self"
    }
  ]
}
```

## readFeed

One feed's details and items in one shape whatever the format. A page address reads the first feed it advertises (`discoveredFrom`). Give `etag` and `lastModified` from the last answer to poll: an unchanged feed answers `notModified: true` and no items. `pages` follows RFC 5005 `next` (or `prev-archive`) links while they can hold items after `since`; `next` is where to go on.

Request 1 (An RSS 2.0 feed):

```json
{
  "url": "https://blog.example.com/feed/"
}
```

Response:

```json
{
  "feedUrl": "https://blog.example.com/feed/",
  "format": "rss2.0",
  "title": "Example Engineering",
  "description": "Notes from the Example team",
  "link": "https://blog.example.com/",
  "language": "en-US",
  "updated": "2026-12-18T16:20:00Z",
  "notModified": false,
  "etag": "\"5f2b-1734539\"",
  "lastModified": "Fri, 18 Dec 2026 16:20:00 GMT",
  "matched": 3,
  "truncated": false,
  "items": [
    {
      "title": "Shipping faster with smaller pull requests",
      "link": "https://blog.example.com/2026/12/smaller-pull-requests/",
      "published": "2026-12-18T16:20:00Z",
      "id": "https://blog.example.com/?p=1204",
      "authors": [
        "Ada Lovelace"
      ],
      "categories": [
        "Engineering",
        "Process"
      ],
      "summary": "Why we cap pull requests at 400 lines – and what it did to review times."
    },
    {
      "title": "Episode 12: On-call without burnout",
      "link": "https://blog.example.com/podcast/12/",
      "published": "2026-12-16T09:00:00Z",
      "id": "https://blog.example.com/podcast/12/",
      "authors": [
        "Grace Hopper"
      ],
      "categories": [
        "Podcast"
      ],
      "summary": "Grace talks rotations, runbooks & sleep.",
      "enclosures": [
        {
          "url": "https://cdn.example.com/podcast/12.mp3",
          "type": "audio/mpeg",
          "length": 48213337
        }
      ]
    },
    {
      "title": "Our 2026 reading list",
      "link": "https://blog.example.com/2026/12/reading-list/",
      "published": "2026-12-14T17:30:00Z",
      "id": "https://blog.example.com/2026/12/reading-list/",
      "summary": "Twelve books the team recommends."
    }
  ]
}
```

Request 2 (A site whose page advertises an Atom feed, items since a date with their text):

```json
{
  "url": "status.example.io",
  "since": "2026-12-15",
  "content": "text",
  "limit": 5
}
```

Response:

```json
{
  "feedUrl": "https://status.example.io/history.atom",
  "discoveredFrom": "https://status.example.io/",
  "format": "atom1.0",
  "title": "Example Status - Incident history",
  "link": "https://status.example.io/",
  "language": "en",
  "updated": "2026-12-18T11:42:00Z",
  "notModified": false,
  "matched": 2,
  "truncated": false,
  "items": [
    {
      "title": "Elevated API error rates in eu-west",
      "link": "https://status.example.io/incidents/2291",
      "published": "2026-12-18T10:05:00Z",
      "updated": "2026-12-18T11:42:00Z",
      "id": "tag:status.example.io,2026:Incident/2291",
      "authors": [
        "Example Status"
      ],
      "summary": "Resolved - Error rates are back to normal.\nInvestigating - We are seeing 5xx errors on 3% of API requests.",
      "content": "Resolved - Error rates are back to normal.\nInvestigating - We are seeing 5xx errors on 3% of API requests."
    },
    {
      "title": "Delayed webhooks",
      "link": "https://status.example.io/incidents/2287",
      "published": "2026-12-16T20:30:00Z",
      "updated": "2026-12-16T22:10:00Z",
      "id": "tag:status.example.io,2026:Incident/2287",
      "authors": [
        "Example Status"
      ],
      "categories": [
        "webhooks"
      ],
      "summary": "Webhook deliveries were delayed by up to 40 minutes.",
      "content": "Webhook deliveries were delayed by up to 40 minutes."
    }
  ]
}
```

Request 3 (Polling: the feed has not changed):

```json
{
  "url": "https://blog.example.com/feed/",
  "etag": "\"5f2b-1734539\"",
  "lastModified": "Fri, 18 Dec 2026 16:20:00 GMT"
}
```

Response:

```json
{
  "feedUrl": "https://blog.example.com/feed/",
  "notModified": true,
  "etag": "\"5f2b-1734539\"",
  "lastModified": "Fri, 18 Dec 2026 16:20:00 GMT",
  "matched": 0,
  "truncated": false,
  "items": []
}
```

Request 4 (A JSON Feed, items about releases):

```json
{
  "url": "https://news.example.net/feed.json",
  "contains": "release"
}
```

Response:

```json
{
  "feedUrl": "https://news.example.net/feed.json",
  "format": "jsonfeed1.1",
  "title": "Example Product News",
  "description": "Releases and announcements",
  "link": "https://news.example.net/",
  "language": "en",
  "image": "https://news.example.net/icon-512.png",
  "notModified": false,
  "matched": 2,
  "truncated": false,
  "items": [
    {
      "title": "Release 4.2: offline mode",
      "link": "https://news.example.net/2026/12/17/v4-2",
      "published": "2026-12-17T19:00:00Z",
      "id": "2026-12-17-v4-2",
      "authors": [
        "Example Product Team"
      ],
      "categories": [
        "release",
        "mobile"
      ],
      "summary": "Offline mode, faster sync and 31 fixes.",
      "image": "https://news.example.net/img/v4-2.png"
    },
    {
      "title": "Release 4.1",
      "link": "https://news.example.net/2026/11/30/v4-1",
      "published": "2026-11-30T16:00:00Z",
      "updated": "2026-12-01T08:00:00Z",
      "id": "2026-11-30-v4-1",
      "authors": [
        "Example Product Team"
      ],
      "categories": [
        "release"
      ],
      "summary": "Dark mode and export to CSV.",
      "enclosures": [
        {
          "url": "https://news.example.net/files/4.1-notes.pdf",
          "type": "application/pdf",
          "length": 182044
        }
      ]
    }
  ]
}
```

Request 5 (An RSS 1.0 (RDF) feed, the newest item):

```json
{
  "url": "https://www.example.jp/index.rdf",
  "limit": 1
}
```

Response:

```json
{
  "feedUrl": "https://www.example.jp/index.rdf",
  "format": "rss1.0",
  "title": "Example Japan News",
  "description": "Press releases",
  "link": "https://www.example.jp/",
  "language": "ja",
  "updated": "2026-12-18T09:00:00Z",
  "notModified": false,
  "matched": 2,
  "truncated": true,
  "items": [
    {
      "title": "年末年始の営業について",
      "link": "https://www.example.jp/news/2026/1218.html",
      "published": "2026-12-18T09:00:00Z",
      "id": "https://www.example.jp/news/2026/1218.html",
      "authors": [
        "広報部"
      ],
      "categories": [
        "お知らせ"
      ],
      "summary": "12月29日から1月3日まで休業します。"
    }
  ]
}
```

Request 6 (A paged feed (RFC 5005), back to a date):

```json
{
  "url": "https://changelog.example.com/feed.atom",
  "since": "2026-11-01",
  "pages": 3
}
```

Response:

```json
{
  "feedUrl": "https://changelog.example.com/feed.atom",
  "format": "atom1.0",
  "title": "Example Changelog",
  "link": "https://changelog.example.com/",
  "updated": "2026-12-15T12:00:00Z",
  "notModified": false,
  "matched": 3,
  "truncated": false,
  "next": "https://changelog.example.com/feed.atom?page=3",
  "items": [
    {
      "title": "Audit log export",
      "link": "https://changelog.example.com/318",
      "updated": "2026-12-15T12:00:00Z",
      "id": "urn:changelog:318",
      "authors": [
        "Example Product"
      ],
      "summary": "Export the audit log as CSV or JSON."
    },
    {
      "title": "SAML group sync",
      "link": "https://changelog.example.com/315",
      "updated": "2026-12-03T12:00:00Z",
      "id": "urn:changelog:315",
      "authors": [
        "Example Product"
      ],
      "summary": "Groups from your identity provider now sync every hour."
    },
    {
      "title": "Dark mode",
      "link": "https://changelog.example.com/309",
      "updated": "2026-11-20T12:00:00Z",
      "id": "urn:changelog:309",
      "authors": [
        "Example Product"
      ],
      "summary": "Every page now follows your system's dark mode."
    }
  ]
}
```

## latestItems

What is new across several feeds in one call: items merged newest first, each with its `feed` and `feedUrl`, and `feeds[]` saying how each went (`ok`, `notModified`, or `error` quoting the site). Give a feed as its address, or as `{url, etag, lastModified}` from the last poll's `feeds[]` so an unchanged one costs no download. Reads one page per feed; a page address reads the feed it advertises.

Request 1 (What is new since a date across four feeds, one unchanged and one down):

```json
{
  "feeds": [
    "https://blog.example.com/feed/",
    {
      "url": "https://news.example.net/feed.json",
      "etag": "W/\"7c1-2026-12-17\""
    },
    "https://status.example.io/history.atom",
    "https://down.example.com/rss"
  ],
  "since": "2026-12-16",
  "limit": 3
}
```

Response:

```json
{
  "matched": 4,
  "truncated": true,
  "items": [
    {
      "title": "Shipping faster with smaller pull requests",
      "link": "https://blog.example.com/2026/12/smaller-pull-requests/",
      "published": "2026-12-18T16:20:00Z",
      "feed": "Example Engineering",
      "feedUrl": "https://blog.example.com/feed/",
      "id": "https://blog.example.com/?p=1204",
      "authors": [
        "Ada Lovelace"
      ],
      "categories": [
        "Engineering",
        "Process"
      ],
      "summary": "Why we cap pull requests at 400 lines – and what it did to review times."
    },
    {
      "title": "Elevated API error rates in eu-west",
      "link": "https://status.example.io/incidents/2291",
      "published": "2026-12-18T10:05:00Z",
      "updated": "2026-12-18T11:42:00Z",
      "feed": "Example Status - Incident history",
      "feedUrl": "https://status.example.io/history.atom",
      "id": "tag:status.example.io,2026:Incident/2291",
      "authors": [
        "Example Status"
      ],
      "summary": "Resolved - Error rates are back to normal.\nInvestigating - We are seeing 5xx errors on 3% of API requests."
    },
    {
      "title": "Delayed webhooks",
      "link": "https://status.example.io/incidents/2287",
      "published": "2026-12-16T20:30:00Z",
      "updated": "2026-12-16T22:10:00Z",
      "feed": "Example Status - Incident history",
      "feedUrl": "https://status.example.io/history.atom",
      "id": "tag:status.example.io,2026:Incident/2287",
      "authors": [
        "Example Status"
      ],
      "categories": [
        "webhooks"
      ],
      "summary": "Webhook deliveries were delayed by up to 40 minutes."
    }
  ],
  "feeds": [
    {
      "url": "https://blog.example.com/feed/",
      "feedUrl": "https://blog.example.com/feed/",
      "title": "Example Engineering",
      "status": "ok",
      "items": 2,
      "etag": "\"5f2b-1734539\"",
      "lastModified": "Fri, 18 Dec 2026 16:20:00 GMT"
    },
    {
      "url": "https://news.example.net/feed.json",
      "feedUrl": "https://news.example.net/feed.json",
      "status": "notModified",
      "items": 0,
      "etag": "W/\"7c1-2026-12-17\""
    },
    {
      "url": "https://status.example.io/history.atom",
      "feedUrl": "https://status.example.io/history.atom",
      "title": "Example Status - Incident history",
      "status": "ok",
      "items": 2
    },
    {
      "url": "https://down.example.com/rss",
      "status": "error",
      "items": 0,
      "error": "down.example.com answered 503: 503 Service Unavailable\nNo server is available to handle this request. (GET https://down.example.com/rss)"
    }
  ]
}
```
