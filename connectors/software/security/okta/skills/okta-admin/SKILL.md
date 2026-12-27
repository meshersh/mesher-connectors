---
name: okta-admin
description: "How to use the okta connector: find, read, create and update users, activate, suspend, unlock, deactivate or sign them out, reset passwords and factors, manage groups and their members, see who has an app and assign or unassign it, search the System Log for sign-ins and admin changes, and read policies with their rules, with worked request/response examples for findUsers, getUser, createUser, updateUser, changeUserStatus, findGroups, getGroup, saveGroup, changeGroupMembers, findApps, getApp, changeAppAssignments, searchSystemLog, listPolicies and getAccount. Use before working with Okta users, groups, apps, logs or policies through mesher, or when chaining its results in a workflow."
---

# Okta

| You want | Call | Read from the answer |
|---|---|---|
| A person by name or email | `findUsers` with `query` | `users[]` (`id`, `login`, `status`) |
| Locked-out, suspended or deactivated users | `findUsers` with `status: ["locked_out"]` | `users[]` |
| Users of a department or with an attribute | `findUsers` with `attributes: {"department": "Sales"}` | `users[]`, `nextCursor` |
| What someone can reach, and their MFA | `getUser` | `groups[]`, `apps[]`, `factors[]`, `roles[]` |
| To add someone | `createUser` with `groups` | `id`, `status` |
| To change a title, manager or email | `updateUser` with `profile` | `profile` |
| To unlock someone or reset their password or MFA | `changeUserStatus` with `unlock`, `resetPassword`, `resetFactors` | `status`, `link` |
| To block someone for now | `changeUserStatus` with `suspend` and `signOut: true` | `status`, `signedOut` |
| To offboard someone for good | `changeUserStatus` with `deactivate` and `signOut: true` | `status`, `changingTo` |
| A group, its members and why they are in it | `findGroups`, then `getGroup` | `members[]`, `rules[]`, `apps[]` |
| To create or rename a group | `saveGroup` | `id` |
| To add or remove members | `changeGroupMembers` | `results[]` (`ok`, `error`) |
| Who has an app | `getApp` | `users[]` (`assignedBy`), `groups[]` |
| To give or take an app | `changeAppAssignments` | `results[]` |
| Failed sign-ins, or who changed what | `searchSystemLog` with `user`, `eventTypes`, `outcome` | `events[]` |
| Sign-on, password or MFA rules | `listPolicies` with `type` | `policies[]` (`rules[]`) |
| Whether the sign-in works, and as whom | `getAccount` | `me`, `roles[]`, `org` |

- **Sign-in.** mesher sends `Authorization: SSWS <token>`. The token acts as the admin who made
  it: a 403 `E0000006` means that admin's role may not do this. Okta answers a wrong token and
  a wrong org name with the same 401 `E0000011`. A token expires after 30 days without use.
- **Naming things.** Users go by login or id. Groups and apps go by their exact name (case
  ignored) or id; a name that is only a start, or that two share, is refused with the ids to
  choose from, so a change never lands on a similar name.
- **Finding.** `query` in `findUsers` and `findApps` matches starts of words, in `findGroups`
  any part of the name. `findUsers` with no filter leaves out deactivated users; a filter
  includes them, so add `status` when it matters. Okta's search index can lag a few seconds
  behind a change: after one, read the user or group by id. `search` takes Okta's syntax:
  `profile.city eq "Lisbon"`, `created gt "2026-12-01T00:00:00.000Z"`, with `eq`, `sw`, `co`,
  `gt`, `lt`, `and`, `or`.
- **Status.** `suspend` keeps groups and apps and `unsuspend` undoes it; it works on active
  users only. `deactivate` takes the user out of every app, may delete their data there, and
  cannot be undone: confirm it with the user. `activate` is for staged or deactivated users,
  `reactivate` for people who never finished activating. `resetPassword` blocks sign-in until
  the user sets a new one; `expirePassword` asks for a new one at the next sign-in.
- **Signing out.** `signOut` ends the user's Okta sessions, revokes their OAuth tokens and
  forgets their remembered devices. A session an app opened for itself can last until that app
  ends it.
- **Links.** `activate`, `reactivate` and `resetPassword` email the user. With
  `sendEmail: false` the answer holds a one-time `link` instead: give it to that person only.
