// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/** Tests for scripts/repo-names.mjs: a renamed repository's two names are one, and no others are. */

import assert from 'node:assert/strict'
import test from 'node:test'

import { RENAMED_REPOS, repoKey, underBothNames } from '../scripts/repo-names.mjs'

const [OLD, NEW] = ['meshersh/mesher-hooks', 'meshersh/mesher-intakes']

test('both names of a renamed repository have one key, and every other name its own', () => {
  assert.deepEqual(RENAMED_REPOS, [[OLD, NEW]])
  for (const name of [OLD, NEW, 'Meshersh/Mesher-Hooks', 'MESHERSH/MESHER-INTAKES']) assert.equal(repoKey(name), OLD)
  for (const name of ['acme/mesher-hooks', 'acme/mesher-intakes', `${OLD}-2`, 'mesher-hooks', '']) assert.equal(repoKey(name), name)
  assert.equal(repoKey('Acme/Hooks'), 'acme/hooks')
})

test('an index holds a renamed repository under both names, and a name of its own wins', () => {
  assert.deepEqual(underBothNames(new Map([[OLD, 1], ['a/b', 2]])), new Map([[OLD, 1], ['a/b', 2], [NEW, 1]]))
  assert.deepEqual(underBothNames(new Map([[NEW, 1]])), new Map([[NEW, 1], [OLD, 1]]))
  assert.deepEqual(underBothNames(new Map([[OLD, 1], [NEW, 2]])), new Map([[OLD, 1], [NEW, 2]]))
  const unrelated = new Map([['a/b', 1]])
  assert.deepEqual(underBothNames(unrelated), new Map([['a/b', 1]]))
})
