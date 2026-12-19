---
name: teamcity
description: "How to use the teamcity connector: find projects and build configurations and which are failing, list queued, running and finished builds, open a build with its failed tests, build problems, changes and log tail, see what is failing now, run and cancel builds, and check, enable, disable or authorize build agents, with worked request/response examples for listProjects, listBuilds, getBuild, triggerBuild, cancelBuild, listFailures, listAgents and updateAgent. Use before working on TeamCity (Cloud or self-hosted) through mesher, or when chaining its results in a workflow."
---

# TeamCity

| You want | Call | Read from the answer |
|---|---|---|
| The projects and build configurations (their ids) | `listProjects` | `projects[].configurations[].id` |
| Which configurations are red right now | `listProjects` | `failing`, `configurations[].lastBuild` |
| One project's configurations, or one by name | `listProjects` with `project`, `search` | `projects[]` |
| Recent builds of a configuration, branch or project | `listBuilds` with `configuration`, `branch`, `project` | `builds[].id`, `status`, `statusText` |
| Failed builds since yesterday | `listBuilds` with `status: "failure"`, `since: "yesterday"` | `builds[]` |
| What is queued and why it waits | `listBuilds` with `state: "queued"` | `builds[].waitReason` |
| What is running and how far it got | `listBuilds` with `state: "running"` | `builds[].percentComplete`, `agent` |
| Why a build failed | `getBuild` with `buildId` | `failedTests[].details`, `problems[]`, `changes[]` |
| The last build of a configuration (on a branch) | `getBuild` with `configuration` (and `branch`) | `build`, `failedTests[]` |
| A build by the number TeamCity shows (#812) | `getBuild` with `configuration` and `number` | `build.id` |
| The end of a build's log | `getBuild` with `logLines` (and `include: ["log"]`) | `log[]` |
| Every test and problem failing now | `listFailures` (with `project`) | `tests[]`, `problems[]` with their `build` |
| To run a build, on a branch, with parameters | `triggerBuild` | `build.id`, `build.waitReason` |
| To stop a queued or running build, or restart it | `cancelBuild` (`requeue` restarts a running one) | `wasState`, `build` |
| Which agents are busy, idle, offline or disabled | `listAgents` | `summary`, `agents[].build`, `enabledComment` |
| How long the queue is | `listAgents` | `queuedBuilds` |
| To take an agent out of rotation, or back | `updateAgent` with `enabled` and a `comment` | `agent.enabled` |
| To accept a new agent | `updateAgent` with `authorized: true` | `agent.authorized` |

- **Ids.** A build configuration (`Shop_Backend_Test`) and a project
  (`Shop`) are named by their ids, which `listProjects` gives. A build has
  an **id** (4102: every tool takes it) and a **number** (`813`: what
  TeamCity shows, unique only within its configuration); `getBuild` finds a
  build by `configuration` and `number` too.
- **Branches** are named as TeamCity shows them (`main`,
  `feature/checkout`, `2352/head`). `listBuilds` lists every branch unless
  `branch` is given; `getBuild` with `configuration` alone opens the
  latest finished build of the default branch. `<default>` names the
  default branch.
- **Status and state.** A build is `queued`, `running` or `finished`; its
  `status` is `SUCCESS`, `FAILURE` or `UNKNOWN` (canceled), and a running
  build's status tells how it goes so far. `statusText` is TeamCity's
  summary (`Tests failed: 2 (1 new), passed: 412`). `listBuilds` leaves
  canceled and personal builds out unless `includeCanceled` or
  `includePersonal`.
- **Why it failed.** `getBuild` adds the failed tests (name, whether the
  failure is new, muted or under investigation, the first 2000 characters
  of the stack trace), the build problems (exit codes, compilation errors,
  timeouts, `TC_FAILED_TESTS`), the commits it built and, with
  `logLines`, the last lines of its log (`[time] ERROR: text`, indented by
  depth). `listFailures` lists what is failing now across a project: tests
  and problems that have not passed since, each with the build it last
  failed in.
- **Running builds.** `triggerBuild` queues a build and answers it while it
  is still queued: poll `getBuild` with its `id` to see it start and
  finish. `parameters` set build parameters for this build only
  (`env.NAME` is an environment variable, `system.name` a system
  property). `rebuildDependencies` rebuilds the snapshot dependencies
  instead of reusing finished builds; `queueAtTop` needs the permission to
  reorder the queue. Triggering the last configuration of a chain runs
  the whole chain.
- **Canceling.** `cancelBuild` reads the build first: a queued build is
  removed from the queue, a running one is stopped (with `requeue`, put
  back in the queue to start again), and a finished one is refused. Ask
  before canceling someone else's build.
- **Agents.** `listAgents` lists authorized and unauthorized agents unless
  `authorized` is given; `summary.idle` counts connected, enabled,
  authorized agents running nothing. A queued build that waits for
  "compatible agents" needs an agent that is idle and meets the
  configuration's requirements. `updateAgent` with `enabled: false` lets
  the agent finish its build and take no more; the `comment` shows why.
- **Access.** The token acts with its user's permissions, or fewer when it
  was limited to a project: a refusal quotes TeamCity (`You do not have
  "Run build" permission in project ...`). A 401 means the token was
  refused: make a new one under your profile > Access Tokens.
- **Errors** quote TeamCity: `TeamCity answered 404: No build type nor
  template is found by id 'Shop_Tests'.` names what was not found; check
  ids with `listProjects` or `listBuilds`.

# Worked examples

## listProjects

Projects with their build configurations and each one's last finished build on its default branch, so failing ones stand out.

Request 1:

```json
{}
```

Response:

```json
{
  "projectCount": 4,
  "configurationCount": 4,
  "failing": [
    "Shop_Backend_Test"
  ],
  "more": false,
  "projects": [
    {
      "id": "_Root",
      "name": "<Root project>",
      "description": "Contains all other projects",
      "webUrl": "https://acme.teamcity.com/project.html?projectId=_Root",
      "configurations": []
    },
    {
      "id": "Shop",
      "name": "Shop",
      "parentId": "_Root",
      "webUrl": "https://acme.teamcity.com/project.html?projectId=Shop",
      "configurations": []
    },
    {
      "id": "Shop_Backend",
      "name": "Backend",
      "parentId": "Shop",
      "description": "Java services",
      "webUrl": "https://acme.teamcity.com/project.html?projectId=Shop_Backend",
      "configurations": [
        {
          "id": "Shop_Backend_Build",
          "name": "Build",
          "lastBuild": {
            "id": 4108,
            "number": "901",
            "status": "SUCCESS",
            "statusText": "Success",
            "branch": "main",
            "finishedAt": "2026-12-19T09:15:02+00:00"
          },
          "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Build?mode=builds"
        },
        {
          "id": "Shop_Backend_Test",
          "name": "Test",
          "lastBuild": {
            "id": 4110,
            "number": "815",
            "status": "FAILURE",
            "statusText": "Process exited with code 1",
            "branch": "main",
            "finishedAt": "2026-12-19T09:33:42+00:00"
          },
          "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test?mode=builds"
        }
      ]
    },
    {
      "id": "Shop_Deploy",
      "name": "Deploy",
      "parentId": "Shop",
      "webUrl": "https://acme.teamcity.com/project.html?projectId=Shop_Deploy",
      "configurations": [
        {
          "id": "Shop_Deploy_Production",
          "name": "Deploy to production",
          "lastBuild": {
            "id": 4090,
            "number": "77",
            "status": "SUCCESS",
            "statusText": "Success",
            "branch": "main",
            "finishedAt": "2026-12-18T17:02:10+00:00"
          },
          "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Deploy_Production?mode=builds"
        },
        {
          "id": "Shop_Deploy_Staging",
          "name": "Deploy to staging",
          "paused": true,
          "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Deploy_Staging?mode=builds"
        }
      ]
    }
  ]
}
```

Request 2:

```json
{
  "project": "Shop",
  "search": "test"
}
```

Response:

```json
{
  "projectCount": 1,
  "configurationCount": 1,
  "failing": [
    "Shop_Backend_Test"
  ],
  "more": false,
  "projects": [
    {
      "id": "Shop_Backend",
      "name": "Backend",
      "parentId": "Shop",
      "description": "Java services",
      "webUrl": "https://acme.teamcity.com/project.html?projectId=Shop_Backend",
      "configurations": [
        {
          "id": "Shop_Backend_Test",
          "name": "Test",
          "lastBuild": {
            "id": 4110,
            "number": "815",
            "status": "FAILURE",
            "statusText": "Process exited with code 1",
            "branch": "main",
            "finishedAt": "2026-12-19T09:33:42+00:00"
          },
          "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test?mode=builds"
        }
      ]
    }
  ]
}
```

Request 3:

```json
{
  "project": "Shop",
  "includeArchived": true,
  "lastBuilds": false
}
```

Response:

```json
{
  "projectCount": 1,
  "configurationCount": 1,
  "failing": [],
  "more": false,
  "projects": [
    {
      "id": "Shop",
      "name": "Shop",
      "configurations": [
        {
          "id": "Shop_Lint",
          "name": "Lint",
          "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Lint?mode=builds"
        }
      ]
    }
  ]
}
```

## listBuilds

Builds newest first: queued, running and finished, filtered by configuration, project, branch, state, status, user, agent, tag or time.

Request 1:

```json
{
  "configuration": "Shop_Backend_Test",
  "status": "failure",
  "limit": 2
}
```

Response:

```json
{
  "count": 2,
  "more": true,
  "builds": [
    {
      "id": 4110,
      "number": "815",
      "configurationId": "Shop_Backend_Test",
      "configuration": "Shop / Backend / Test",
      "branch": "main",
      "defaultBranch": true,
      "state": "finished",
      "status": "FAILURE",
      "statusText": "Process exited with code 1",
      "queuedAt": "2026-12-19T09:30:00+00:00",
      "startedAt": "2026-12-19T09:30:11+00:00",
      "finishedAt": "2026-12-19T09:33:42+00:00",
      "durationSeconds": 211,
      "triggeredBy": "vcs jetbrains.git",
      "agent": "linux-agent-3",
      "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4110"
    },
    {
      "id": 4102,
      "number": "813",
      "configurationId": "Shop_Backend_Test",
      "configuration": "Shop / Backend / Test",
      "branch": "main",
      "defaultBranch": true,
      "state": "finished",
      "status": "FAILURE",
      "statusText": "Tests failed: 2 (1 new), passed: 412",
      "queuedAt": "2026-12-19T08:12:00+00:00",
      "startedAt": "2026-12-19T08:12:30+00:00",
      "finishedAt": "2026-12-19T08:20:11+00:00",
      "durationSeconds": 461,
      "triggeredBy": "user jane",
      "agent": "linux-agent-3",
      "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4102"
    }
  ]
}
```

Request 2:

```json
{
  "state": "queued"
}
```

Response:

```json
{
  "count": 2,
  "more": false,
  "builds": [
    {
      "id": 4131,
      "configurationId": "Shop_Deploy_Production",
      "configuration": "Shop / Deploy / Deploy to production",
      "branch": "main",
      "defaultBranch": true,
      "state": "queued",
      "waitReason": "Build dependencies have not been built yet",
      "queuedAt": "2026-12-19T09:44:01+00:00",
      "triggeredBy": "user jane",
      "webUrl": "https://acme.teamcity.com/build/4131"
    },
    {
      "id": 4132,
      "configurationId": "Shop_Backend_Test",
      "configuration": "Shop / Backend / Test",
      "branch": "feature/checkout",
      "state": "queued",
      "waitReason": "There are no idle compatible agents which can run this build",
      "queuedAt": "2026-12-19T09:45:12+00:00",
      "triggeredBy": "vcs jetbrains.git",
      "webUrl": "https://acme.teamcity.com/build/4132"
    }
  ]
}
```

Request 3:

```json
{
  "project": "Shop",
  "branch": "feature/checkout",
  "user": "jane",
  "since": "2026-12-18",
  "includeCanceled": true,
  "includePersonal": true
}
```

Response:

```json
{
  "count": 1,
  "more": false,
  "builds": [
    {
      "id": 4120,
      "number": "42",
      "configurationId": "Shop_Backend_Test",
      "configuration": "Shop / Backend / Test",
      "branch": "feature/checkout",
      "state": "finished",
      "status": "FAILURE",
      "statusText": "Canceled",
      "personal": true,
      "queuedAt": "2026-12-18T15:00:00+00:00",
      "startedAt": "2026-12-18T15:00:20+00:00",
      "finishedAt": "2026-12-18T15:03:01+00:00",
      "durationSeconds": 161,
      "triggeredBy": "user jane",
      "agent": "linux-agent-3",
      "canceled": {
        "by": "jane",
        "comment": "Superseded by a newer commit",
        "at": "2026-12-18T15:03:01+00:00"
      },
      "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4120"
    }
  ]
}
```

Request 4:

```json
{
  "state": "running",
  "agent": "linux-agent-3",
  "tag": "release"
}
```

Response:

```json
{
  "count": 1,
  "more": false,
  "builds": [
    {
      "id": 4130,
      "number": "816",
      "configurationId": "Shop_Backend_Test",
      "configuration": "Shop / Backend / Test",
      "branch": "main",
      "defaultBranch": true,
      "state": "running",
      "status": "SUCCESS",
      "statusText": "Step 2/3: Test (Gradle)",
      "percentComplete": 46,
      "queuedAt": "2026-12-19T09:40:01+00:00",
      "startedAt": "2026-12-19T09:40:15+00:00",
      "triggeredBy": "vcs jetbrains.git",
      "agent": "linux-agent-3",
      "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4130"
    }
  ]
}
```

## getBuild

One build (by id, by a configuration's build number, or a configuration's latest finished build) with its failed tests, build problems, changes and, on request, the end of its log.

Request 1:

```json
{
  "buildId": 4102
}
```

Response:

```json
{
  "build": {
    "id": 4102,
    "number": "813",
    "configurationId": "Shop_Backend_Test",
    "configuration": "Shop / Backend / Test",
    "branch": "main",
    "defaultBranch": true,
    "state": "finished",
    "status": "FAILURE",
    "statusText": "Tests failed: 2 (1 new), passed: 412",
    "queuedAt": "2026-12-19T08:12:00+00:00",
    "startedAt": "2026-12-19T08:12:30+00:00",
    "finishedAt": "2026-12-19T08:20:11+00:00",
    "durationSeconds": 461,
    "triggeredBy": "user jane",
    "agent": "linux-agent-3",
    "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4102",
    "tags": [
      "nightly"
    ],
    "revisions": [
      {
        "version": "9f2c4e1b7a0d3c5e8f1a2b4c6d8e0f1a3b5c7d9e",
        "branch": "refs/heads/main"
      }
    ],
    "tests": {
      "total": 414,
      "passed": 412,
      "failed": 2,
      "newFailed": 1
    },
    "problemCount": 2,
    "changeCount": 2
  },
  "failedTests": [
    {
      "name": "shop.checkout.CartTest.appliesCouponOnce",
      "newFailure": true,
      "durationMs": 1437,
      "details": "java.lang.AssertionError: expected:<90.00> but was:<81.00>\n\tat shop.checkout.CartTest.appliesCouponOnce(CartTest.java:88)"
    },
    {
      "name": "shop.orders.RefundTest.refundsShipping",
      "investigated": true,
      "durationMs": 822,
      "details": "java.lang.IllegalStateException: refund already issued\n\tat shop.orders.Refunds.issue(Refunds.java:41)"
    }
  ],
  "problems": [
    {
      "type": "TC_EXIT_CODE",
      "identity": "gradle-runnerRUNNER_12",
      "details": "Process exited with code 1 (Step: Test)",
      "newFailure": true
    },
    {
      "type": "TC_FAILED_TESTS",
      "identity": "TC_FAILED_TESTS_Shop_Backend_Test",
      "details": "2 failed tests detected"
    }
  ],
  "changes": [
    {
      "version": "9f2c4e1b7a0d3c5e8f1a2b4c6d8e0f1a3b5c7d9e",
      "author": "jane",
      "date": "2026-12-19T08:05:11+00:00",
      "comment": "Apply coupons per cart, not per line",
      "webUrl": "https://acme.teamcity.com/change/5521?personal=false"
    },
    {
      "version": "1b3d5f7a9c2e4b6d8f0a1c3e5b7d9f2a4c6e8b0d",
      "author": "omar",
      "date": "2026-12-18T17:19:02+00:00",
      "comment": "Refund shipping on full returns",
      "webUrl": "https://acme.teamcity.com/change/5519?personal=false"
    }
  ]
}
```

Request 2:

```json
{
  "configuration": "Shop_Backend_Test",
  "include": [
    "problems",
    "log"
  ],
  "logLines": 5
}
```

Response:

```json
{
  "build": {
    "id": 4110,
    "number": "815",
    "configurationId": "Shop_Backend_Test",
    "configuration": "Shop / Backend / Test",
    "branch": "main",
    "defaultBranch": true,
    "state": "finished",
    "status": "FAILURE",
    "statusText": "Process exited with code 1",
    "queuedAt": "2026-12-19T09:30:00+00:00",
    "startedAt": "2026-12-19T09:30:11+00:00",
    "finishedAt": "2026-12-19T09:33:42+00:00",
    "durationSeconds": 211,
    "triggeredBy": "vcs jetbrains.git",
    "agent": "linux-agent-3",
    "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4110",
    "problemCount": 1,
    "changeCount": 1
  },
  "problems": [
    {
      "type": "TC_EXIT_CODE",
      "identity": "gradle-runnerRUNNER_12",
      "details": "Process exited with code 1 (Step: Test)",
      "newFailure": true
    }
  ],
  "log": [
    "  [09:33:30] > Task :compileJava",
    "    [09:33:31] ERROR: error: cannot find symbol Coupon.apply(Cart)",
    "    [09:33:31] WARNING: warning: [deprecation] Money(double) is deprecated",
    "[09:33:41] ERROR: Process exited with code 1"
  ]
}
```

Request 3:

```json
{
  "configuration": "Shop_Backend_Test",
  "number": "812"
}
```

Response:

```json
{
  "build": {
    "id": 4098,
    "number": "812",
    "configurationId": "Shop_Backend_Test",
    "configuration": "Shop / Backend / Test",
    "branch": "main",
    "defaultBranch": true,
    "state": "finished",
    "status": "SUCCESS",
    "statusText": "Tests passed: 414",
    "queuedAt": "2026-12-18T22:15:00+00:00",
    "startedAt": "2026-12-18T22:15:12+00:00",
    "finishedAt": "2026-12-18T22:23:40+00:00",
    "durationSeconds": 508,
    "triggeredBy": "vcs jetbrains.git",
    "agent": "linux-agent-3",
    "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4098",
    "pinned": true,
    "tests": {
      "total": 414,
      "passed": 414
    },
    "changeCount": 0
  }
}
```

## triggerBuild

Puts a build of a configuration in the queue: on a branch, with parameters, a comment, tags, a chosen agent, clean sources or rebuilt dependencies.

Request 1:

```json
{
  "configuration": "Shop_Backend_Test",
  "branch": "feature/checkout",
  "comment": "Retry after fixing the DB fixture",
  "parameters": {
    "env.LOG_LEVEL": "debug",
    "test.retries": 2,
    "skipSlowTests": true
  },
  "tags": [
    "retry"
  ]
}
```

Response:

```json
{
  "build": {
    "id": 4133,
    "configurationId": "Shop_Backend_Test",
    "configuration": "Shop / Backend / Test",
    "branch": "feature/checkout",
    "state": "queued",
    "waitReason": "Waiting for the build queue to distribute the build",
    "queuedAt": "2026-12-19T09:48:00+00:00",
    "triggeredBy": "user jane",
    "webUrl": "https://acme.teamcity.com/build/4133"
  }
}
```

Request 2:

```json
{
  "configuration": "Shop_Deploy_Production",
  "agentId": 12,
  "cleanSources": true,
  "rebuildDependencies": true,
  "queueAtTop": true,
  "personal": true
}
```

Response:

```json
{
  "build": {
    "id": 4134,
    "configurationId": "Shop_Deploy_Production",
    "configuration": "Shop / Deploy / Deploy to production",
    "branch": "main",
    "defaultBranch": true,
    "state": "queued",
    "queuedAt": "2026-12-19T09:50:00+00:00",
    "triggeredBy": "user jane",
    "webUrl": "https://acme.teamcity.com/build/4134"
  }
}
```

## cancelBuild

Cancels a queued or running build (a running one can go back in the queue to start again); a finished build is left alone.

Request 1:

```json
{
  "buildId": 4130,
  "comment": "Started by mistake"
}
```

Response:

```json
{
  "canceled": 4130,
  "wasState": "running",
  "requeued": false,
  "build": {
    "id": 4130,
    "number": "816",
    "configurationId": "Shop_Backend_Test",
    "configuration": "Shop / Backend / Test",
    "branch": "main",
    "defaultBranch": true,
    "state": "running",
    "status": "UNKNOWN",
    "statusText": "Canceling",
    "percentComplete": 46,
    "queuedAt": "2026-12-19T09:40:01+00:00",
    "startedAt": "2026-12-19T09:40:15+00:00",
    "triggeredBy": "vcs jetbrains.git",
    "agent": "linux-agent-3",
    "canceled": {
      "by": "jane",
      "comment": "Started by mistake",
      "at": "2026-12-19T09:47:10+00:00"
    },
    "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4130"
  }
}
```

Request 2:

```json
{
  "buildId": "4131"
}
```

Response:

```json
{
  "canceled": 4131,
  "wasState": "queued",
  "requeued": false,
  "build": {
    "id": 4131,
    "configurationId": "Shop_Deploy_Production",
    "configuration": "Shop / Deploy / Deploy to production",
    "branch": "main",
    "defaultBranch": true,
    "state": "finished",
    "status": "UNKNOWN",
    "statusText": "Canceled",
    "queuedAt": "2026-12-19T09:44:01+00:00",
    "finishedAt": "2026-12-19T09:47:20+00:00",
    "triggeredBy": "user jane",
    "canceled": {
      "by": "jane",
      "at": "2026-12-19T09:47:20+00:00"
    },
    "webUrl": "https://acme.teamcity.com/build/4131"
  }
}
```

Request 3:

```json
{
  "buildId": 4130,
  "requeue": true
}
```

Response:

```json
{
  "canceled": 4130,
  "wasState": "running",
  "requeued": true
}
```

## listFailures

The tests and build problems failing now under a project (the whole server by default), each with the build it last failed in.

Request 1:

```json
{
  "project": "Shop"
}
```

Response:

```json
{
  "project": "Shop",
  "testsCount": 2,
  "tests": [
    {
      "name": "shop.checkout.CartTest.appliesCouponOnce",
      "newFailure": true,
      "build": {
        "id": 4110,
        "number": "815",
        "configurationId": "Shop_Backend_Test",
        "branch": "main",
        "finishedAt": "2026-12-19T09:33:42+00:00"
      }
    },
    {
      "name": "shop.search.IndexTest.reindexesDeletedProducts",
      "muted": true,
      "investigated": true,
      "build": {
        "id": 4095,
        "number": "210",
        "configurationId": "Shop_Search_Test",
        "branch": "main",
        "finishedAt": "2026-12-18T19:00:11+00:00"
      }
    }
  ],
  "moreTests": true,
  "problemsCount": 1,
  "problems": [
    {
      "type": "TC_EXIT_CODE",
      "identity": "gradle-runnerRUNNER_12",
      "details": "Process exited with code 1 (Step: Test)",
      "newFailure": true,
      "build": {
        "id": 4110,
        "number": "815",
        "configurationId": "Shop_Backend_Test",
        "branch": "main",
        "finishedAt": "2026-12-19T09:33:42+00:00"
      }
    }
  ]
}
```

Request 2:

```json
{
  "configuration": "Shop_Backend_Test",
  "include": [
    "tests"
  ],
  "limit": 20
}
```

Response:

```json
{
  "project": "_Root",
  "testsCount": 1,
  "tests": [
    {
      "name": "shop.checkout.CartTest.appliesCouponOnce",
      "newFailure": true,
      "build": {
        "id": 4110,
        "number": "815",
        "configurationId": "Shop_Backend_Test",
        "branch": "main",
        "finishedAt": "2026-12-19T09:33:42+00:00"
      }
    }
  ]
}
```

## listAgents

Build agents with what each runs now, why one is disabled, counts by state (busy, idle, disconnected, unauthorized) and how many builds wait in the queue.

Request 1:

```json
{}
```

Response:

```json
{
  "summary": {
    "total": 4,
    "connected": 3,
    "disconnected": 1,
    "enabled": 3,
    "disabled": 1,
    "unauthorized": 1,
    "busy": 1,
    "idle": 1
  },
  "queuedBuilds": 3,
  "more": false,
  "agents": [
    {
      "id": 12,
      "name": "linux-agent-3",
      "connected": true,
      "enabled": true,
      "authorized": true,
      "pool": "Linux",
      "ip": "10.0.4.13",
      "version": "268456",
      "build": {
        "id": 4130,
        "number": "816",
        "configurationId": "Shop_Backend_Test",
        "branch": "main",
        "percentComplete": 46,
        "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4130"
      },
      "webUrl": "https://acme.teamcity.com/agentDetails.html?id=12"
    },
    {
      "id": 13,
      "name": "linux-agent-4",
      "connected": true,
      "enabled": true,
      "authorized": true,
      "pool": "Linux",
      "ip": "10.0.4.14",
      "version": "268456",
      "webUrl": "https://acme.teamcity.com/agentDetails.html?id=13"
    },
    {
      "id": 14,
      "name": "mac-agent-1",
      "connected": false,
      "enabled": false,
      "authorized": true,
      "pool": "macOS",
      "ip": "10.0.5.21",
      "version": "268401",
      "enabledComment": {
        "text": "Xcode upgrade",
        "by": "omar",
        "at": "2026-12-18T12:00:00+00:00"
      },
      "webUrl": "https://acme.teamcity.com/agentDetails.html?id=14"
    },
    {
      "id": 15,
      "name": "win-agent-1",
      "connected": true,
      "enabled": true,
      "authorized": false,
      "pool": "Default",
      "ip": "10.0.6.30",
      "version": "268456",
      "webUrl": "https://acme.teamcity.com/agentDetails.html?id=15"
    }
  ]
}
```

Request 2:

```json
{
  "pool": "Linux",
  "connected": true,
  "enabled": true,
  "authorized": true,
  "search": "agent-4"
}
```

Response:

```json
{
  "summary": {
    "total": 1,
    "connected": 1,
    "disconnected": 0,
    "enabled": 1,
    "disabled": 0,
    "unauthorized": 0,
    "busy": 0,
    "idle": 1
  },
  "queuedBuilds": 3,
  "more": false,
  "agents": [
    {
      "id": 13,
      "name": "linux-agent-4",
      "connected": true,
      "enabled": true,
      "authorized": true,
      "pool": "Linux",
      "ip": "10.0.4.14",
      "version": "268456",
      "webUrl": "https://acme.teamcity.com/agentDetails.html?id=13"
    }
  ]
}
```

Request 3:

```json
{
  "pool": "3",
  "connected": false,
  "limit": 10
}
```

Response:

```json
{
  "summary": {
    "total": 1,
    "connected": 0,
    "disconnected": 1,
    "enabled": 0,
    "disabled": 1,
    "unauthorized": 0,
    "busy": 0,
    "idle": 0
  },
  "queuedBuilds": 0,
  "more": false,
  "agents": [
    {
      "id": 14,
      "name": "mac-agent-1",
      "connected": false,
      "enabled": false,
      "authorized": true,
      "pool": "macOS",
      "ip": "10.0.5.21",
      "version": "268401",
      "enabledComment": {
        "text": "Xcode upgrade",
        "by": "omar",
        "at": "2026-12-18T12:00:00+00:00"
      },
      "webUrl": "https://acme.teamcity.com/agentDetails.html?id=14"
    }
  ]
}
```

## updateAgent

Enables or disables a build agent (a disabled one takes no new builds), or authorizes or unauthorizes it, with a comment, then shows it.

Request 1:

```json
{
  "agentId": 12,
  "enabled": false,
  "comment": "Disk full, cleaning up"
}
```

Response:

```json
{
  "agent": {
    "id": 12,
    "name": "linux-agent-3",
    "connected": true,
    "enabled": false,
    "authorized": true,
    "pool": "Linux",
    "ip": "10.0.4.13",
    "version": "268456",
    "build": {
      "id": 4130,
      "number": "816",
      "configurationId": "Shop_Backend_Test",
      "branch": "main",
      "percentComplete": 46,
      "webUrl": "https://acme.teamcity.com/buildConfiguration/Shop_Backend_Test/4130"
    },
    "enabledComment": {
      "text": "Disk full, cleaning up",
      "by": "jane",
      "at": "2026-12-19T09:55:00+00:00"
    },
    "webUrl": "https://acme.teamcity.com/agentDetails.html?id=12"
  }
}
```

Request 2:

```json
{
  "name": "win-agent-1",
  "enabled": true,
  "authorized": true
}
```

Response:

```json
{
  "agent": {
    "id": 15,
    "name": "win-agent-1",
    "connected": true,
    "enabled": true,
    "authorized": true,
    "pool": "Default",
    "ip": "10.0.6.30",
    "version": "268456",
    "webUrl": "https://acme.teamcity.com/agentDetails.html?id=15"
  }
}
```