- **Groups.** Okta changes members of `OKTA_GROUP` groups only; `APP_GROUP` groups are changed
  where they come from. Someone an active rule in `rules[]` added comes back unless the rule
  or the attribute it reads changes.
- **Apps.** `assignedBy: "group"` means the app comes from a group: take the person out of that
  group instead of unassigning them. Unassigning loses their profile in the app, and may
  deactivate their account there.
- **System Log.** `since` defaults to 7 days, and Okta keeps 90. Useful types:
  `user.session.start` (sign-in), `user.authentication.sso` (app access),
  `user.account.lock`, `user.lifecycle.*`, `group.user_membership.*`,
  `application.user_membership.*`, `policy.*`. `targets[].id` and `actor.id` go into other
  tools.
- **Batches.** `changeGroupMembers` and `changeAppAssignments` make each change on its own: read
  `failed` and `results[].error`. Sending the same change again is safe.
- **Not here.** Deleting users, groups or apps, creating apps, admin role changes and policy
  edits are left to the Admin Console.

## findUsers

Finds users by name or email, status, profile attribute or group, a page at a time.

Request:

```json
{
  "query": "Ada Lovelace"
}
```

Response:

```json
{
  "users": [
    {
      "id": "00u1ada0LovelaceQA5d",
      "login": "ada.lovelace@acme.example",
      "name": "Ada Lovelace",
      "email": "ada.lovelace@acme.example",
      "status": "ACTIVE",
      "title": "Staff Engineer",
      "department": "Engineering",
      "created": "2024-03-04T08:00:00.000Z",
      "lastLogin": "2026-12-24T09:12:31.000Z"
    }
  ],
  "nextCursor": null
}
```

Request:

```json
{
  "status": [
    "locked_out"
  ],
  "attributes": {
    "department": "Engineering"
  }
}
```

Response:

```json
{
  "users": [
    {
      "id": "00u1bob0MartinezQA5d",
      "login": "bob.martinez@acme.example",
      "name": "Bob Martinez",
      "email": "bob.martinez@acme.example",
      "status": "LOCKED_OUT",
      "title": "Backend Engineer",
      "department": "Engineering",
      "created": "2024-03-04T08:00:00.000Z",
      "lastLogin": "2026-12-24T09:12:31.000Z"
    }
  ],
  "nextCursor": null
}
```

Request:

```json
{
  "group": "Contractors",
  "limit": 1
}
```

Response:

```json
{
  "users": [
    {
      "id": "00u1cat0NakamuraQA5d",
      "login": "cat.nakamura@acme.example",
      "name": "Cat Nakamura",
      "email": "cat.nakamura@acme.example",
      "status": "ACTIVE",
      "title": "Contractor",
      "department": "Engineering",
      "created": "2024-03-04T08:00:00.000Z",
      "lastLogin": null
    }
  ],
  "nextCursor": "00u1cat0+next"
}
```

## getUser

Reads a user's status, dates and whole profile with their groups, apps, enrolled factors and admin roles.

Request:

```json
{
  "user": "ada.lovelace@acme.example"
}
```

Response:

```json
{
  "id": "00u1ada0LovelaceQA5d",
  "status": "ACTIVE",
  "name": "Ada Lovelace",
  "created": "2024-03-04T08:00:00.000Z",
  "activated": "2024-03-04T08:00:01.000Z",
  "statusChanged": "2024-03-04T08:15:42.000Z",
  "lastLogin": "2026-12-24T09:12:31.000Z",
  "lastUpdated": "2026-11-30T10:20:00.000Z",
  "passwordChanged": "2026-09-01T07:45:10.000Z",
  "signInWith": "OKTA",
  "profile": {
    "firstName": "Ada",
    "lastName": "Lovelace",
    "login": "ada.lovelace@acme.example",
    "email": "ada.lovelace@acme.example",
    "title": "Staff Engineer",
    "department": "Engineering",
    "managerId": "grace.hopper@acme.example",
    "employeeNumber": "187"
  },
  "groups": [
    {
      "id": "00g1everyoneAcmeQA5d",
      "name": "Everyone",
      "type": "BUILT_IN"
    },
    {
      "id": "00g1engineeringQA05d",
      "name": "Engineering",
      "type": "OKTA_GROUP"
    }
  ],
  "apps": [
    {
      "id": "0oa1githubAcmeQA005d",
      "label": "GitHub Enterprise",
      "name": "githubcloud"
    },
    {
      "id": "0oa1googleAcmeQA005d",
      "label": "Google Workspace Mail",
      "name": "google"
    }
  ],
  "factors": [
    {
      "id": "opf1verifyQA00005d67",
      "factorType": "push",
      "provider": "OKTA",
      "status": "ACTIVE",
      "on": "Ada's iPhone"
    },
    {
      "id": "ufs1questionQA0005d6",
      "factorType": "question",
      "provider": "OKTA",
      "status": "ACTIVE",
      "on": null
    }
  ],
  "roles": [],
  "errors": {}
}
```

