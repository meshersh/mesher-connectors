// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Repositories GitHub knows, or will know, by a second name.
 *
 * GitHub's search reports a renamed repository by its new name at once,
 * while what is already published (a workflow's `workflow.json` at its
 * release tag, the last catalog) still says the old one. The catalog
 * builders look repositories up by name, so they ask here which names are
 * one repository. A catalog's rows carry the name GitHub reports, and a
 * workflow's triggers the name its package says; only `hooks-catalog.json`
 * keeps a renamed repository's old name (`oldName`), for released mesher
 * servers, which compare names exactly.
 */

/** `[old name, new name]` of each renamed repository, lowercase: the only names taken as one. */
export const RENAMED_REPOS = Object.freeze([Object.freeze(['meshersh/mesher-hooks', 'meshersh/mesher-intakes'])])

/** One key for a repository whichever of its names `fullName` is, in any case, as GitHub names are. */
export function repoKey(fullName) {
  const name = fullName.toLowerCase()
  return RENAMED_REPOS.find((names) => names.includes(name))?.[0] ?? name
}

/** The old name of a renamed repository, whichever of its names `fullName` is; any other name as it is. */
export function oldName(fullName) {
  const key = repoKey(fullName)
  return RENAMED_REPOS.some(([before]) => before === key) ? key : fullName
}

/**
 * `index`, a Map by lowercase repository name, with each renamed repository
 * it holds under one name found under the other too. A name that has an
 * entry of its own keeps it.
 */
export function underBothNames(index) {
  const both = new Map(index)
  for (const [before, after] of RENAMED_REPOS) {
    if (index.has(before) && !index.has(after)) both.set(after, index.get(before))
    if (index.has(after) && !index.has(before)) both.set(before, index.get(after))
  }
  return both
}
