// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/sync-schemas.mjs: schemas/ against meshersh/mesher's, by
 * the contents API. GitHub is a function: no test touches the network.
 */

import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { execPath } from 'node:process'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import { FILES, SCHEMA_REPO, contentsUrl, fetchSchema, main, readSchema, syncSchemas, tokenFrom, writeSchema } from '../scripts/sync-schemas.mjs'
import { SCHEMAS_DIR } from '../scripts/workflow-rules.mjs'

const local = Object.fromEntries(FILES.map((file) => [file, readFileSync(new URL(file, SCHEMAS_DIR), 'utf8')]))

/** GitHub's contents API serving `files`, and the requests it got. */
function github(files, status = 200) {
  const requests = []
  const fetchImpl = async (url, init) => {
    requests.push({ url, headers: init.headers })
    const file = decodeURIComponent(new URL(url).pathname.split('/').at(-1))
    if (status !== 200) return { ok: false, status, statusText: status === 404 ? '' : 'Server Error', text: async () => '' }
    return { ok: true, status, statusText: 'OK', text: async () => files[file] }
  }
  return { fetchImpl, requests }
}

test('the schemas come from meshersh/mesher main, read with a token', async () => {
  assert.deepEqual(FILES, ['manifest.schema.json', 'mesher-workflow.schema.json', 'mesher-workflows.schema.json'])
  assert.equal(contentsUrl('a.json'), 'https://api.github.com/repos/meshersh/mesher/contents/schemas/a.json?ref=main')
  assert.equal(tokenFrom({ MESHER_SCHEMAS_TOKEN: 'm', GITHUB_TOKEN: 'g', GH_TOKEN: 'h' }), 'm')
  assert.equal(tokenFrom({ GITHUB_TOKEN: 'g', GH_TOKEN: 'h' }), 'g')
  assert.equal(tokenFrom({ GH_TOKEN: 'h' }), 'h')
  assert.equal(tokenFrom({}), '')
  const { fetchImpl, requests } = github({ 'a.json': '{}' })
  assert.equal(await fetchSchema('a.json', 't', fetchImpl), '{}')
  assert.equal(requests[0].headers.authorization, 'Bearer t')
  assert.equal(requests[0].headers.accept, 'application/vnd.github.raw+json')
  await fetchSchema('a.json', '', fetchImpl)
  assert.equal('authorization' in requests[1].headers, false)
  await assert.rejects(fetchSchema('a.json', '', github({}, 404).fetchImpl), new Error(`${SCHEMA_REPO} schemas/a.json: 404; meshersh/mesher is private: give a token that can read it (MESHER_SCHEMAS_TOKEN or GITHUB_TOKEN)`))
  await assert.rejects(fetchSchema('a.json', 't', github({}, 500).fetchImpl), new Error(`${SCHEMA_REPO} schemas/a.json: 500 Server Error`))
})

test('a copy that is not byte for byte mesher\'s is stale, and --write replaces it', async () => {
  const upstream = { ...local, 'mesher-workflow.schema.json': `${local['mesher-workflow.schema.json']}\n` }
  const written = {}
  const options = (write, missing = []) => ({
    write,
    fetchText: async (file) => upstream[file],
    readLocal: async (file) => {
      if (missing.includes(file)) throw new Error('ENOENT')
      return local[file]
    },
    writeLocal: async (file, text) => {
      written[file] = text
    },
  })
  assert.deepEqual(await syncSchemas(options(false)), { stale: ['mesher-workflow.schema.json'] })
  assert.deepEqual(written, {})
  assert.deepEqual(await syncSchemas(options(true, ['manifest.schema.json'])), { stale: ['manifest.schema.json', 'mesher-workflow.schema.json'] })
  assert.deepEqual(Object.keys(written), ['manifest.schema.json', 'mesher-workflow.schema.json'])
  assert.equal(written['mesher-workflow.schema.json'], upstream['mesher-workflow.schema.json'])
})

test('the command checks by default, writes with --write, and refuses anything else', async () => {
  const run = async (args, files = local) => {
    const logged = []
    const written = []
    const code = await main({
      args,
      token: 't',
      fetchImpl: github(files).fetchImpl,
      readLocal: async (file) => local[file],
      writeLocal: async (file) => written.push(file),
      log: (line) => logged.push(line),
    })
    return { code, logged, written }
  }
  assert.deepEqual(await run([]), { code: 0, logged: ['schemas/ matches meshersh/mesher@main.'], written: [] })
  assert.equal((await run(['--check'])).code, 0)
  const moved = { ...local, 'manifest.schema.json': '{}' }
  const stale = await run(['--check'], moved)
  assert.equal(stale.code, 1)
  assert.deepEqual(stale.logged, ['schemas/ differs from meshersh/mesher@main: manifest.schema.json. Run node scripts/sync-schemas.mjs --write, and check the workflows rules against the change.'])
  assert.deepEqual(await run(['--write'], moved), { code: 0, logged: ['Wrote manifest.schema.json from meshersh/mesher@main.'], written: ['manifest.schema.json'] })
  assert.deepEqual(await run(['--fix']), { code: 2, logged: ['Unknown argument --fix: use --check (the default) or --write.'], written: [] })
})

test('the copies are read from, and written to, schemas/', async () => {
  assert.equal(await readSchema('mesher-workflows.schema.json'), local['mesher-workflows.schema.json'])
  const dir = await mkdtemp(join(tmpdir(), 'schemas-'))
  const url = pathToFileURL(`${dir}/`)
  await writeSchema('x.json', '{}', url)
  assert.equal(await readSchema('x.json', url), '{}')
  await rm(dir, { recursive: true })
})

test('run as a program, it says whether schemas/ matches, and exits non-zero when mesher cannot be read', async () => {
  const run = (env) =>
    new Promise((done) => {
      const child = spawn(
        execPath,
        ['--import', fileURLToPath(new URL('./fixtures/offline-github.mjs', import.meta.url)), fileURLToPath(new URL('../scripts/sync-schemas.mjs', import.meta.url))],
        { env: { PATH: process.env.PATH, ...env } },
      )
      let stdout = ''
      let stderr = ''
      child.stdout.on('data', (chunk) => (stdout += chunk))
      child.stderr.on('data', (chunk) => (stderr += chunk))
      child.on('close', (code) => done({ code, stdout, stderr }))
    })
  assert.deepEqual(await run({}), { code: 0, stdout: 'schemas/ matches meshersh/mesher@main.\n', stderr: '' })
  assert.deepEqual(await run({ OFFLINE_GITHUB_FAIL: '1' }), { code: 1, stdout: '', stderr: 'fetch failed\n' })
})