Request:

```json
{
  "user": "00u1bob0MartinezQA5d",
  "include": [
    "groups"
  ]
}
```

Response:

```json
{
  "id": "00u1bob0MartinezQA5d",
  "status": "LOCKED_OUT",
  "name": "Bob Martinez",
  "created": "2024-03-04T08:00:00.000Z",
  "activated": "2024-03-04T08:00:01.000Z",
  "statusChanged": "2024-03-04T08:15:42.000Z",
  "lastLogin": "2026-12-24T09:12:31.000Z",
  "lastUpdated": "2026-11-30T10:20:00.000Z",
  "passwordChanged": "2026-09-01T07:45:10.000Z",
  "signInWith": "OKTA",
  "profile": {
    "firstName": "Bob",
    "lastName": "Martinez",
    "login": "bob.martinez@acme.example",
    "email": "bob.martinez@acme.example",
    "title": "Backend Engineer",
    "department": "Engineering"
  },
  "groups": [
    {
      "id": "00g1everyoneAcmeQA5d",
      "name": "Everyone",
      "type": "BUILT_IN"
    }
  ],
  "errors": {}
}
```

## createUser

Creates a user without a password, optionally in groups, and activates them, which emails them a link to set one.

Request:

```json
{
  "firstName": "Cat",
  "lastName": "Nakamura",
  "email": "cat.nakamura@acme.example",
  "profile": {
    "title": "Contractor",
    "department": "Engineering"
  },
  "groups": [
    "Contractors"
  ]
}
```

Response:

```json
{
  "id": "00u1cat0NakamuraQA5d",
  "status": "PROVISIONED",
  "name": "Cat Nakamura",
  "created": "2024-03-04T08:00:00.000Z",
  "activated": "2024-03-04T08:00:01.000Z",
  "statusChanged": "2024-03-04T08:15:42.000Z",
  "lastLogin": null,
  "lastUpdated": "2026-11-30T10:20:00.000Z",
  "passwordChanged": null,
  "signInWith": "OKTA",
  "profile": {
    "firstName": "Cat",
    "lastName": "Nakamura",
    "login": "cat.nakamura@acme.example",
    "email": "cat.nakamura@acme.example",
    "title": "Contractor",
    "department": "Engineering"
  },
  "groupIds": [
    "00g1contractorsQA05d"
  ]
}
```

Request:

```json
{
  "firstName": "Dan",
  "lastName": "Osei",
  "email": "dan.osei@acme.example",
  "login": "dosei@acme.example",
  "activate": false
}
```

Response:

```json
{
  "id": "00u1dan0OseiAcmeQA5d",
  "status": "STAGED",
  "name": "Dan Osei",
  "created": "2026-12-26T09:00:00.000Z",
  "activated": null,
  "statusChanged": null,
  "lastLogin": null,
  "lastUpdated": "2026-12-26T09:00:00.000Z",
  "passwordChanged": null,
  "signInWith": "OKTA",
  "profile": {
    "firstName": "Dan",
    "lastName": "Osei",
    "login": "dosei@acme.example",
    "email": "dan.osei@acme.example"
  },
  "groupIds": []
}
```

## updateUser

Changes the profile attributes given, such as title, department, manager or email, and keeps the rest.

Request:

```json
{
  "user": "ada.lovelace@acme.example",
  "profile": {
    "title": "Principal Engineer",
    "managerId": null
  }
}
```

Response:

```json
{
  "id": "00u1ada0LovelaceQA5d",
  "status": "ACTIVE",
  "name": "Ada Lovelace",
  "created": "2024-03-04T08:00:00.000Z",
  "activated": "2024-03-04T08:00:01.000Z",
  "statusChanged": "2024-03-04T08:15:42.000Z",
  "lastLogin": "2026-12-24T09:12:31.000Z",
  "lastUpdated": "2026-11-30T10:20:00.000Z",
  "passwordChanged": "2026-09-01T07:45:10.000Z",
  "signInWith": "OKTA",
  "profile": {
    "firstName": "Ada",
    "lastName": "Lovelace",
    "login": "ada.lovelace@acme.example",
    "email": "ada.lovelace@acme.example",
    "title": "Principal Engineer",
    "department": "Engineering",
    "employeeNumber": "187"
  }
}
```

