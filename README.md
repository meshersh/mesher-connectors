# mesher-connectors

[mesher.sh](https://mesher.sh) connectors for AI model, productivity and
marketing APIs. Each one is a
Rust `wasm32-wasip2` component built on
[mesher-sdk](https://crates.io/crates/mesher-sdk), and the `mesher` host
serves it as an MCP server and as a CLI app. Your API key or sign-in stays with the host,
which adds it to each request after the request leaves the component.

### AI models (`connectors/ai/ai/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`anthropic`](connectors/ai/ai/anthropic) | `x-api-key` | `createMessage` (text, or JSON matching a schema; effort and adaptive thinking), `countTokens`, `listModels` |
| [`google-vertex`](connectors/ai/ai/google-vertex) | Google sign-in (OAuth 2.0) | `generateContent`, `countTokens` (Gemini or Claude, token lists), `embed`, `generateImage` (Gemini or Imagen), `editImage`, `upscaleImage`, `speak` (Gemini TTS), `generateVideo` + `getVideo` (Veo), `chatCompletions` (partner and open models), `createClaudeMessage`, `models`, `batches`, `caches`, `tunings` |
| [`google-vertex-key`](connectors/ai/ai/google-vertex-key) | `x-goog-api-key` | `generateContent` (Gemini on Vertex AI: text, or JSON matching a schema; files by `gs://` URI or base64, Google Search grounding, code execution, function calling, thinking), `countTokens`, `generateImage` (Gemini image models) |
| [`openai`](connectors/ai/ai/openai) | `Authorization: Bearer` | `createResponse` (Responses API: text, or JSON matching a schema; reasoning effort), `createEmbeddings`, `moderate`, `listModels` |
| [`openai-decisions`](connectors/ai/ai/openai-decisions) | `Authorization: Bearer` | OpenAI's Decisions API: `check` (probability a statement is true), `classify` (pick one choice), `score` (rate on ordered levels), `ask` (up to 400 typed questions in one call); text, conversations, JSON and images as input |
| [`typesafe-jev`](connectors/ai/ai/typesafe-jev) | `Authorization: Bearer` | `check` (yes/no probability), `classify` (pick one option), `score` (grade on a rubric), `ask` (several typed questions in one call), `listModels` |

The `aimodels` bundle in [mesher-manifest.json](mesher-manifest.json)
installs four API-key connectors at once: `anthropic`, `google-vertex-key`,
`openai` and `typesafe-jev` (not `google-vertex`, which signs in with Google,
nor `openai-decisions`).

### Public data and learning (`connectors/data/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`rss-feeds`](connectors/data/news/rss-feeds) | None: any public feed over https | `findFeeds` (a site's feeds from its page's autodiscovery links, else the usual feed addresses), `readFeed` (any RSS 2.0, RSS 1.0, Atom or JSON Feed, or the feed a page advertises, as normalised items newest first; since/until/text filters, whole content as text or HTML, paged and archived feeds (RFC 5005), conditional GET with ETag and Last-Modified), `latestItems` (the newest items of up to 25 feeds merged, with each feed's status; unchanged and failing feeds do not stop the others) |

`rss-feeds` can reach any host under a top-level domain over https on port 443 (its allowlist names
every IANA top-level domain but 34 right-to-left IDN ones, which an allowlist entry cannot spell);
`http://` addresses are read over https, and IP addresses and other ports cannot be reached.

### Finance (`connectors/finance/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`maxio`](connectors/finance/payments/maxio) | Maxio Advanced Billing API key (HTTP Basic `<key>:x`, computed by mesher) and your site's subdomain; US (`chargify.com`) or EU (`ebilling.maxio.com`) | `findSubscriptions` (by state, product, customer, coupon, text or a date range; or by reference), `getSubscription` (customer, product, masked payment profile, components with quantities and price points, and the next renewal's preview), `createSubscription` (for an existing or new customer, with components, coupons and collection method), `changeSubscription` (product or price point now or at renewal, component quantities, payment profile, billing date, collection method; steps done are named), `setSubscriptionState` (cancel now or at period end, stop a cancellation, pause, resume, reactivate), `findCustomers`, `getCustomer` (with subscriptions and masked payment profiles), `saveCustomer` (update by id or reference, else create), `findInvoices` (by status, subscription, customers, number or dates; one invoice by uid with lines and payments), `listCatalog` (site, products and components with their price points and tiers), `recordUsage` (metered or event usage on a component) |

### Productivity (`connectors/productivity/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`aircall`](connectors/productivity/communication/aircall) | API ID and API token (HTTP Basic, computed by mesher) | `findCalls` (by time, direction, agent, phone number, tags or missed), `getCall` (comments, tags, transfers, recording links, and with AI Assist the summary, topics, sentiments, action items or transcription), `annotateCall` (a comment and tags), `startCall` (from an agent's Aircall Workspace, or into their dialer), `findContacts` (by phone number or email), `saveContact` (update by id or phone number, else create; add or remove numbers and emails), `getAccount` (users with live availability, numbers, teams, tags) |
| [`discord`](connectors/productivity/communication/discord) | Bot token (`Authorization: Bot`) | `listServers` (servers with their channels), `readMessages`, `sendMessage` (channel or DM; embeds, files, replies, safe mentions), `editMessage`, `deleteMessage`, `react`, `createThread` (thread or forum post), `editChannel`, `findMembers`, `manageRoles` |
| [`freshdesk`](connectors/productivity/customer-support/freshdesk) | API key (HTTP Basic `<key>:X`, computed by mesher) and your Freshdesk subdomain | `findTickets` (filters by status, priority, agent, group, tags, type, dates or a filter query, or a requester's, company's or view's list), `getTicket` (with the whole conversation, requester, company and response times), `createTicket`, `updateTicket` (status, priority, agent, group, tags, fields, a reply and a note in one call), `findContacts`, `saveContact` (update by id or email, else create), `findCompanies`, `searchSolutions` (knowledge base articles as text), `getAccount` (agents, groups, statuses, types, custom fields) |
| [`freshservice`](connectors/productivity/customer-support/freshservice) | API key (HTTP Basic `<key>:X`, computed by mesher) and your Freshservice subdomain | `findTickets` (incidents and service requests by status, priority, urgency, impact, agent, group, requester, tags, dates or a filter query, or a type's or view's list), `getTicket` (with the whole conversation, requester, response times and a service request's items), `createTicket` (incidents), `updateTicket` (status, priority, agent, group, category, tags, fields, a reply and a note in one call), `findCatalogItems` (with an item's request form), `requestCatalogItem`, `findAssets` (by user, serial number, asset tag, type or state), `findPeople` (requesters and agents), `findChanges` (changes and problems), `searchSolutions` (knowledge base articles as text), `getAccount` (agents, groups, departments, statuses, categories, custom fields, workspaces) |
| [`nicereply`](connectors/productivity/customer-support/nicereply) | Nicereply email and API token (HTTP Basic, computed by mesher) | `findResponses` (CSAT, NPS and CES responses by survey, agent, group, time, score, sentiment, comment, tag, customer or ticket), `getResponse` (with its survey, customer, issue status and ticket link), `getScoreSummary` (CSAT, NPS and CES over a window, by agent or survey), `createResponse` (a score and comment, or answers by question), `updateResponse` (answers, tags, agent and issue status in one call), `createAgent`, `findCustomers` (by id, name or email), `getAccount` (surveys with questions, rating thresholds, agents, groups, users, tags, integrations) |
| [`zendesk-qa`](connectors/productivity/customer-support/zendesk-qa) | Custom integration API token (`Authorization: Bearer`) and your Zendesk subdomain | `listWorkspaces` (with users and scorecards), `findUsers`, `listReviews` (by agent, reviewer, scorecard, pass/fail, score), `reviewStats` (IQS, pass rate and score range per agent, reviewer, scorecard or workspace), `listDisputes`, `listCalibrationSessions` (score spread), `listCsat`, `listAutoqa` (reviews, or ratings with averages by category), `searchConversations` (by customer email), `getQuizzes` (with the leaderboard), `importTickets` (tickets with comments, and users), `getImportedTicket`, `deleteImportedTickets` |
| [`zendesk`](connectors/productivity/customer-support/zendesk) | Agent email and API token (HTTP Basic `<email>/token:<token>`, computed by mesher) and your Zendesk subdomain | `findTickets` (Zendesk search with status, assignee, requester, organization, tags and date filters, or a view by id or name), `getTicket` (with the latest comments and named people), `createTicket`, `updateTicket` (status, assignee, tags, fields, a public reply or an internal note, a macro by name, in one update), `findUsers`, `saveUser` (create or update by email), `findOrganizations`, `searchArticles` (Help Center), `getTalkStats` (queue, calls and agents today), `findCalls` (Talk call records) |
| [`google-forms`](connectors/productivity/documents/google-forms) | Google sign-in (OAuth 2.0) | `createForm` (with its questions; optionally published), `getForm`, `addQuestions`, `updateFormInfo`, `updateQuestion` and `deleteQuestion` (by id or title), `publishForm`, `getResponses` (answers by question title; `since` filter, pages) |
| [`microsoft-excel`](connectors/productivity/documents/microsoft-excel) | Microsoft sign-in (OAuth 2.0 with your Entra app, work or school accounts, `Files.ReadWrite.All`), or a pasted Graph access token | `findWorkbooks` (Microsoft Search over OneDrive and SharePoint, KQL), `getWorkbook` (worksheets with their used range, tables with columns and row counts, range names), `readRange` (a sheet's data, an address, a range name or a table, a page of rows at a time; values, text or formulas), `writeRange` (values and formulas from a cell or appended below the data; number format), `addTableRows` (lists or objects by column name), `createWorkbook` (`.xlsx` with named sheets, values and tables), `manageWorksheet` (add with values and a table, rename, delete) |
| [`google-gmail`](connectors/productivity/email/google-gmail) | Google sign-in (OAuth 2.0, `gmail.modify`) | `searchEmails` (Gmail search, whole messages), `readThread`, `sendEmail` (HTML, attachments up to 35 MB), `replyToEmail` (reply all, threaded), `forwardEmail` (with attachments), `saveDraft`, `sendDraft`, `discardDraft`, `organizeEmail` (archive, trash, read, star, labels by id or search), `getAttachment`, `manageLabels`, `getProfile` |
| [`sendgrid`](connectors/productivity/email/sendgrid) | API key (`Authorization: Bearer`); `region` `eu` for EU regional subusers | `sendEmail` (text, HTML or a dynamic template with its data; together or one message each; attachments, scheduling, sandbox), `findTemplates` (with the variables a template needs), `getMarketingSetup` (lists, segments, verified senders, unsubscribe groups, custom fields), `saveContacts` (upsert into lists by name, custom fields by name), `findContacts` (by email or SGQL), `removeContacts` (off a list, or deleted), `getContactJob`, `createSingleSend` (campaign by names; sends or schedules), `scheduleSingleSend` (now, later, cancel), `listSingleSends` (with stats), `getEmailStats` (per day, week, month or category, with rates), `findSuppressions` (why an address gets no email), `removeSuppression` |

`google-gmail` calls the Gmail API itself, so it can send, reply and forward;
Google's remote `gmail` server only drafts.

### Sales and marketing (`connectors/sales-marketing/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`copper`](connectors/sales-marketing/crm/copper) | API key (`X-PW-AccessToken`) and the email of its user (`X-PW-UserEmail`) | `getAccount` (users, pipelines with stages, lead statuses, sources, loss reasons, contact and activity types, custom fields), `findRecords` (people, companies, leads, opportunities, tasks, projects by Copper's filters; ISO dates), `getRecord` (by id or a person by email, with custom fields by name, related records, activities), `saveRecord` (create, update, find-or-create a person by email, upsert a lead), `moveOpportunity` (stage or pipeline by name, won, lost with a reason), `convertLead` (person, company, opportunity in a named stage), `logActivity` (note, call or meeting by type name), `findActivities` (by record, type, date) |
| [`zendesk-sell`](connectors/sales-marketing/crm/zendesk-sell) | Personal access token (`Authorization: Bearer`) | `getAccount` (users, pipelines with stages, loss reasons, call outcomes), `findRecords` (leads, contacts, deals by Sell's filters, owner, stage name), `getRecord` (with notes, open tasks, calls, deals, stage, contact), `saveRecord` (create, update, find-or-create by match), `moveDeal` (stage by name or category, loss reason), `addNote`, `saveTask` (create, complete, reassign), `logCall` (outcome by name), `findActivity` (notes, tasks, calls; overdue, mine) |
| [`appfigures`](connectors/sales-marketing/marketing/appfigures) | Appfigures Personal Access Token (`Authorization: Bearer pat_…`, made at appfigures.com/developers/keys) | `getAccount` (user, plan, daily request usage, linked store accounts), `listProducts` (your apps across stores, with in-app purchases on request), `findProducts` (any app by id, store id or name, with its store listing and SDKs), `updateProduct` (track or hide a product), `getReport` (sales, revenue, subscriptions, ad revenue and spend, payments, estimates, usage, ratings, grouped by product, country, date and more), `listReviews` (filter, sort, translate, star counts), `replyToReview` (reply or withdraw), `getRanks` (category rank history), `getTopCharts` (a store chart by category id or name), `getKeywordRanks` (tracked keywords with a summary), `getFeatured` (one app's placements or a summary), `manageEvents` (list, add, change or delete chart events) |
| [`campaign-monitor`](connectors/sales-marketing/marketing/campaign-monitor) | Campaign Monitor sign-in (OAuth 2.0, your app from Integrations > OAuth Registration) or an API key (`Authorization: Basic`, the key Base64-encoded with `:x`) | `getClient` (clients, time zone, lists with segments, templates), `getList` (stats, custom fields, segments), `createList` (with custom fields), `createSegment` (rule groups), `findSubscribers` (an email in a list with its history or across lists; a list or segment by state), `saveSubscriber` (add or update, custom fields, consent, new email), `removeSubscriber` (unsubscribe or delete), `listCampaigns` (sent, drafts, scheduled), `createCampaign` (draft from HTML at a URL or a template), `sendCampaign` (preview, send now, schedule, unschedule), `getCampaignReport` (summary with rates; opens, clicks, bounces, unsubscribes), `sendTransactionalEmail` (smart email with data, or classic), `getTransactionalEmails` (smart emails with their variables, groups, stats, messages) |
| [`chartbeat`](connectors/sales-marketing/marketing/chartbeat) | `X-CB-AK` header (a Chartbeat API key; the site from `host` or the call) | `getLiveOverview` (concurrents now by activity, source and device, engagement, top pages, referrers, countries, regions, cities), `getLiveTopPages` (by concurrents, engaged time, new or returning visitors or source; in sections or by authors), `runHistoricalQuery` (Advanced Queries over past days: submits, waits and returns the rows, or a queryId to resume), `listRecurringReports`, `getRecurringReport` (latest or a past run's rows, run status, past runs), `createRecurringReport` (daily, weekly or monthly, optionally emailed), `cancelRecurringReport`, `getHeadlineTests` (finished tests' winners, variants, raw data with active tests), `getTopConvertingArticles` (articles credited with subscriptions, registrations, signups) |
| [`facebook-lead-ads`](connectors/sales-marketing/marketing/facebook-lead-ads) | Facebook Login (OAuth 2.0) or `Authorization: Bearer` (system user / Page token) | `listPages` (Pages with their lead forms), `listForms`, `getLeads` (by form or ad, since/until, answers keyed by question), `getLead`, `createForm`, `setFormStatus` (archive/reactivate), `leadWebhook` (leadgen subscription) |
| [`google-ads`](connectors/sales-marketing/marketing/google-ads) | Google sign-in (OAuth 2.0) | `listAccounts`, `query` (GAQL), `performanceReport` (account, campaign, ad group, ad, keyword or search term; money in currency units), `updateCampaign` (pause, enable, remove, rename, daily budget), `manageKeywords` (add, pause, rebid, remove, negatives), `keywordIdeas`, `createSearchCampaign` (paused, one atomic mutate), `mutate` |
| [`google-adsense`](connectors/sales-marketing/marketing/google-adsense) | Google sign-in (OAuth 2.0, read only) | `getAccountStatus` (alerts, policy issues, unpaid balance and payments, sites not ready), `runReport` (earnings, page views, RPM, impressions, clicks by date, site, ad unit, country, device or any dimension; date presets, filters, sorting, comparison with the previous period or year), `runSavedReport` (list and run saved reports), `listAccounts`, `listSites`, `listAdUnits`, `listChannels` (custom and URL channels, linked ad units), `getAdCode` (site-wide or ad unit code, ad blocking recovery tag); an account can be named by publisher ID or name |
| [`google-analytics`](connectors/sales-marketing/marketing/google-analytics) | Google sign-in (OAuth 2.0) | `listProperties` (accounts and GA4 properties, searched by name), `getProperty` (streams and measurement ids, key events, custom dimensions and metrics, retention, Google Ads links), `runReport` (dimensions, metrics, date ranges, filters, order, totals, paging; rows keyed by field), `runRealtimeReport`, `listFields` (metadata and compatibility), `createProperty` (with a web stream), `updateProperty` (settings, data retention, add a web stream), `manageKeyEvents`, `manageCustomDefinitions`; a property can be named by id or name |
| [`google-search-console`](connectors/sales-marketing/marketing/google-search-console) | Google sign-in (OAuth 2.0) | `listSites` (properties and permission levels), `querySearchAnalytics` (clicks, impressions, CTR and position by query, page, country, device, date, search appearance or hour; filters, search type, totals, paging, comparison with the previous period or year), `listSitemaps`, `manageSitemaps` (submit, delete), `inspectUrls` (index status, canonicals, rich results; finds each URL's property), `manageSites` (add, remove); a property can be named loosely (`example.com`) |
| [`gosquared`](connectors/sales-marketing/marketing/gosquared) | `api_key` query parameter (a GoSquared API key; the project from `site_token` or the call) | `listSites`, `getRealtime` (visitors online, active and top pages, sources, countries, devices, the visitors themselves, in one request), `getTrends` (visits, pageviews, uniques, bounce rate per hour, day or month with pages, sources, countries, devices, events and UTM campaigns), `getEcommerce` (revenue, transactions and buyers with products, categories, orders and sources), `searchPeople` (People CRM by text, filters or smart group), `getPerson` (profile, events, devices), `listPeopleFields` (smart groups, property and event types), `updatePerson`, `deletePerson` (optionally blacklisted), `trackEvent`, `trackTransaction`, `listChats`, `getChat`, `replyToChat` (message, note, archive) |
| [`linkedin-ads`](connectors/sales-marketing/marketing/linkedin-ads) | LinkedIn sign-in (OAuth 2.0; 60-day tokens, no refresh for most apps) or `Authorization: Bearer` (a token from LinkedIn's token generator) | `listAdAccounts` (with your role), `listCampaigns` (with their campaign groups), `listCreatives` (review and serving), `createCampaignGroup`, `createCampaign` (draft; budgets in the account's currency, targeting with facets), `updateCampaign` (name, budgets, bid, end, targeting), `setStatus` (pause, activate, archive or delete groups, campaigns and creatives), `createCreative` (sponsor a post or a text ad), `getAdAnalytics` (up to 3 pivots, dates, names, totals with CTR, CPC, CPM), `findTargeting` (facets and their values), `estimateAudience` (audience size, suggested bid and budget) |
| [`matomo`](connectors/sales-marketing/marketing/matomo) | `Authorization: Bearer` (a Matomo auth token; Matomo Cloud or self-hosted 5.4+, the instance address asked at sign-in) | `listSites`, `getOverview` (visits, pageviews, bounce rate, conversions, revenue and orders against the period before), `getReport` (any report: shortcuts such as pages, channels, campaigns, countries, devices, events, products, or any `Module.action`, custom reports and dimensions; segments, sorting, paging, series), `listReports`, `getVisitorLog` (latest visits with their actions, real-time counters, a visitor's profile), `getGoals` (goals with conversions, ecommerce orders and abandoned carts), `manageGoals`, `manageSegments`, `manageSites` (settings, new sites with their tracking code), `manageAnnotations` |

### Social media (`connectors/social-media/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`facebook-pages`](connectors/social-media/social-media/facebook-pages) | Facebook Login (OAuth 2.0) or `Authorization: Bearer` (Page / long-lived user token) | `listPages` (Pages with followers and your tasks), `listPosts` (published, scheduled or the feed, with comment, reaction and share totals), `publishPost` (text, link or photos; now or scheduled), `managePost` (edit, AI label, delete), `listComments` (one post, or the newest posts at once), `manageComment` (reply, hide, unhide, delete), `getInsights` (Page metrics by day, week or 28 days; post lifetime metrics), `listConversations` (Messenger inbox with newest messages), `sendMessage` (reply, human agent, private reply to a comment) |
| [`instagram-business`](connectors/social-media/social-media/instagram-business) | Facebook Login (OAuth 2.0) or `Authorization: Bearer` (Unified Login system-user token, or a user / Page token) | `listAccounts` (the Instagram professional accounts the token reaches, with followers and posts), `listMedia` (posts and reels, stories or posts you are tagged in, with likes, comments and views), `publishPost` (photo, carousel, reel or story: makes the containers, waits for processing and publishes in one call), `manageMedia` (comments on or off, delete), `listComments` (one post, or the newest posts at once), `manageComment` (reply, hide, unhide, delete), `getInsights` (account totals, time series and audience; post metrics), `searchHashtag` (top or recent public posts under a hashtag), `lookupAccount` (another business or creator account's profile and posts) |
| [`youtube`](connectors/social-media/social-media/youtube) | Google sign-in (OAuth 2.0) | `listChannels` (your channel with subscribers, views and uploads playlist), `listVideos` (your uploads, a playlist's videos or videos by id or link, with views, likes, comments, privacy and schedule), `updateVideo` (title, description, tags, category, privacy, schedule; keeps what you leave out), `listPlaylists` (your playlists, or one with its videos), `managePlaylist` (create, edit, delete; add and remove videos), `listComments` (across the channel or on a video, held for review too, or a whole thread), `manageComments` (reply, comment, edit, delete, publish, hold, reject and ban), `searchYouTube` (videos, channels, playlists or your own videos, with statistics), `queryAnalytics` (YouTube Analytics by day, video, country, traffic source and more, with video titles); every answer gives the quota units it spent |

### Software (`connectors/software/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`geckoboard-datasets`](connectors/software/databases/geckoboard-datasets) | HTTP Basic (a Geckoboard API key as username, empty password) | `pushRows` (append, upsert by the dataset's unique key or replace a dataset's rows, or clear it; with fields it creates the dataset first and checks every row before sending; more than 500 rows split into several requests), `defineDataset` (find or create a dataset with its fields and unique key; with recreate, replace one that has other fields), `deleteDataset`, `checkKey` |
| [`redash`](connectors/software/databases/redash) | `Authorization: Key` (a Redash user API key; self-hosted, the instance address asked at sign-in) | `listQueries` (all, yours or archived; by words and tags, with parameters, schedule and last run), `getQuery` (SQL, parameters with saved values, visualizations), `runQuery` (a saved query with its saved parameter values filled in, or ad-hoc SQL on a data source: starts the run, waits for the job and returns the rows, or a jobId to resume), `saveQuery` (create and publish, edit SQL, tags, parameters, schedule; archive), `listDashboards`, `getDashboard` (widgets with their visualization and query; with rows, each widget's data), `saveDashboard` (create, rename, tag, publish, add widgets from visualizations, queries or text, remove widgets, archive), `listDataSources` (with a source's tables and columns), `listAlerts` (state, condition, query), `saveAlert` (create, change, mute, delete) |
| [`snowflake`](connectors/software/databases/snowflake) | `Authorization: Bearer` (a Snowflake programmatic access token; the account identifier asked at sign-in) | `runQuery` (any SQL, or several statements in order as one transaction, with `?` bindings: waits for long statements, reads the result partitions the rows need and returns typed rows, DML counts, or a statementHandle to resume and page), `cancelQuery`, `listObjects` (databases and warehouses, a database's schemas, or a schema's tables and views with row counts and sizes; no warehouse needed), `describeTable` (columns with types, nullability, defaults, keys, comments and masking policies, kind, size, clustering, and sample rows) |
| [`cloudflare-browser-run`](connectors/software/developer-tools/cloudflare-browser-run) | Cloudflare API token (`Authorization: Bearer`, permission Browser Run - Edit; the account ID asked at sign-in) | `readPage` (a rendered page as Markdown, HTML, links, accessibility tree, chosen elements, screenshot), `takeScreenshot` (window, full page or element), `createPdf` (from a page or your HTML), `extractData` (AI extraction into your JSON Schema), `crawlSite` (follows links and sitemap; waits, then answers pages or a crawlId), `getCrawl`, `cancelCrawl`, `runBrowserScript` (Playwright, Puppeteer or CDP in a new or open browser, with a snapshot or picture after it), `openBrowser` (stays open, with a live link to log in by), `getLiveView`, `listBrowsers` (with tabs), `closeBrowsers`, `getRecording` (pages visited, network requests) |
| [`pingdom`](connectors/software/developer-tools/pingdom) | Pingdom API token (`Authorization: Bearer`, made at my.pingdom.com/app/api-tokens) | `listChecks` (uptime and transaction checks with status counts; by tag, status, text), `getCheck` (settings, contacts, teams; passwords hidden), `createCheck` (HTTP, HTTP custom, TCP, ping, DNS, UDP, SMTP, POP3, IMAP or a transaction check from steps; a URL is split into host, path, port and encryption), `updateCheck` (changes only what you give; tags added or replaced), `pauseChecks` and `deleteChecks` (by id or tag, a result for each), `getCheckReport` (uptime percent, up and down time, average response, outages and intervals over a period), `getCheckResults` (raw probe results with probe names), `listAlerts` (alerts sent, by check, contact, status and channel), `listMaintenance`, `scheduleMaintenance`, `updateMaintenance` (a window or one occurrence), `deleteMaintenance`, `listContacts` (contacts with their targets, teams), `saveContact` (email and SMS targets by severity), `saveTeam` (members set, added or removed), `deleteContacts`, `runTest` (a single test or traceroute from a probe or region), `getAccount` (SMS credits, check slots, probes) |
| [`statuscake`](connectors/software/developer-tools/statuscake) | StatusCake API token (`Authorization: Bearer`, made at app.statuscake.com/User.php) | `listChecks` (uptime, pagespeed, SSL and heartbeat checks with status counts and SSL days left; by kind, status, tag, text), `getCheck` (every setting: servers, certificate, ping URL), `createCheck` (any kind, with sensible defaults; a heartbeat check's ping URL), `updateCheck` (changes only what you give; lists replaced or cleared), `pauseChecks` (by check or tag) and `deleteChecks` (a result for each), `getCheckHistory` (an uptime check's up and down periods with uptime percent and downtime, alerts sent and test results; a pagespeed check's runs and aggregates), `listMaintenanceWindows`, `saveMaintenanceWindow` (once or repeating, by check or tag, in local time), `deleteMaintenanceWindows`, `listContactGroups`, `saveContactGroup` (emails, mobile numbers, integrations, webhook), `deleteContactGroups`, `listLocations` (region codes and server IPs) |
| [`teamcity`](connectors/software/developer-tools/teamcity) | `Authorization: Bearer` (a TeamCity access token; TeamCity Cloud or self-hosted, the server address asked at sign-in) | `listProjects` (projects and build configurations with each one's last build; which are failing), `listBuilds` (queued, running and finished builds by configuration, project, branch, state, status, user, agent, tag or time), `getBuild` (one build by id, build number or latest, with failed tests and stack traces, build problems, changes and the log tail), `listFailures` (tests and problems failing now under a project), `triggerBuild` (branch, parameters, comment, tags, agent, clean sources, rebuilt dependencies), `cancelBuild` (queued or running, optionally requeued), `listAgents` (busy, idle, disconnected, disabled with why; queue length), `updateAgent` (enable, disable, authorize) |
| [`okta`](connectors/software/security/okta) | `Authorization: SSWS` (an Okta API token; the org asked at sign-in) | `findUsers` (by name, email, status, profile attribute or group), `getUser` (profile, groups, apps, factors, admin roles), `createUser` (in groups, with an activation email), `updateUser` (changes only what you give), `changeUserStatus` (activate, suspend, unlock, deactivate, reset password or factors, sign out), `findGroups`, `getGroup` (members, apps, the rules that fill it), `saveGroup` (create or change), `changeGroupMembers`, `findApps`, `getApp` (who has it, directly or through a group), `changeAppAssignments` (users and groups), `searchSystemLog` (sign-ins and admin changes by user, type, outcome, IP address, target, time), `listPolicies` (with their rules), `getAccount` (who the token acts as) |

### Utilities (`connectors/utilities/`)

| Connector | Key | Tools |
| --- | --- | --- |
| [`language-detector`](connectors/utilities/utilities/language-detector) | None: works offline | `detectLanguage` (the likely languages of a text, ranked with calibrated probabilities, among 70 or the ones the call allows), `detectBatch` (the same for up to 500 texts, with a count per language) |

### Remote MCP servers (`remote-connectors/`)

Hosted MCP servers that the catalog lists next to the components. Nothing is
built or downloaded: adding one points the host at its URL, and the host
signs in with the server's own OAuth (or sends an API key, for a server
whose file has an `apiKey`: see below).

| Server | Filed under | URL | What it does |
| --- | --- | --- | --- |
| [`stripe`](remote-connectors/finance/payments/stripe/remote-connector.json) | finance/payments | `https://mcp.stripe.com` | Stripe API (payments, invoices, subscriptions, disputes), analytics, docs search |
| [`google-calendar`](remote-connectors/productivity/calendar/google-calendar/remote-connector.json) | productivity/calendar | `https://calendarmcp.googleapis.com/mcp/v1self` | Calendars, events, free/busy |
| [`google-drive`](remote-connectors/productivity/cloud-storage/google-drive/remote-connector.json) | productivity/cloud-storage | `https://drivemcp.googleapis.com/mcp/v1self` | Search, read, create and organise Drive files |
| [`google-chat`](remote-connectors/productivity/communication/google-chat/remote-connector.json) | productivity/communication | `https://chatmcp.googleapis.com/mcp/v1self` | Chat spaces, members and messages |
| [`google-people`](remote-connectors/productivity/communication/google-people/remote-connector.json) | productivity/communication | `https://people.googleapis.com/mcp/v1` | Profile, contacts and directory (Developer Preview) |
| [`google-docs`](remote-connectors/productivity/documents/google-docs/remote-connector.json) | productivity/documents | `https://docsmcp.googleapis.com/mcp/v1self` | Read and update Docs |
| [`google-sheets`](remote-connectors/productivity/documents/google-sheets/remote-connector.json) | productivity/documents | `https://sheetsmcp.googleapis.com/mcp/v1self` | Read and write Sheets |
| [`google-slides`](remote-connectors/productivity/documents/google-slides/remote-connector.json) | productivity/documents | `https://slidesmcp.googleapis.com/mcp/v1self` | Read and update Slides |
| [`gmail`](remote-connectors/productivity/email/gmail/remote-connector.json) | productivity/email | `https://gmailmcp.googleapis.com/mcp/v1self` | Threads, messages, drafts, labels, filters |
| [`atlassian`](remote-connectors/productivity/project-management/atlassian/remote-connector.json) | productivity/project-management | `https://mcp.atlassian.com/v2/mcp` | Jira, Confluence, Jira Service Management, Bitbucket and Loom (Rovo) |
| [`google-tasks`](remote-connectors/productivity/project-management/google-tasks/remote-connector.json) | productivity/project-management | `https://tasksmcp.googleapis.com/mcp/v1self` | Task lists and tasks |
| [`linear`](remote-connectors/productivity/project-management/linear/remote-connector.json) | productivity/project-management | `https://mcp.linear.app/mcp` | Issues, projects and comments |
| [`clickhouse`](remote-connectors/software/databases/clickhouse/remote-connector.json) | software/databases | `https://mcp.clickhouse.cloud/mcp` | ClickHouse Cloud, read-only: SQL, schemas, services, backups, ClickPipes |
| [`cockroachdb`](remote-connectors/software/databases/cockroachdb/remote-connector.json) | software/databases | `https://cockroachlabs.cloud/mcp` | CockroachDB Cloud clusters, schemas and SQL |
| [`neon`](remote-connectors/software/databases/neon/remote-connector.json) | software/databases | `https://mcp.neon.tech/mcp` | Neon Postgres projects, branches, SQL and schemas |
| [`planetscale`](remote-connectors/software/databases/planetscale/remote-connector.json) | software/databases | `https://mcp.pscale.dev/mcp/planetscale` | PlanetScale Vitess (MySQL) and Postgres: databases, branches, queries, Insights |
| [`betterstack`](remote-connectors/software/developer-tools/betterstack/remote-connector.json) | software/developer-tools | `https://mcp.betterstack.com` | Incidents, on-call, logs and telemetry |
| [`bugsnag`](remote-connectors/software/developer-tools/bugsnag/remote-connector.json) | software/developer-tools | `https://bugsnag.mcp.smartbear.com/mcp` | Errors, events, stack traces, performance traces and releases |
| [`buildkite`](remote-connectors/software/developer-tools/buildkite/remote-connector.json) | software/developer-tools | `https://mcp.buildkite.com/mcp` | Pipelines, builds, jobs, logs and Test Engine data |
| [`checkly`](remote-connectors/software/developer-tools/checkly/remote-connector.json) | software/developer-tools | `https://api.checklyhq.com/mcp` | Checks, results, test sessions, status pages and their incidents (API key) |
| [`circleci`](remote-connectors/software/developer-tools/circleci/remote-connector.json) | software/developer-tools | `https://mcp.circleci.com/v1/mcp` | Pipeline runs, workflows, jobs, logs, test results and artifacts |
| [`cloudflare`](remote-connectors/software/developer-tools/cloudflare/remote-connector.json) | software/developer-tools | `https://mcp.cloudflare.com/mcp` | The whole Cloudflare API and its developer docs (Code Mode) |
| [`datadog-eu`](remote-connectors/software/developer-tools/datadog-eu/remote-connector.json) | software/developer-tools | `https://mcp.datadoghq.eu/v1/mcp` | Datadog (EU): the EU1 site |
| [`datadog`](remote-connectors/software/developer-tools/datadog/remote-connector.json) | software/developer-tools | `https://mcp.datadoghq.com/v1/mcp` | Datadog (US1): metrics, logs, traces, monitors and dashboards (other sites in its description) |
| [`fly-io`](remote-connectors/software/developer-tools/fly-io/remote-connector.json) | software/developer-tools | `https://mcp.fly.io` | Machines, volumes, app secrets, Managed Postgres and Sprites |
| [`github`](remote-connectors/software/developer-tools/github/remote-connector.json) | software/developer-tools | `https://api.githubcopilot.com/mcp/` | Repositories, issues, pull requests, code search, users and teams |
| [`gitlab`](remote-connectors/software/developer-tools/gitlab/remote-connector.json) | software/developer-tools | `https://gitlab.com/api/v4/mcp` | Projects, issues, merge requests, work items, CI |
| [`grafana`](remote-connectors/software/developer-tools/grafana/remote-connector.json) | software/developer-tools | `https://mcp.grafana.com/mcp` | Metrics, logs, traces, alerts and incidents in a Grafana Cloud stack |
| [`hcp-terraform`](remote-connectors/software/developer-tools/hcp-terraform/remote-connector.json) | software/developer-tools | `https://mcp.terraform.io/mcp` | HCP Terraform workspaces, runs and variables, Terraform Registry (US organizations; API token) |
| [`heroku`](remote-connectors/software/developer-tools/heroku/remote-connector.json) | software/developer-tools | `https://mcp.heroku.com/mcp` | Work on the apps in your Heroku account |
| [`honeycomb-eu`](remote-connectors/software/developer-tools/honeycomb-eu/remote-connector.json) | software/developer-tools | `https://mcp.eu1.honeycomb.io/mcp` | Honeycomb (EU): the EU region |
| [`honeycomb`](remote-connectors/software/developer-tools/honeycomb/remote-connector.json) | software/developer-tools | `https://mcp.honeycomb.io/mcp` | Honeycomb (US): query and explore telemetry |
| [`incident-io`](remote-connectors/software/developer-tools/incident-io/remote-connector.json) | software/developer-tools | `https://mcp.incident.io/mcp` | Incidents, alerts and on-call |
| [`launchdarkly`](remote-connectors/software/developer-tools/launchdarkly/remote-connector.json) | software/developer-tools | `https://mcp.launchdarkly.com/mcp` | Feature flags, approvals, AgentControl configs, experiments, releases and observability |
| [`netlify`](remote-connectors/software/developer-tools/netlify/remote-connector.json) | software/developer-tools | `https://mcp.netlify.com/mcp` | Netlify expertise and the Netlify CLI: deploys and projects |
| [`newrelic-eu`](remote-connectors/software/developer-tools/newrelic-eu/remote-connector.json) | software/developer-tools | `https://mcp.eu.newrelic.com/mcp/` | New Relic (EU): the EU region |
| [`newrelic`](remote-connectors/software/developer-tools/newrelic/remote-connector.json) | software/developer-tools | `https://mcp.newrelic.com/mcp/` | New Relic (US): NRQL, alerts and deployments (JP in its description) |
| [`pagerduty-eu`](remote-connectors/software/developer-tools/pagerduty-eu/remote-connector.json) | software/developer-tools | `https://mcp.eu.pagerduty.com/mcp` | PagerDuty (EU): the EU service region |
| [`pagerduty`](remote-connectors/software/developer-tools/pagerduty/remote-connector.json) | software/developer-tools | `https://mcp.pagerduty.com/mcp` | PagerDuty (US): incidents, on-call, services, escalation policies, change events |
| [`railway`](remote-connectors/software/developer-tools/railway/remote-connector.json) | software/developer-tools | `https://mcp.railway.com` | Projects, services, deployments, databases, feature flags, observability and automations |
| [`render`](remote-connectors/software/developer-tools/render/remote-connector.json) | software/developer-tools | `https://mcp.render.com/mcp` | Services, deploys, logs, metrics, Postgres and Key Value (API key) |
| [`rootly`](remote-connectors/software/developer-tools/rootly/remote-connector.json) | software/developer-tools | `https://mcp.rootly.com/mcp` | Incidents, alerts, on-call, workflows, status pages |
| [`sentry`](remote-connectors/software/developer-tools/sentry/remote-connector.json) | software/developer-tools | `https://mcp.sentry.dev/mcp` | Errors, performance, issue triage, projects |
| [`sonarqube-cloud-us`](remote-connectors/software/developer-tools/sonarqube-cloud-us/remote-connector.json) | software/developer-tools | `https://api.sonarqube.us/mcp` | SonarQube Cloud (US): the US region (API key) |
| [`sonarqube-cloud`](remote-connectors/software/developer-tools/sonarqube-cloud/remote-connector.json) | software/developer-tools | `https://api.sonarcloud.io/mcp` | SonarQube Cloud (EU): projects, issues, quality gates, measures, security hotspots (API key; the AU region in its description) |
| [`supabase`](remote-connectors/software/developer-tools/supabase/remote-connector.json) | software/developer-tools | `https://mcp.supabase.com/mcp` | Tables, SQL, migrations, logs, Edge Functions, projects and branches |
| [`google-workspace-search`](remote-connectors/software/search/google-workspace-search/remote-connector.json) | software/search | `https://workspacemcp.googleapis.com/mcp/v1self` | Search across Gmail, Drive, Calendar and Chat (Developer Preview) |
| [`snyk-evo`](remote-connectors/software/security/snyk-evo/remote-connector.json) | software/security | `https://evo.snyk.io/mcp` | Evo by Snyk AI governance: read data, change policies |

A further 960 vendor-hosted servers, from the public
[Anthropic connector directory](https://api.anthropic.com/api/directory/plugins),
sit in the same folders, each filed under its group and category, and are not
in the table above. Each was probed live before it was added, with an
unauthenticated MCP `initialize` call, and only two kinds were kept: 898
answer `401` and publish OAuth metadata whose authorization server registers
clients on the fly, so their files have no `oauth` or `apiKey`: mesher signs in
with the server's own OAuth, like `linear`. 62 answer MCP and list their
tools with no credentials at all, and the directory lists them without
sign-in; their descriptions end with "Needs no sign-in" (a tool that needs a
login may still ask for one when it is called). A server whose authorization
server registers no clients (client ID metadata documents only, or a
pre-registered client), that needs an API key, that is built for one AI
client (a `claude` or `anthropic` path or host), that could not be reached,
or that needs credentials the file cannot describe (AWS SigV4) is not listed.
A server with regional endpoints is one entry per endpoint, for example
`zoho-crm-eu`.

The `gmail` and `google-*` servers are Google's own Workspace MCP servers
([list](https://docs.cloud.google.com/mcp/supported-products)), on their
`/mcp/v1self` endpoints: those leave out the tools that need form
elicitation (Gmail's send, reply and forward, for example), which mesher
does not answer. Google registers no OAuth clients on the fly, so each file's
`oauth` names the scopes from Google's setup guides, asks for offline access
and the client secret: create a Web application client in the Google Cloud
console (tick "Use this client for an AI-powered agent", add mesher's
callback as its redirect URI) in a project with each product's API and MCP
API enabled. The `googleworkspace` bundle installs all ten and asks for that
client once; each server then signs in on its own. Their `icons` are
Google's product logos (from `gstatic.com/images/branding/product`; the
Google "G" for Workspace search and the bundle), 48x48, in an `icon.png`
beside each file, because the servers declare none.

The `buildkite`, `datadog`, `datadog-eu`, `heroku`, `honeycomb`,
`honeycomb-eu`, `netlify`, `newrelic` and `newrelic-eu` servers are each
vendor's own hosted MCP server. They register mesher as an
OAuth client on the fly, so they need no `oauth` key: adding one asks you to
sign in with your account there. Datadog, Honeycomb and New Relic run one
server per region or site, and an account works only on its own. A person
in Simple mode cannot type a URL, so each EU server is an entry of its own,
with the same logo, and both entries name their region in the title:
"Datadog (US1)" and "Datadog (EU)", "Honeycomb (US)" and "Honeycomb (EU)",
"New Relic (US)" and "New Relic (EU)". The other sites (Datadog US3, US5,
AP1, AP2 and UK1, New Relic JP) are named in the descriptions, to add by URL
in Advanced mode. Their `icons` are the logos the intakes in
meshersh/mesher-intakes use (Netlify's from its own site, a white mark on a
dark tile that stays visible on dark backgrounds), 48x48.

The incident and on-call servers are each vendor's own hosted MCP server
([Better Stack](https://betterstack.com/docs/getting-started/integrations/mcp/),
[Grafana Cloud](https://grafana.com/docs/grafana-cloud/ai-tools/mcp-servers/cloud-mcp/),
[incident.io](https://docs.incident.io/ai/remote-mcp),
[PagerDuty](https://docs.pagerduty.com/ai-automation/advance/pagerduty-mcp-server),
[Rootly](https://docs.rootly.com/integrations/mcp-server)). All but PagerDuty
register mesher as a client on the fly; PagerDuty does not, so its file asks
for the client ID and secret of a Scoped OAuth app you register in PagerDuty
with mesher's redirect URL (`<your mesher URL>/oauth/callback`), in the
account's own service region: `pagerduty` ("PagerDuty (US)") and
`pagerduty-eu` ("PagerDuty (EU)") are entries of their own. Each
description names what must be set up first (incident.io: an admin enables
MCP and allows mesher's redirect domain; Grafana Cloud: the MCP server
enabled on the stack, Grafana Assistant, the stack URL at sign-in) and the
other URLs (Rootly Code Mode and toolsets, Better Stack
read-only, Grafana per-stack). Their icons are the vendors' own logos, 48x48.

The `atlassian`, `circleci`, `gitlab`, `linear`, `sentry`, `snyk-evo` and
`supabase` servers are the vendors' own hosted MCP servers, and their
authorization servers register clients on the fly, so they need no setup in
mesher. GitHub

`stripe` servers are the vendors' own hosted MCP servers, and their authorization

The `atlassian`, `circleci`, `cloudflare`, `gitlab`, `linear`, `sentry` and `snyk-evo`

The `atlassian`, `bugsnag`, `circleci`, `gitlab`, `linear`, `sentry` and
`snyk-evo` servers are the vendors' own hosted MCP servers (`bugsnag` is
SmartBear's, for BugSnag), and their authorization servers register clients
on the fly, so they need no setup in mesher. GitHub

The `launchdarkly` server is LaunchDarkly's own hosted MCP server
([docs](https://launchdarkly.com/docs/home/getting-started/mcp-hosted)). Its authorization
server registers clients on the fly, so the file needs no `oauth` key; it acts with the
permissions of the member who signs in. It is not available on LaunchDarkly's EU instance or in
federal environments, which LaunchDarkly points to its local server instead. Its icon is the
LaunchDarkly mark from its documentation site, 48x48.

The `atlassian`, `circleci`, `gitlab`, `linear`, `sentry` and `snyk-evo`
servers are the vendors' own hosted MCP servers, and their authorization
servers register clients on the fly, so they need no setup in mesher. GitHub
registers no OAuth clients on the fly: `github`'s `oauth` asks for a client
and its secret (a GitHub OAuth App with `<your mesher address>/oauth/callback`
as its Authorization callback URL) and only the `repo` and `read:org` scopes
its default toolsets use, not the ten GitHub's metadata lists. `github`
also takes a key: a classic or fine-grained personal access token, sent as
`Authorization: Bearer <token>`, for those who would rather not make an
OAuth App (a wrong token is refused at `initialize`, so no key check).
Cloudflare's
server asks only for read access to your user and accounts (`user:read
account:read`, its sign-in challenge); its consent screen lets you pick a
broader access preset or edit the scopes. Their `icons` are
the products' own logos, 48x48, in an `icon.png` beside each file.

The `fly-io` server is Fly.io's own hosted MCP server
([setup](https://docs.fly.io/model-context-protocol/setup-agent),
[guide](https://mcp.fly.io/guide.md)), reached over Streamable HTTP at
`https://mcp.fly.io`. Its authorization server (`https://fly.io/mcp/oauth`)
registers mesher as a client on the fly, and Fly.io's consent screen chooses
the organizations, apps, products and operations the connection gets, so its
file has no `oauth`. Its icon is the Fly.io logo from Simple Icons, 48x48.

The `railway` server is Railway's own hosted MCP server
([MCP server](https://docs.railway.com/ai/mcp-server)), which OAuth clients
reach directly at `https://mcp.railway.com` over Streamable HTTP. Its
authorization server registers mesher as a client on the fly, and the
consent screen lets you pick the workspaces and projects it reaches. Its
access tokens last an hour, and Railway issues a refresh token only when the
sign-in asks for `offline_access` with `prompt=consent`
([Login & tokens](https://docs.railway.com/integrations/oauth/login-and-tokens)),
so its `oauth` asks for `workspace:member` (the scope the server names) and
`offline_access`, with `prompt=consent`. Its icon is the logo of the
`railway` intake in meshersh/mesher-intakes, 48x48.

The `clickhouse`, `cockroachdb`, `neon` and `planetscale` servers are the database vendors' own hosted MCP servers
([ClickHouse Cloud](https://clickhouse.com/docs/products/cloud/features/ai-ml/remote-mcp),
[CockroachDB Cloud](https://www.cockroachlabs.com/docs/cockroachcloud/connect-to-the-cockroachdb-cloud-mcp-server),
[Neon](https://neon.com/docs/ai/neon-mcp-server),
[PlanetScale](https://planetscale.com/docs/mcp-server)). Their authorization servers
register mesher as a client on the fly, and their consent screens pick what
the connection reaches (read-only or read and write, organizations,
clusters or databases), so their files have no `oauth`; mesher asks for
the scopes each server names (none for Neon and PlanetScale). Each
description names what must be set up first (ClickHouse Cloud: MCP turned on per service; CockroachDB Cloud: a cluster role, and maybe the callback URL
allowed under Governance › OAuth apps) and the URL options that narrow it
(Neon `readonly` and `projectId`,
PlanetScale's insights-only server). MongoDB Atlas hosts one too
(`https://mcp.mongodb.com`), but its authorization server registers no
clients on the fly (Client ID Metadata Documents only) and takes no static
key, so mesher cannot sign in to it yet. Their icons are the vendors' own
marks, 48x48.

Twenty-one business-app servers, each the vendor's own, were probed live
(an unauthenticated `initialize`, their RFC 9728 and RFC 8414 metadata, and
a registration with a loopback callback) and checked against the vendor's
setup docs:

- `notion`, `typeform`, `monday`, `flodesk`, `leadpages`, `wpforms`
  (WPForms through SeedProd's WPVibe), `honeybook`, `thinkific`,
  `callrail`, `circle`, `intercom` and `intercom-eu` register mesher as a
  client on the fly, so their files have no `oauth`. Some vendors gate the
  callback: monday.com's admin approves each new client and callback,
  Intercom allows loopback callbacks and others only through its support,
  and Circle allows loopback callbacks and others once a community admin
  adds them (Settings › Developers). Intercom runs one server per region,
  so the EU one is an entry of its own and both titles name their region.
- `slack`, `hubspot`, `asana`, `zoom` and `docusign` register no clients on
  the fly and need a client secret, so their `oauth` sets
  `clientSecretRequired`; each description says where to create the app
  (a Slack internal app, a HubSpot MCP connector, an Asana MCP app, a Zoom
  General app, a Docusign integration key on its MCP allowlist).
  `docusign` asks for the six scopes Docusign's custom-connector guide
  names; the others ask for what their servers list (Asana's MCP apps take
  only `default`, HubSpot's derive their scopes from the tools granted).
- `xero` needs a Xero PKCE app, which has no secret, so its file has no
  `oauth`: mesher asks for the client ID.
- `salesforce` is the hosted `sobject-all` server. Salesforce's
  authorization server lists a registration endpoint that refuses
  anonymous clients (`invalid_client`), so a person gives the consumer key
  of their External Client App (or Headless Toolkit agent) as the client
  ID; the read-only, no-delete and sandbox URLs are in its description.
- `dropbox` registers a client on the fly for loopback callbacks only, so a
  hosted mesher needs a Dropbox app of its own; its `oauth` adds
  `token_access_type=offline`, without which Dropbox issues no refresh
  token.
- `spoki` takes a key (below).

Left out, with the reason: Cognito Forms, QuickBooks Online and WhatsApp
Business (Meta) serve only the AI clients they list; Constant Contact
(`https://mcp.apps.constantcontact.com/cc_public_api/mcp`) takes Client ID
Metadata Documents only; Jobber documents no way to bring a client; Zendesk,
Freshdesk, Gravity Forms and WooCommerce serve one URL per account or site; Microsoft
Work IQ (`https://workiq.svc.cloud.microsoft/mcp`: Outlook, OneDrive,
SharePoint and Teams) names the authorization server
`https://login.microsoftonline.com/organizations/v2.0`, whose metadata gives
the issuer `https://login.microsoftonline.com/{tenantid}/v2.0`, which mesher
refuses as a mismatch; and the Microsoft Teams server is legacy and per
tenant.

Four more vendors' own servers need the person's own OAuth app, or a
mesher on the person's own machine. Each was probed live the same way:

- `meta-ads` (`https://mcp.facebook.com/ads`): Meta's registration
  endpoint answers `invalid_client_metadata` ("Dynamic registration is not
  available for this client") to every client it does not list, so the
  person gives the ID of a Meta app of their own (use case "Create & manage
  ads with ads MCP server", mesher's callback in its Facebook Login for
  Business settings) as the OAuth client ID. It is a public client with
  PKCE, so no secret; its `oauth` asks for the seven permissions Meta's
  setup guide names (`ads_mcp_management`, `ads_read`, `ads_management`,
  `catalog_management`, `business_management`, `pages_show_list`,
  `instagram_basic`), not the ten its metadata lists. Meta grants no
  refresh token. Its icon is Meta's mark.
- `google-cloud-sql` (`https://sqladmin.googleapis.com/mcp`) is Google's
  Cloud SQL server, for MySQL, PostgreSQL and SQL Server. Like the
  Workspace servers above, it needs a Google OAuth client and its secret,
  with offline access. It asks for `cloud-platform`, not just `cloudsql`
  (the one scope its metadata lists), because a built-in database user's
  password is read from Secret Manager during the call. The server lists
  its tools without a token and asks for one only when a tool is called.
- `aws-<region>` (eight entries, one per region:
  `https://aws-mcp.<region>.api.aws/mcp?oauth=initialize`) is the AWS MCP
  Server, which reaches every AWS API (CloudWatch, Amazon Connect, the
  Redshift Data API) through one script tool. Without `?oauth=initialize`
  it initializes and lists its tools with no token, and mesher would not
  ask to sign in.
- `vimeo` (`https://mcp.vimeo.com/mcp`) registers every client as one
  shared app.

AWS Sign-in and Vimeo accept only loopback callbacks (`127.0.0.1` or
`localhost`, any port) and the hosted AI clients they list. A hosted
mesher's https callback is refused (`invalid_redirect_uri`, `redirect_uri
not allowed`). A remote file has no field to say so, and neither the catalog
nor mesher checks callbacks. So these entries are listed like any other,
and their descriptions say "Works with a local mesher only". The CLI signs
in on `http://127.0.0.1:<port>/oauth/callback`. Unlike `dropbox`, which
also accepts a Dropbox app of the person's own, neither has a fallback for
a hosted mesher.

`intuit-accountant-suite` (`https://mcp.quickbooks.intuit.com/mcp/accountant`)
was removed in December 2026. Intuit's edge answers `403 Access Denied` to
every request without an `Authorization` header, including the first,
unauthenticated `initialize` call and the path's RFC 9728 metadata. A
dummy bearer token gets `401` with no `resource_metadata`. So mesher cannot
find the sign-in (`mesher install` stops at "the server refused the
credential (403)"). Its registration endpoint answers 403 too. QuickBooks'
developer-beta server sits behind the same edge.
`tiktok-for-business` now uses TikTok's documented progressive-disclosure
URL (`.../open_mcp/tt-ads-mcp-layer`), in place of the undocumented
`tt-ads-mcp-layer-anthropic`, which probes the same.

#### Servers that take an API key (`apiKey`)

Some hosted servers have no OAuth and take only an API key; others take a
key beside their OAuth sign-in. Their file says how to send it, in `apiKey`.
A server that takes a bearer token:

```json
"apiKey": {
  "header": "Authorization",
  "prefix": "Bearer ",
  "label": "Monitor API token",
  "help": "Account Settings › API Tokens. A read-only token is enough.",
  "docsUrl": "https://docs.monitor.example/api/tokens/"
}
```

A server that takes two keys, each in a header of its own, with no prefix:

```json
"apiKey": {
  "header": "X-Api-Key",
  "label": "Monitor API key",
  "help": "Organization Settings › API Keys. Any key of the organization works.",
  "docsUrl": "https://docs.monitor.example/account/api-keys/",
  "second": {
    "header": "X-App-Key",
    "label": "Monitor application key",
    "help": "Personal Settings › Application Keys. It acts with your permissions."
  }
}
```

- `header` (required): the header the key goes in. 1 to 64 letters, digits
  or ``!#$%&'*+-.^_`|~``. Not one mesher sets itself (any case): `Host`,
  `Content-Length`, `Content-Type`, `Transfer-Encoding`, `Connection`,
  `Upgrade`, `TE`, `Trailer`, `Cookie`, `Accept`, `Mcp-Session-Id`,
  `Mcp-Protocol-Version`, `Last-Event-ID`.
- `prefix` (optional): text sent before the key, as is. 1 to 32 printable
  ASCII characters. It may not start with a space, and may not end with a
  letter or digit: write `"Bearer "` or `"Token token="`, not `"Bearer"`.
- `label` (required): what the key is called, 1 to 64 characters on one
  line.
- `help` (optional): where in the product the key is made, and what it
  needs, 1 to 512 characters on one line.
- `label` and `help` may not hold line breaks, tabs or other control
  characters.
- `docsUrl` (required): the https: page that says where to get the key, at
  most 2048 printable ASCII characters with no spaces. A `#fragment` is fine.
- `second` (optional): a second key for servers that take two. It holds
  `header`, `prefix`, `label` and `help`, with the same rules. Its header
  must differ from the first one (ignoring case).
- `check` (optional, only in this repository's own files): a tool mesher
  calls with a new key when it is saved, for a server that lists its tools
  for any key and refuses a wrong one only at a tool call:

  ```json
  "check": { "tool": "list_monitors" }
  ```

  `tool` is its name on the server, 1 to 128 letters, digits, `_`, `-` or
  `.`; `arguments` (optional) an object of at most 4096 bytes as JSON. Name
  a tool that changes nothing in the account. mesher calls it only when the
  server lists it and doesn't mark it destructive; a result marked
  `isError`, or a 401 or 403, refuses the key. Since it chooses which tool
  is called with a user's key, the catalog takes `check` only in files
  reviewed in meshersh/mesher-connectors. mesher reads a listed server's file
  itself, not a copy in `catalog.json`, so the catalog cannot drop a
  `check`: a file in any other repository that has one is left out of the
  catalog, with the reason. A mesher host older than the one that reads it
  (meshersh/mesher#84) refuses a file that has one.
- No other key, in `apiKey` or in `second`.

A file may give `apiKey` beside `oauth`, for a server that takes either: the
user picks how to connect, the OAuth sign-in first, and each profile keeps
one credential. Give a key only where it helps: a server whose OAuth mesher
can use with no setup needs none. A mesher host older than the one that
reads `apiKey` (meshersh/mesher#80) refuses a file that has one, and one
older than the one that takes both (meshersh/mesher#104) refuses a file with
`apiKey` and `oauth`; either leaves just that server out of its list.

The `checkly`, `hcp-terraform`, `render`, `sonarqube-cloud` and
`sonarqube-cloud-us` servers take only a key. Each is
the vendor's own hosted server, and none registers mesher as an OAuth client:
Render and Checkly sign in only the AI clients they list (Checkly also
takes client ID metadata documents, which mesher does not send), SonarQube
Cloud only clients Sonar approves by client ID metadata document, and HCP
Terraform has no OAuth at all. Each sends the key as
`Authorization: Bearer <key>`, and each file's link opens the page where
the key is made, with the least access that works:

- Render ([MCP server](https://render.com/docs/mcp-server),
  [API keys](https://render.com/docs/api-keys)): a new key, scoped to
  one workspace, with only the permissions you grant (Read only is enough
  to look); a classic key, made before scoped keys, reaches every
  workspace you belong to with your role.
- HCP Terraform
  ([remote MCP server](https://developer.hashicorp.com/terraform/mcp-server/deploy/remote-mcp),
  [API tokens](https://developer.hashicorp.com/terraform/cloud-docs/users-teams-organizations/api-tokens)):
  a team token reaches only its team's workspaces, a user token acts as you
  in all your organizations, and an organization token can't start runs.
  The hosted server serves only organizations in the United States, not
  HCP Europe or Terraform Enterprise ones; for Terraform Enterprise,
  HashiCorp points to its self-hosted server.
- Checkly ([MCP setup](https://www.checklyhq.com/docs/ai/mcp-server/setup/),
  [API keys](https://www.checklyhq.com/docs/admin/creating-api-key/)): a
  service API key with the Read Only role (Read & Run to trigger checks), or
  on plans without service keys a user key, which acts with your role.
- SonarQube Cloud
  ([Cloud-hosted MCP server](https://docs.sonarsource.com/sonarqube-mcp-server/setup/sonarqube-cloud-hosted/),
  [personal access tokens](https://docs.sonarsource.com/sonarqube-cloud/managing-your-account/managing-tokens/)):
  a user token, which acts with your permissions; it belongs to one
  region, so the EU (`sonarcloud.io`) and US (`sonarqube.us`) servers are
  entries of their own, titled by region, and the Australian one
  (`https://api.sonarqube.au/mcp`) is named in their descriptions, to add
  by URL in Advanced mode. A wrong token is refused at `initialize` (403),
  so the files need no key check.

The `spoki` server takes only a key too
([MCP auth and URL](https://support.spoki.com/en/docs/integrations/spoki-mcp-auth-and-url/)):
Spoki registers no OAuth clients on the fly, so its file takes the key from
Integrations › Spoki MCP › Request Api Key, sent as is (no prefix) in
`X-Spoki-Api-Key`. A wrong key is refused at `initialize` (401,
`invalid_api_key`), so the file needs no key check.

Render's server lists its tools for any key and refuses a wrong one only
when a tool is called, so its file names a key check: `list_workspaces`,
which lists the workspaces the key reaches and changes nothing in the
account (for a key that reaches one workspace it also selects it in that
MCP session; Render marks it neither read-only nor destructive, and mesher
calls any listed tool not marked destructive). Saving a mistyped Render
key then fails at once with Render's "unauthorized" instead of on the
first call (mesher#84 and later; an older mesher refuses the file and
leaves Render out). Their icons are
the vendors' own marks (Render's and HashiCorp's brand kits, Checkly's site
logo; SonarQube Cloud's, from Simple Icons, as its intake in
meshersh/mesher-intakes uses), 48x48.

The `dixa` server takes only a key as well
([Dixa MCP](https://docs.dixa.io/docs/dixamcp/dixa-mcp),
[API tokens](https://docs.dixa.io/docs/tutorial-create-an-api-token)): it
has no OAuth, and Dixa publishes it as a beta hosted on FastMCP Cloud. A
token, which only an administrator can make, reads all of the
organization's data; its permissions limit only writes. Like Render's, the
server lists its tools for any key and answers a wrong one only at a call
(a tool error, "Dixa API returned HTTP 401"), so its file names a key
check: `fetch_organization_details`, which takes no arguments and only
reads the organization's details.

The `baremetrics`, `paddle` and `wistia` servers take a sign-in or a key.
Each registers mesher as an OAuth client on the fly, so the sign-in needs
no setup, and each also takes `Authorization: Bearer <key>`. Their files
give `"oauth": {}` beside `apiKey`: mesher skips OAuth discovery for a file
with a key and no `oauth`, so the empty `oauth` is what keeps the sign-in,
offered first. A wrong key is refused at `initialize` (401), so they need
no key check.

- Baremetrics
  ([MCP server](https://help.baremetrics.com/integration-guides/connecting-baremetrics-to-ai-tools-via-mcp-claude-cursor-codex),
  [API keys](https://help.baremetrics.com/integration-guides/api-keys)): a
  connection with a key only reads; annotations, goals and custom metrics
  need the sign-in.
- Paddle ([Paddle MCP](https://developer.paddle.com/sdks/ai/paddle-mcp),
  [authentication](https://developer.paddle.com/api-reference/about/authentication)):
  the live server takes a sign-in, which starts read-only until write
  access is granted in Paddle, or a live key with the permissions it was
  made with. Paddle's protected-resource metadata names its origin,
  `https://mcp.paddle.com`, as the resource, and mesher signs in to it as
  such. The sandbox server (`https://sandbox-mcp.paddle.com/mcp`) takes
  only a sandbox key and is named in the description.
- Wistia ([MCP server](https://docs.wistia.com/docs/mcp-server-guide),
  [API tokens](https://docs.wistia.com/docs/making-api-requests)): anyone
  on the account can sign in and acts as themselves; only the Account Owner
  can make a token, which acts as the account. Its 401 carries no
  `WWW-Authenticate`, so mesher finds its metadata at the well-known path.

Every tool comes with:

- an input example;
- an `outputSchema` with an example, so a workflow can chain on the answer;
- MCP annotations.

Every connector comes with:

- a skill of worked requests and responses, served over MCP at
  `skill://<connector>/<skill>/SKILL.md`, or with
  `mesher skills export <connector> <dir>`;
- instructions that point the agent to that skill.

API errors come back as tool errors that quote the provider, for example
`Anthropic answered 401: invalid x-api-key`.

## Install

A component needs a mesher whose catalog reads category indexes and
per-connector releases (group and category in every manifest, mesher-sdk
0.2); an older one cannot read this repository's index at all. `copper`
takes its key and its user's email as one two-key header credential
(`second`, mesher-sdk 0.7), which an older mesher refuses. A connector
whose API takes HTTP Basic uses the `basic` auth scheme (mesher-sdk 0.8:
mesher builds `Authorization: Basic` from the username and password the
user gives), which needs meshersh/mesher#167 or later. Install it
from Discover in the mesher web UI (search for the connector or the
`aimodels` bundle), or with the CLI from the asset of its own release (tag
`<name>-v<version>`, see [Release](#release)):

```sh
gh release list -R meshersh/mesher-connectors | grep anthropic-v   # its releases
gh release download anthropic-v0.2.0 -R meshersh/mesher-connectors -p anthropic.wasm
mesher install ./anthropic.wasm
mesher anthropic tools auth          # paste the API key
mesher anthropic tools createMessage -b '{"prompt":"Say hi"}'
```

Inputs that every connector takes:

- `default_model`: the model used when a call names none. If it is empty,
  `anthropic` picks the newest Sonnet, `openai` picks the newest `gpt-N`,
  `openai-decisions` uses `gpt-6-luna` and `typesafe-jev` uses `jev-latest`.
- `base_url`: for a proxy or gateway. It must also be allowed in the
  manifest's `permissions.http.allow`.

`openai` and `openai-decisions` also take `organization` and `project`.

OpenAI is API-key only for now. "Sign in with ChatGPT" registers a client for
each user and works only on its own local callback, so manifest OAuth can't
use it.

## Layout

```
mesher-manifest.json                  the repository index: links the category indexes, declares the bundles
connectors/
  ai/ai/                              group ai, category ai
    mesher-manifest.json              the category index
    anthropic/                        one connector: Cargo.toml, manifest.json, icon.svg, skills/, src/
    google-vertex/
    google-vertex-key/
    openai/
    openai-decisions/
    typesafe-jev/
  data/news/rss-feeds/
  finance/payments/maxio/
  productivity/communication/{aircall,discord}/
  productivity/customer-support/{freshdesk,freshservice,nicereply,zendesk,zendesk-qa}/
  productivity/documents/{google-forms,microsoft-excel}/
  productivity/email/{google-gmail,sendgrid}/
  sales-marketing/marketing/{appfigures,campaign-monitor,chartbeat,facebook-lead-ads,google-ads,google-adsense,google-analytics,google-search-console,gosquared,linkedin-ads,matomo}/
  social-media/social-media/{facebook-pages,instagram-business,youtube}/
  software/databases/{geckoboard-datasets,redash,snowflake}/
  software/developer-tools/{cloudflare-browser-run,pingdom,statuscake,teamcity}/
  software/security/okta/
  utilities/utilities/language-detector/
remote-connectors/
  productivity/cloud-storage/         group productivity, category cloud-storage
    mesher-manifest.json              the category index
    google-drive/                     one remote MCP server
      remote-connector.json           where it is, how to sign in
      icon.png                        its 48x48 icon, which remote-connector.json points at
  productivity/{calendar,communication,documents,email,project-management}/
  finance/payments/                   Stripe's hosted server, filed the same way
  software/developer-tools/           vendors' hosted servers (Datadog, Heroku, Netlify, ...), filed the same way
  software/search/                    Google's other Workspace servers, filed the same way
crates/kit/                           what every connector shares: transport and settings traits (with fakes), error bodies, queries
crates/vertex/                        what the Vertex AI connectors share
scripts/                              ci.sh (every CI job), check-coverage.mjs, affected.mjs, release-plan.mjs,
                                      release-assets.sh, build-catalog.mjs, catalog-rules.mjs,
                                      icon-rules.mjs, build-hooks-catalog.mjs, hook-rules.mjs,
                                      build-workflows-catalog.mjs, workflow-rules.mjs, sync-schemas.mjs
schemas/                              copies of meshersh/mesher's workflow package, index and manifest schemas
test/                                 the repository rules below, and the scripts' tests
catalog.json                          the public connector catalog (generated, see Catalog)
intakes-catalog.json                  the public intakes catalog (generated, see Intakes catalog)
hooks-catalog.json                    the same list for mesher servers that read the former name (generated)
workflows-catalog.json                the public workflows catalog (generated, see Workflows catalog)
catalog-excluded.json                 the repositories the catalog left out, and why
```

The rules, which `test/repository.test.mjs` checks:

- A connector lives in `connectors/<group>/<category>/<name>/` and a remote
  MCP server in `remote-connectors/<group>/<category>/<name>/`. The group
  and category are the ones in its manifest (or `remote-connector.json`),
  from mesher's fixed table, and `<name>` is its name.
- Each category has one index, `mesher-manifest.json`, that lists everything
  filed there, connectors and remote servers alike, in path order. It lives in
  the category's `connectors/` folder, or in its `remote-connectors/` folder
  when the category has only remote servers (as every `productivity` one,
  `finance/payments` and `software/developer-tools` do today).
- The root `mesher-manifest.json` lists nothing itself: it links each
  category index and declares the bundles. A bundle names connectors and
  remote servers (by the `name` of their file) this repository lists.

## Develop

The toolchain is in rust-toolchain.toml (Rust 1.100 with the wasm32-wasip2
target). `scripts/ci.sh` runs what CI runs:

```sh
scripts/ci.sh                 # fmt, clippy (host + wasm), test, coverage, build, node
scripts/ci.sh test coverage   # some jobs
scripts/ci.sh licenses        # cargo deny check licenses
```

Coverage needs `cargo install --locked cargo-llvm-cov`. The gate requires
100% lines, functions and regions. Read [AGENTS.md](AGENTS.md) before adding a
connector or a tool.

clippy, test, coverage and build check the whole workspace, or the packages
in `CI_PACKAGES`. On a pull request CI checks only what the branch touched,
as `scripts/affected.mjs` works it out: a connector's files check that
connector; `crates/`, a workspace file (Cargo.toml, Cargo.lock,
rust-toolchain.toml, clippy.toml, deny.toml) or a CI file checks everything;
docs alone check no package. The same locally:

```sh
node scripts/affected.mjs --base origin/main      # -p openai, --workspace or nothing
CI_PACKAGES="-p openai" scripts/ci.sh clippy test coverage
```

Pushes to `main`, a nightly run and a manual run check the whole workspace.
fmt and the repository tests (`scripts/ci.sh node`) always cover everything.

## Release

Each connector is released on its own: a GitHub release tagged
`<name>-v<version>` (the version in its manifest.json), such as
`openai-v0.2.0`, whose one asset is `<name>.wasm`. mesher installs a
connector from the release of its newest such tag that is not a pre-release,
so one connector releases without the others, and none of them is the
repository's "latest" release.

A push to `main` releases the connectors it changed: a connector's own files
make it a candidate, and so do `crates/` and the workspace files for every
connector (`scripts/release-plan.mjs`, using `scripts/affected.mjs`). A
connector whose tag already exists is skipped, so bump its version (in
manifest.json and Cargo.toml) to release a change. The Release workflow can
also be run by hand for one connector by name, or `all`. Discover lists the
repository through its `mesher-connector` topic.

```sh
node scripts/release-plan.mjs --base origin/main   # what a merge would release
node scripts/release-plan.mjs --all                # every connector not yet released
```

## Catalog

[catalog.json](catalog.json) is the public connector catalog: every public
GitHub repository with the `mesher-connector` or `mesher-remote-connector`
topic (or the former `meshersh-connector` and `meshersh-remote-connector`)
that passes the listing rules, ranked. mesher's public discovery reads it from

```
https://raw.githubusercontent.com/meshersh/mesher-connectors/main/catalog.json
```

unless `MESHER_PUBLIC_CATALOG_URL` points elsewhere. mesher reads nine of
GitHub's fields per row of `repositories` (`full_name`, `description`,
`stargazers_count`, `html_url`, `owner.avatar_url`, `license.spdx_id`,
`pushed_at`, `topics`, `private`). Everything else on a row (rank, score,
warnings, the connectors, remote servers, bundles and release it publishes) is
extra keys that mesher ignores, with one exception: on a row with
`connectors`, mesher offers only the remote servers whose `url` is in the
row's `remotes` (none without it), so a server listed once stays listed once. The repositories found but not listed are in
[catalog-excluded.json](catalog-excluded.json), each with the reason.

The [Update catalog](.github/workflows/update-catalog.yml) workflow rebuilds
both files every day at 00:00 UTC, and whenever the builder changes on `main`.
It commits them only when something besides the timestamp changed. Build them
locally with `npm run build:catalog` (set `GITHUB_TOKEN` for the higher rate
limit).

A repository is listed when:

- a wasm repository (`mesher-connector`) is licensed MIT or Apache-2.0, and
  has a valid `mesher-manifest.json` at its root (none: not listed). The
  index files everything under a group and one of its categories, from
  mesher's fixed table: a root names a `group` and `category` and lists
  `connectors` and `remotes`, or links one category index per category under
  `categories` and lists nothing itself; `bundles` go at the root only. Each
  list is in alphanumeric path order; up to 1000 connectors and 5000 remote
  servers over all categories, 20 bundles of 1 to 100 connectors or named
  remote servers;
- each listed manifest has a `group` and `category` matching its index, plus
  `icons` (at least one a `data:` icon) and `instructions`; each remote file
  (`url` over https, `group`, `category`, `icons` (1 to 8, each an https: URL
  or a `data:image/` URI of at most 64 KiB), optional `name`, `title`,
  `description`, `oauth` with `scopes`, `extraAuthParams` and
  `clientSecretRequired`, and `apiKey` as described under "Remote MCP
  servers", either or both) is filed as its index says. Every `data:` icon must
  be a safe PNG or SVG, as the SDK checks it (`scripts/icon-rules.mjs`): at
  most 64 KiB; a PNG of 16 to 1024 pixels a side with correct CRCs and only
  drawing chunks; an SVG of plain XML shapes, with no scripts, event handlers,
  styles, images, DTD or links outside the icon. One that is missing, invalid, filed elsewhere or reuses an earlier
  name is left out, with a warning, and the rest are listed;
- each connector has a component: the asset `<name>.wasm` of its newest
  `<name>-v<semver>` release that is not a pre-release, or else of the
  latest release (any `.wasm` for a repository's only connector). One
  without is left out; a repository left with nothing is not listed;
- a remote-only repository (`mesher-remote-connector`) has a valid root
  `remote-connector.json`. The licence rule doesn't apply to it;
- each remote MCP server is listed once: when several repositories point at
  the same server URL, it stays on the one with the most stars (on a tie,
  the one ranked higher). A remote-only repository whose server another
  repository keeps is not listed; an index just leaves that server out (of
  its bundles too), with a warning, and keeps the rest.

Problems that don't keep a repository out, such as unknown keys, a missing
description or a connector left out, are listed in its row's `warnings`.
Each connector on a row carries its `release` (tag and asset).

### Intakes catalog

[intakes-catalog.json](intakes-catalog.json) lists intakes (WASI commands a
host runs for each webhook delivery, such as meshersh/mesher-intakes): every
public repository with the `mesher-intake` topic, built by
[`scripts/build-hooks-catalog.mjs`](scripts/build-hooks-catalog.mjs) in the
same Update catalog run (`npm run build:intakes-catalog` locally). Its rows
hold GitHub's fields as above, then `rank`, `score`, `warnings` and `intakes`;
the repositories not listed are in its `excluded`, each with the reason.

Intakes were called hooks, and the old names are still accepted:

| | Now | Still accepted |
| --- | --- | --- |
| Topic | `mesher-intake` | `mesher-hook` (a repository with both is listed once) |
| Index | `mesher-intakes.json`, its list under `intakes` | `mesher-hooks.json`, under `hooks` (with both files, the new one is read) |
| Manifest | `intake.json` | `hook.json`, in either index |

[hooks-catalog.json](hooks-catalog.json) is the same list, written by the same
build, with `hooks` where the other says `intakes`. mesher servers from before
the rename read it, so its shape does not change. Those servers compare
repository names exactly, so a repository in `RENAMED_REPOS`
([`scripts/repo-names.mjs`](scripts/repo-names.mjs)) keeps its old name there
in `full_name` and `nameConflicts`; its URLs are the ones GitHub reports, and
everything else is the same in both files. Those servers skip a row
whose `file` is not a `hook.json`: they list an intake only while its latest
release has one.

An intake is listed when:

- its repository is licensed MIT or Apache-2.0, and has a
  `mesher-intakes.json` at its root listing each intake's `intake.json` in path
  order (`{ "manifestVersion": 1, "intakes": [{ "manifest": "intakes/<name>/intake.json" }] }`,
  up to 1000);
- its `intake.json` is what the intake prints for `manifest`, held to mesher's
  rules (`scripts/hook-rules.mjs`: name, version, at most 32 inputs with
  a required secret, 1 to 64 events, texts of at most 512 bytes), filed under
  a `group` and `category` from the table, with `icon` naming a `.svg` or
  `.png` file next to it that is a safe icon (the rules above) and fits the
  16 KiB `data:` URI an intake prints. An optional `setup`,
  `{ "vendor", "docs", "steps" }`, is the vendor's name (1 to 64 bytes), the
  https URL of its documentation (at most 512 bytes, no white space), and 1 to
  12 steps, each a `text` (1 to 512 bytes, not blank, markdown with bold and
  code only: no `<` or `[`) plus, optionally, a `copy` value (1 to 512 bytes),
  the vendor's `events` to tick (1 to 64 names of 1 to 512 bytes), the `input`
  the step yields (one the intake declares), or a `template` (1 to 4096 bytes)
  with its `language` (lowercase letters, such as `json`). In `copy` and
  `template` a host replaces exactly `{{url}}` and `{{input.<name>}}`, which
  must name a declared input that is not secret; any other `{{` is the
  vendor's own and copied as is. The row carries the setup as is; one that
  breaks a rule is left off with a warning, and the intake is still listed;
- the release `<name>-v<version>` of the version it names exists and carries
  `<name>.wasm` and `<name>.wasm.sha256`, which a host checks the module
  against. On install, mesher refuses a component whose own manifest is not
  its `intake.json` at that tag.

The row is read at that release's tag: the `intake.json` and icon a host
installs, not what the default branch holds since. The tag may have the other
layout, from before or after the repository moved from `hooks/<name>/hook.json`
to `intakes/<name>/intake.json`: the path the index lists is looked for first,
then the same path under the other names, and the row's `file` is the one
found. An intake that fails is left
out with a warning on its row; a repository left with none is excluded. A
read that fails (a timeout, a 5xx, a rate limit) leaves nothing out: the intake,
or the row, stays as the last catalog had it, with a warning. Each listed intake
carries its `release`, and its `icon` as a raw URL at the tag. Two
repositories listing an intake of one name are both listed, each with
`nameConflicts`; a host installs one of them, and refuses the other while it
is installed.

### Workflows catalog

[workflows-catalog.json](workflows-catalog.json) lists ready-made workflows
that mesher can import (the components and packages of
meshersh/mesher-workflows, for example). It covers every public repository with
the `mesher-workflow` topic and a `mesher-workflows.json` at its root. It is
built by
[`scripts/build-workflows-catalog.mjs`](scripts/build-workflows-catalog.mjs)
in the same Update catalog run, after the other two catalogs, because each
workflow is checked against them (`npm run build:workflows-catalog` locally;
it reads `catalog.json` and `hooks-catalog.json` from disk). There is one row
per workflow:

- the repository: `repo`, `html_url`, `license`, `stars`;
- what the package says: `name`, `title`, `summary`, `group`, `category`,
  `connectors`, `triggers`, `schedules` and `examples` (a trigger's intake is
  always in `hook` here, whichever key the package uses, because released
  mesher servers read that; those servers also refuse to import a package that
  uses `intake`);
- the release: `version`, `tag`, `release` (asset and checksum);
- raw URLs at the tag: `icon`, `readme`;
- the package and manifest paths: `file`, `manifest`;
- `settings`, whether the workflow declares settings;
- the ranking: `rank`, `score`, `warnings`, and `nameConflicts` when another
  repository has a workflow of the same name.

Each connector carries the `kind` the connector catalog gives it
(`component` or `remote`). `excluded` lists each repository or workflow that
is not listed, with `rules` and a `reason`. `rules` are the codes of the
rules it breaks. They are mesher-manifest's `PackageRule` codes, so an author
sees the same words here, in mesher and in their own CI: `package-*` for the
package and `index-*` for the index. A broken rule of the linked manifest is
`package-manifest`, and its message quotes the manifest's own code
(`manifest-schema`, `workflow-shape`, `workflow-graph` or
`workflow-settings`). The catalog's own rules are `catalog-license`,
`catalog-release`, `catalog-read` and `catalog-duplicate-name`. `reason`
names the file (and the tag it was read at), then each violation as
mesher-manifest prints one, `<pointer>: <message> [<rule>]`:

```text
workflows/pr-ci-loop/workflow.json at pr-ci-loop-v0.1.0: /connectors: the manifest's workflow.uses/0 is gmail, which is neither listed here (directly or as an option) nor built in (cron, workflows, time, math, hash, strings, slices, manage) [package-uses]
```

The shape of `mesher-workflows.json`, of `workflow.json` and of the
manifest's `workflow` block is meshersh/mesher's JSON Schemas:
`schemas/mesher-workflows.schema.json`, `schemas/mesher-workflow.schema.json`
and `$defs/workflow` of `schemas/manifest.schema.json`. `schemas/` holds byte-for-byte
copies of mesher's `schemas/` on main. meshersh/mesher is private, so
[`scripts/sync-schemas.mjs`](scripts/sync-schemas.mjs) compares them
through GitHub's contents API, with a token that can read it
(`GITHUB_TOKEN=$(gh auth token) npm run sync:schemas`; `-- --write` copies
mesher's files over them). The Update catalog run does the same when the
`MESHER_SCHEMAS_TOKEN` secret is set. While the copies differ, it does not
rebuild the workflows catalog. A test holds the copies to the JSON Schema
keywords the builder checks. A workflow is listed when:

- its repository is licensed MIT or Apache-2.0 (`catalog-license`), and its
  root `mesher-workflows.json` holds to the index schema
  (`{ "manifestVersion": 1, "workflows": [{ "package": "workflows/<name>/workflow.json" }] }`,
  1 to 256 packages, none listed twice) and its paths are at most 255
  bytes (`index-*`);
- its newest `<name>-v<semver>` tag that is not a pre-release has a release
  carrying `<name>.wasm` and `<name>.wasm.sha256` (`catalog-release`);
- at that tag, its `workflow.json` holds to the package schema, with each
  part of the schema mapped to its rule: `package-name`, `package-path`,
  `package-icon` (`.svg` or `.png`), `package-text`,
  `package-classification`, `package-connectors`, `package-connector`,
  `package-repo`, `package-choice`, `package-choice-options`,
  `package-choice-setting`, `package-triggers`, `package-trigger`,
  `package-trigger-events`, `package-schedules`, `package-examples`, and
  `package-shape` for the rest. It must also pass what
  [`scripts/workflow-rules.mjs`](scripts/workflow-rules.mjs) checks beyond
  the schema, as mesher-manifest's `validate_package` does:
  - no blank title, summary, `why` or schedule or example title;
  - paths of at most 255 bytes with no control character, and repository
    names that are not `.` or `..`;
  - each connector (options included), choice, choice `setting` and
    trigger intake listed once;
  - each trigger's intake named in `intake`, or in `hook`, the key's older
    name, but not in both;
  - mesher's cron for each schedule (five fields or a macro, and one that
    fires), an IANA time zone, and an input of at most 64 KiB;
  - a `settingsExample` of at most 64 KiB;
- the manifest it links passes the connector rules above, has the package's
  name and the tag's version, and is a workflow's (`package-manifest`):
  - its `workflow` block holds to the manifest schema's `$defs/workflow`;
  - it has no tools, auth, inputs, remote server, network, files or machine
    tools;
  - its step names are valid and unique, its `uses` are unique connector
    ids, its start and every `ok`/`err` target are declared, and every
    step can be reached from the start;
  - its optional `settings` is at most 32 KiB and holds no secret. Outside
    `const`, `enum`, `examples` and `default`, that means no
    `writeOnly: true`, no `format: "password"`, and no property named like a
    token, secret, password or API key;
- each connector in `workflow.uses` is listed in the package (directly or as
  an option), or is built in (`cron`, `workflows`, `time`, `math`, `hash`,
  `strings`, `slices`, `manage`) (`package-uses`);
- `settingsExample` holds to the settings schema
  (`package-settings-example`), and where it sets a choice's `setting`, the
  value is one of that choice's options (`package-choice-setting`). Each
  schedule's `input` holds to the workflow's `input` schema
  (`package-schedule-input`), and so does each example input file, JSON of
  at most 256 KiB (`package-example-input`). Two things are only warnings: a
  schema keyword the builder does not check (a remote `$ref`, for example),
  and a choice kept at a setting the settings schema does not declare;
- the manifest, readme, icon and example inputs are there (`package-file`),
  the readme is UTF-8 of at most 64 KiB (`package-readme`), and the icon is
  a safe SVG or PNG (`package-icon`, the rules above);
- every `connectors[].repo`/`name` is listed in `catalog.json` as a
  component or a remote server of that repository
  (`package-unknown-connector`). That holds for optional ones and for every
  option of a choice too, from any repository: the `agentrq` server comes
  from agentrq/agentrq. Every trigger's intake is listed in
  `hooks-catalog.json` under that repository (`package-unknown-hook`), and
  so is each of its `events` (`package-hook-event`).

Once its manifest is read, a workflow's exclusion lists every rule it
breaks, not just the first.

The row is read at the release tag, like an intake's. A read that fails (a
timeout, a 5xx, a rate limit) leaves nothing out: the workflow, or the whole
repository, stays as the last catalog had it, with a warning. If
`catalog.json` or `hooks-catalog.json` can't be read, the build fails, and
`workflows-catalog.json` stays as it was.

## License

Apache-2.0
