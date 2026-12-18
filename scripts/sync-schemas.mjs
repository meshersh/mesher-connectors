// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Keeps `schemas/` in step with meshersh/mesher's `schemas/` on main: the
 * package, index and manifest schemas the workflows catalog checks against
 * (`scripts/workflow-rules.mjs`).
 *
 *   node scripts/sync-schemas.mjs [--check]   exit 1 when a copy differs
 *   node scripts/sync-schemas.mjs --write     write mesher's files over them
 *
 * meshersh/mesher is private, so this reads through GitHub's contents API
 * with a token that can read it: MESHER_SCHEMAS_TOKEN, else GITHUB_TOKEN,
 * else GH_TOKEN (`GITHUB_TOKEN=$(gh auth token)` locally). The copies are
 * byte for byte: never edit them by hand.
 */

import { readFile, writeFile } from 'node:fs/promises'
import { argv, env, exit } from 'node:process'

import { SCHEMA_FILES, SCHEMAS_DIR } from './workflow-rules.mjs'

/** Where the schemas come from. */
export const SCHEMA_REPO = 'meshersh/mesher'
export const SCHEMA_REF = 'main'

/** The file names, in a stable order. */
export const FILES = Object.values(SCHEMA_FILES).sort()

/** The contents API URL of mesher's `schemas/<file>` on main. */
export const contentsUrl = (file) => `https://api.github.com/repos/${SCHEMA_REPO}/contents/schemas/${file}?ref=${SCHEMA_REF}`

/** The token to read meshersh/mesher with, from the environment. */
export const tokenFrom = (environment) => environment.MESHER_SCHEMAS_TOKEN || environment.GITHUB_TOKEN || environment.GH_TOKEN || ''

/** Reads mesher's `schemas/<file>` as text; throws when it cannot. */
export async function fetchSchema(file, token, fetchImpl = fetch) {
  const response = await fetchImpl(contentsUrl(file), {
    headers: {
      accept: 'application/vnd.github.raw+json',
      'x-github-api-version': '2022-11-28',
      'user-agent': 'mesher-connectors-schemas',
      ...(token ? { authorization: `Bearer ${token}` } : {}),
    },
  })
  if (!response.ok) {
    const hint = response.status === 404 ? `; ${SCHEMA_REPO} is private: give a token that can read it (MESHER_SCHEMAS_TOKEN or GITHUB_TOKEN)` : ''
    throw new Error(`${SCHEMA_REPO} schemas/${file}: ${[response.status, response.statusText].filter(Boolean).join(' ')}${hint}`)
  }
  return response.text()
}

/**
 * Compares, or with `write` copies, every schema: `{ stale }`, the files
 * whose copy is not mesher's (all of them written, with `write`).
 */
export async function syncSchemas({ write = false, fetchText, readLocal, writeLocal }) {
  const stale = []
  for (const file of FILES) {
    const upstream = await fetchText(file)
    const local = await readLocal(file).catch(() => null)
    if (local === upstream) continue
    stale.push(file)
    if (write) await writeLocal(file, upstream)
  }
  return { stale }
}

/** The copy of `file` in `dir` (`schemas/`). */
export const readSchema = (file, dir = SCHEMAS_DIR) => readFile(new URL(file, dir), 'utf8')

/** Writes `text` as the copy of `file` in `dir` (`schemas/`). */
export const writeSchema = (file, text, dir = SCHEMAS_DIR) => writeFile(new URL(file, dir), text)

/** Runs the command: the exit code. */
export async function main({
  args = argv.slice(2),
  token = tokenFrom(env),
  fetchImpl = fetch,
  readLocal = readSchema,
  writeLocal = writeSchema,
  log = console.log,
} = {}) {
  const unknown = args.filter((arg) => arg !== '--check' && arg !== '--write')
  if (unknown.length > 0) {
    log(`Unknown argument ${unknown[0]}: use --check (the default) or --write.`)
    return 2
  }
  const write = args.includes('--write')
  const { stale } = await syncSchemas({ write, fetchText: (file) => fetchSchema(file, token, fetchImpl), readLocal, writeLocal })
  if (stale.length === 0) {
    log(`schemas/ matches ${SCHEMA_REPO}@${SCHEMA_REF}.`)
    return 0
  }
  if (write) {
    log(`Wrote ${stale.join(', ')} from ${SCHEMA_REPO}@${SCHEMA_REF}.`)
    return 0
  }
  log(`schemas/ differs from ${SCHEMA_REPO}@${SCHEMA_REF}: ${stale.join(', ')}. Run node scripts/sync-schemas.mjs --write, and check the workflows rules against the change.`)
  return 1
}

const invokedDirectly = argv[1] && import.meta.url === new URL(`file://${argv[1]}`).href

if (invokedDirectly) {
  main().then(
    (code) => exit(code),
    (error) => {
      console.error(error.message)
      exit(1)
    },
  )
}