## changeUserStatus

Activates, suspends, unsuspends, unlocks or deactivates a user, resets or expires their password, resets their factors, or signs them out of Okta.

Request:

```json
{
  "user": "bob.martinez@acme.example",
  "action": "unlock"
}
```

Response:

```json
{
  "id": "00u1bob0MartinezQA5d",
  "login": "bob.martinez@acme.example",
  "name": "Bob Martinez",
  "action": "unlock",
  "signedOut": false,
  "statusBefore": "LOCKED_OUT",
  "status": "ACTIVE",
  "changingTo": null,
  "link": null,
  "readError": null
}
```

Request:

```json
{
  "user": "00u1cat0NakamuraQA5d",
  "action": "deactivate",
  "signOut": true
}
```

Response:

```json
{
  "id": "00u1cat0NakamuraQA5d",
  "login": "cat.nakamura@acme.example",
  "name": "Cat Nakamura",
  "action": "deactivate",
  "signedOut": true,
  "statusBefore": "ACTIVE",
  "status": "ACTIVE",
  "changingTo": "DEPROVISIONED",
  "link": null,
  "readError": null
}
```

Request:

```json
{
  "user": "00u1ada0LovelaceQA5d",
  "action": "resetPassword",
  "sendEmail": false
}
```

Response:

```json
{
  "id": "00u1ada0LovelaceQA5d",
  "login": "ada.lovelace@acme.example",
  "name": "Ada Lovelace",
  "action": "resetPassword",
  "signedOut": false,
  "statusBefore": "ACTIVE",
  "status": "RECOVERY",
  "changingTo": null,
  "link": "https://acme.okta.com/reset_password/XE6wE17zmphl3KqAPFxO",
  "readError": null
}
```

## findGroups

Finds groups by a part of their name and type, with how many users and apps each has.

Request:

```json
{
  "query": "eng",
  "type": "okta_group"
}
```

Response:

```json
{
  "groups": [
    {
      "id": "00g1engineeringQA05d",
      "name": "Engineering",
      "description": "Everyone who ships code",
      "type": "OKTA_GROUP",
      "created": "2024-01-10T09:00:00.000Z",
      "lastUpdated": "2026-06-02T12:00:00.000Z",
      "lastMembershipUpdated": "2026-12-20T16:30:00.000Z",
      "usersCount": 42,
      "appsCount": 6
    },
    {
      "id": "00g1engManagersQA005",
      "name": "Engineering Managers",
      "description": null,
      "type": "OKTA_GROUP",
      "created": "2024-01-10T09:00:00.000Z",
      "lastUpdated": "2026-06-02T12:00:00.000Z",
      "lastMembershipUpdated": "2026-12-20T16:30:00.000Z",
      "usersCount": 5,
      "appsCount": 1
    }
  ],
  "nextCursor": null
}
```

Request:

```json
{}
```

Response:

```json
{
  "groups": [
    {
      "id": "00g1everyoneAcmeQA5d",
      "name": "Everyone",
      "description": "All users in your organization",
      "type": "BUILT_IN",
      "created": "2024-01-10T09:00:00.000Z",
      "lastUpdated": "2026-06-02T12:00:00.000Z",
      "lastMembershipUpdated": "2026-12-20T16:30:00.000Z",
      "usersCount": 310,
      "appsCount": 3
    }
  ],
  "nextCursor": null
}
```

## getGroup

Reads a group with a page of its members, the apps it gives, and the group rules that add members to it.

Request:

```json
{
  "group": "Engineering",
  "limit": 2
}
```

Response:

