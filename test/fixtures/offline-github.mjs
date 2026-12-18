// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * A `fetch` that never leaves the machine, installed before the script loads.
 *
 * Used with `node --import` so the CLI entry point can be run end to end — the
 * one path a unit test cannot reach, because it only runs when the file *is* the
 * program. `OFFLINE_GITHUB_FAIL` makes it fail, which is the other half: a run
 * that cannot reach GitHub has to exit non-zero or a broken schedule stays green.
 */

import { readFile } from 'node:fs/promises'

/** meshersh/mesher's schemas, as the contents API serves them: the same as the copies in schemas/. */
const SCHEMA_RE = /^https:\/\/api\.github\.com\/repos\/meshersh\/mesher\/contents\/schemas\/([^/?]+)\?/

globalThis.fetch = async (url) => {
  if (process.env.OFFLINE_GITHUB_FAIL) throw new Error('fetch failed')
  const schema = SCHEMA_RE.exec(String(url))
  if (schema) {
    const text = await readFile(new URL(`../../schemas/${schema[1]}`, import.meta.url), 'utf8')
    return { ok: true, status: 200, text: async () => text }
  }
  if (String(url).startsWith('https://api.github.com/')) {
    return { ok: true, status: 200, json: async () => ({ total_count: 0, items: [] }) }
  }
  return { ok: false, status: 404, statusText: 'Not Found' }
}