```json
{
  "id": "00g1engineeringQA05d",
  "name": "Engineering",
  "description": "Everyone who ships code",
  "type": "OKTA_GROUP",
  "created": "2024-01-10T09:00:00.000Z",
  "lastUpdated": "2026-06-02T12:00:00.000Z",
  "lastMembershipUpdated": "2026-12-20T16:30:00.000Z",
  "members": [
    {
      "id": "00u1ada0LovelaceQA5d",
      "login": "ada.lovelace@acme.example",
      "name": "Ada Lovelace",
      "email": "ada.lovelace@acme.example",
      "status": "ACTIVE",
      "title": "Staff Engineer",
      "department": "Engineering",
      "created": "2024-03-04T08:00:00.000Z",
      "lastLogin": "2026-12-24T09:12:31.000Z"
    },
    {
      "id": "00u1bob0MartinezQA5d",
      "login": "bob.martinez@acme.example",
      "name": "Bob Martinez",
      "email": "bob.martinez@acme.example",
      "status": "LOCKED_OUT",
      "title": "Backend Engineer",
      "department": "Engineering",
      "created": "2024-03-04T08:00:00.000Z",
      "lastLogin": "2026-12-24T09:12:31.000Z"
    }
  ],
  "nextCursor": "00u1bob0next",
  "apps": [
    {
      "id": "0oa1githubAcmeQA005d",
      "label": "GitHub Enterprise",
      "name": "githubcloud",
      "status": "ACTIVE"
    }
  ],
  "rules": [
    {
      "id": "0pr1engByDeptQA0005d",
      "name": "Engineering by department",
      "status": "ACTIVE",
      "expression": "user.department==\"Engineering\""
    }
  ],
  "errors": {}
}
```

## saveGroup

Creates a group, or renames or describes one that is managed in Okta.

Request:

```json
{
  "name": "On-call",
  "description": "Who answers the pager this month"
}
```

Response:

```json
{
  "id": "00g1oncallAcmeQA0005",
  "name": "On-call",
  "description": "Who answers the pager this month",
  "type": "OKTA_GROUP",
  "created": "2024-01-10T09:00:00.000Z",
  "lastUpdated": "2026-06-02T12:00:00.000Z",
  "lastMembershipUpdated": "2026-12-20T16:30:00.000Z",
  "createdNow": true
}
```

Request:

```json
{
  "group": "00g1contractorsQA05d",
  "description": "External staff, reviewed quarterly"
}
```

Response:

```json
{
  "id": "00g1contractorsQA05d",
  "name": "Contractors",
  "description": "External staff, reviewed quarterly",
  "type": "OKTA_GROUP",
  "created": "2024-01-10T09:00:00.000Z",
  "lastUpdated": "2026-06-02T12:00:00.000Z",
  "lastMembershipUpdated": "2026-12-20T16:30:00.000Z",
  "createdNow": false
}
```

## changeGroupMembers

Adds users to a group and removes others, up to 50 in one call, with a result for each.

Request:

```json
{
  "group": "00g1contractorsQA05d",
  "add": [
    "cat.nakamura@acme.example",
    "dan@acme.example"
  ],
  "remove": [
    "00u1ada0LovelaceQA5d"
  ]
}
```

Response:

```json
{
  "groupId": "00g1contractorsQA05d",
  "changed": 2,
  "failed": 1,
  "results": [
    {
      "action": "add",
      "user": "cat.nakamura@acme.example",
      "ok": true
    },
    {
      "action": "add",
      "user": "dan@acme.example",
      "ok": false,
      "error": "Okta answered 404: Not found: Resource not found: dan@acme.example (User) (E0000007)"
    },
    {
      "action": "remove",
      "user": "00u1ada0LovelaceQA5d",
      "ok": true
    }
  ]
}
```

## findApps

Finds the org's app integrations by the start of their label and status.

Request:

```json
{
  "query": "git",
  "status": "active"
}
```

Response:

```json
{
  "apps": [
    {
      "id": "0oa1githubAcmeQA005d",
      "label": "GitHub Enterprise",
      "name": "githubcloud",
      "status": "ACTIVE",
      "signOnMode": "SAML_2_0",
      "features": [
        "PUSH_NEW_USERS",
        "PUSH_USER_DEACTIVATION"
      ],
      "created": "2024-02-01T10:00:00.000Z",
      "lastUpdated": "2026-10-15T14:00:00.000Z"
    }
  ],
  "nextCursor": null
}
```

Request:

```json
{
  "status": "inactive",
  "limit": 1
}
```

Response:

```json
{
  "apps": [
    {
      "id": "0oa1oldWikiAcmeQA05d",
      "label": "Old Wiki",
      "name": "template_wsfed",
      "status": "INACTIVE",
      "signOnMode": "WS_FEDERATION",
      "features": [],
      "created": "2024-02-01T10:00:00.000Z",
      "lastUpdated": "2026-10-15T14:00:00.000Z"
    }
  ],
  "nextCursor": "0oa1oldWikiAcmeQA05d"
}
```

## getApp

Reads an app with the groups it is assigned to and a page of the users who have it, directly or through a group.

Request:

```json
{
  "app": "GitHub Enterprise"
}
```

Response:

```json
{
  "id": "0oa1githubAcmeQA005d",
  "label": "GitHub Enterprise",
  "name": "githubcloud",
  "status": "ACTIVE",
  "signOnMode": "SAML_2_0",
  "features": [
    "PUSH_NEW_USERS",
    "PUSH_USER_DEACTIVATION"
  ],
  "created": "2024-02-01T10:00:00.000Z",
  "lastUpdated": "2026-10-15T14:00:00.000Z",
  "groups": [
    {
      "id": "00g1engineeringQA05d",
      "name": "Engineering",
      "priority": 0
    }
  ],
  "users": [
    {
      "id": "00u1ada0LovelaceQA5d",
      "userName": "ada.lovelace@acme.example",
      "name": "Ada Lovelace",
      "assignedBy": "group",
      "status": "PROVISIONED",
      "created": "2025-01-31T18:25:01.000Z",
      "lastSync": "2026-12-01T18:25:03.000Z"
    },
    {
      "id": "00u1cat0NakamuraQA5d",
      "userName": "cat.nakamura@acme.example",
      "name": "Cat Nakamura",
      "assignedBy": "user",
      "status": "PROVISIONED",
      "created": "2025-01-31T18:25:01.000Z",
      "lastSync": "2026-12-01T18:25:03.000Z"
    }
  ],
  "nextCursor": null
}
```

## changeAppAssignments

Gives an app to users and groups and takes it from others, up to 50 in one call, with a result for each.

Request:

```json
{
  "app": "0oa1salesforceQA0005",
  "assignUsers": [
    "00u1ada0LovelaceQA5d"
  ],
  "unassignUsers": [
    "00u1cat0NakamuraQA5d"
  ],
  "assignGroups": [
    "Engineering"
  ],
  "unassignGroups": [
    "00g1contractorsQA05d"
  ]
}
```

Response:

```json
{
  "appId": "0oa1salesforceQA0005",
  "changed": 3,
  "failed": 1,
  "results": [
    {
      "action": "assign",
      "user": "00u1ada0LovelaceQA5d",
      "ok": true
    },
    {
      "action": "unassign",
      "user": "00u1cat0NakamuraQA5d",
      "ok": true
    },
    {
      "action": "assign",
      "group": "Engineering",
      "ok": true
    },
    {
      "action": "unassign",
      "group": "00g1contractorsQA05d",
      "ok": false,
      "error": "Okta answered 403: You do not have permission to perform the requested action (E0000006). The token acts as the admin who made it: that admin's role may not allow this"
    }
  ]
}
```

## searchSystemLog

Finds events in the last 90 days, newest first, by user, type, outcome, IP address, target or words: sign-ins, admin changes, app access.

Request:

```json
{
  "user": "bob.martinez@acme.example",
  "eventTypes": [
    "user.session.start",
    "user.account.*"
  ],
  "outcome": "failure",
  "since": "24h"
}
```

Response:

```json
{
  "since": "2026-12-25T09:00:00.000Z",
  "until": null,
  "events": [
    {
      "uuid": "dc9fd3c0-598c-11ef-8478-2b7584bf8d5a",
      "published": "2026-12-26T08:41:20.353Z",
      "eventType": "user.session.start",
      "message": "User login to Okta",
      "severity": "WARN",
      "outcome": "FAILURE",
      "reason": "INVALID_CREDENTIALS",
      "actor": {
        "type": "User",
        "id": "00u1bob0MartinezQA5d",
        "name": "Bob Martinez",
        "login": "bob.martinez@acme.example"
      },
      "ip": "203.0.113.7",
      "place": "Lisbon, Lisbon, Portugal",
      "device": "CHROME, Mac OS X, Computer",
      "targets": [
        {
          "type": "AuthenticatorEnrollment",
          "id": "lae1pwd",
          "name": "Password",
          "login": "unknown"
        }
      ],
      "sessionId": "idx1x2y3z",
      "transactionId": "ab609228fe84ce59"
    }
  ],
  "nextCursor": null
}
```

Request:

```json
{
  "eventTypes": [
    "group.user_membership.add"
  ],
  "target": "00g1contractorsQA05d",
  "since": "2026-12-01",
  "until": "2026-12-26",
  "limit": 1
}
```

Response:

```json
{
  "since": "2026-12-01T00:00:00.000Z",
  "until": "2026-12-26T00:00:00.000Z",
  "events": [
    {
      "uuid": "e1a2b3c4-598c-11ef-8478-2b7584bf8d5a",
      "published": "2026-12-20T16:30:00.000Z",
      "eventType": "group.user_membership.add",
      "message": "Add user to group membership",
      "severity": "INFO",
      "outcome": "SUCCESS",
      "reason": null,
      "actor": {
        "type": "User",
        "id": "00u1ada0LovelaceQA5d",
        "name": "Ada Lovelace",
        "login": "ada.lovelace@acme.example"
      },
      "ip": null,
      "place": "",
      "device": "",
      "targets": [
        {
          "type": "User",
          "id": "00u1cat0NakamuraQA5d",
          "name": "Cat Nakamura",
          "login": "cat.nakamura@acme.example"
        },
        {
          "type": "UserGroup",
          "id": "00g1contractorsQA05d",
          "name": "Contractors",
          "login": "unknown"
        }
      ],
      "sessionId": "idx1x2y3z",
      "transactionId": "ab609228fe84ce59"
    }
  ],
  "nextCursor": "1796083200:1798243200:1766248200000_1"
}
```

## listPolicies

Lists the policies of one type (sign-on, app access, password, MFA enrollment...) with their conditions, settings and rules.

Request:

```json
{
  "type": "okta_sign_on"
}
```

Response:

```json
{
  "policies": [
    {
      "id": "00p1defaultQA0005d67",
      "name": "Default Policy",
      "description": "The default policy applies in all situations if no other policy applies.",
      "status": "ACTIVE",
      "priority": 1,
      "system": true,
      "lastUpdated": "2026-01-15T09:00:00.000Z",
      "conditions": {
        "people": {
          "groups": {
            "include": [
              "00g1everyoneAcmeQA5d"
            ]
          }
        }
      },
      "settings": null,
      "rules": [
        {
          "id": "0pr1officeQA00005d67",
          "name": "Require MFA",
          "status": "ACTIVE",
          "priority": 1,
          "system": false,
          "conditions": {
            "network": {
              "connection": "ANYWHERE"
            },
            "authContext": {
              "authType": "ANY"
            }
          },
          "actions": {
            "signon": {
              "access": "ALLOW",
              "requireFactor": true,
              "factorPromptMode": "SESSION",
              "session": {
                "usePersistentCookie": false,
                "maxSessionIdleMinutes": 120,
                "maxSessionLifetimeMinutes": 0
              }
            }
          }
        }
      ]
    }
  ],
  "nextCursor": null
}
```

Request:

```json
{
  "type": "password",
  "query": "Staff",
  "rules": false
}
```

Response:

```json
{
  "policies": [
    {
      "id": "00p1passwordQA005d67",
      "name": "Staff passwords",
      "description": null,
      "status": "ACTIVE",
      "priority": 1,
      "system": false,
      "lastUpdated": "2026-01-15T09:00:00.000Z",
      "conditions": {
        "people": {
          "groups": {
            "include": [
              "00g1everyoneAcmeQA5d"
            ]
          }
        }
      },
      "settings": {
        "password": {
          "complexity": {
            "minLength": 14
          },
          "age": {
            "historyCount": 4
          },
          "lockout": {
            "maxAttempts": 5
          }
        }
      }
    }
  ],
  "nextCursor": null
}
```

## getAccount

Reads who the token acts as, their admin roles, and the org: a quick check that the sign-in works.

Request:

```json
{}
```

Response:

```json
{
  "me": {
    "id": "00u1svc0MesherBotQA5",
    "login": "mesher.bot@acme.example",
    "name": "Mesher Bot",
    "status": "ACTIVE"
  },
  "roles": [
    {
      "id": "ra1orgadminQA0005d67",
      "label": "Organization Administrator",
      "type": "ORG_ADMIN",
      "status": "ACTIVE",
      "assignmentType": "USER"
    }
  ],
  "org": {
    "id": "00o1acmeQA00000005d6",
    "companyName": "Acme",
    "subdomain": "acme",
    "status": "ACTIVE",
    "created": "2024-01-10T09:00:00.000Z"
  },
  "errors": {}
}
```
