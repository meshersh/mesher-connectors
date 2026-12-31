// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/build-hooks-catalog.mjs: what makes a hook listable
 * (index, hook.json, a safe icon, its own release with `<name>.wasm`), what
 * leaves it or its repository out, under the old names (hook) and the new
 * ones (intake), and the two files written.
 */

import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { execPath } from 'node:process'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import {
  HOOKS_CATALOG_FILE,
  HOOK_TOPIC,
  INTAKES_CATALOG_FILE,
  INTAKE_TOPIC,
  buildHooksCatalog,
  hookCompleteness,
  main,
  rankHooks,
  readHook,
  toHookEntry,
  toHookRow,
  toHooksCatalog,
  toIntakesCatalog,
} from '../scripts/build-hooks-catalog.mjs'
import { hookIndex } from '../scripts/build-workflows-catalog.mjs'
import { hookDoc } from './fixtures/hooks.mjs'

const SVG = '<svg xmlns="http://www.w3.org/2000/svg"/>'
const NOW = Date.parse('2026-12-08T00:00:00Z')

const repoOf = (fullName = 'acme/hooks', overrides = {}) => ({
  fullName,
  owner: fullName.split('/')[0],
  name: fullName.split('/')[1],
  description: 'Hooks.',
  license: 'Apache-2.0',
  topics: [HOOK_TOPIC, 'webhooks'],
  stars: 5,
  archived: false,
  pushedAt: '2026-12-01T00:00:00Z',
  defaultBranch: 'main',
  url: `https://github.com/${fullName}`,
  repo: { full_name: fullName, html_url: `https://github.com/${fullName}` },
  ...overrides,
})

const raw = (fullName, path) => `https://raw.githubusercontent.com/${fullName}/main/${path}`
const atTag = (fullName, tag, path) => `https://raw.githubusercontent.com/${fullName}/refs/tags/${tag}/${path}`
const tagUrl = (fullName, tag) => `https://api.github.com/repos/${fullName}/releases/tags/${tag}`

/** A repository's layout before and after the rename: its index, the key there, and where an intake is. */
const OLD = { index: 'mesher-hooks.json', key: 'hooks', dir: 'hooks', file: 'hook.json' }
const NEW = { index: 'mesher-intakes.json', key: 'intakes', dir: 'intakes', file: 'intake.json' }
const at = ({ dir, file }, name) => `${dir}/${name}/${file}`
const indexOf = ({ key }, paths) => JSON.stringify({ manifestVersion: 1, [key]: paths.map((manifest) => ({ manifest })) })

/**
 * Fetchers over one repository holding `names` as hooks, each released,
 * with `extra` URLs overriding (null for a 404, an Error to throw). `head`
 * is the layout of the default branch, `tagged` of the release tags.
 */
function fetchersFor(fullName, names, extra = {}, { head = OLD, tagged = head } = {}) {
  const urls = new Map()
  urls.set(raw(fullName, head.index), indexOf(head, names.map((name) => at(head, name))))
  for (const name of names) {
    const tag = `${name}-v1.0.0`
    for (const url of [raw(fullName, at(head, name)), atTag(fullName, tag, at(tagged, name))]) {
      urls.set(url, JSON.stringify(hookDoc({ name })))
    }
    urls.set(atTag(fullName, tag, `${tagged.dir}/${name}/icon.svg`), Buffer.from(SVG))
    urls.set(tagUrl(fullName, tag), {
      tag_name: tag,
      published_at: '2026-12-02T00:00:00Z',
      assets: [{ name: `${name}.wasm`, size: 10, digest: 'sha256:ab' }, { name: `${name}.wasm.sha256`, size: 78 }],
    })
  }
  for (const [url, value] of Object.entries(extra)) urls.set(url, value)
  const get = async (url) => {
    const value = urls.has(url) ? urls.get(url) : null
    if (value instanceof Error) throw value
    return value
  }
  return { fetchJson: get, fetchText: get, fetchBytes: get, urls }
}

test('a hook with a safe icon and its own release is listed, with where to install it from', async () => {
  const fetchers = fetchersFor('acme/hooks', ['demo'])
  const read = await readHook(repoOf(), 'hooks/demo/hook.json', fetchers)
  assert.deepEqual(read.warnings, [])
  assert.deepEqual(read.hook.release, {
    tag: 'demo-v1.0.0',
    publishedAt: '2026-12-02T00:00:00Z',
    asset: { name: 'demo.wasm', size: 10, digest: 'sha256:ab' },
    checksum: 'demo.wasm.sha256',
  })
  assert.equal(read.hook.icon, atTag('acme/hooks', 'demo-v1.0.0', 'hooks/demo/icon.svg'))
  assert.equal(read.hook.group, 'software')
})

test('the row is the hook.json and icon at the release tag, which a host installs, not the default branch', async () => {
  const path = 'hooks/demo/hook.json'
  // main moved on without a new release: other events, another icon.
  const fetchers = fetchersFor('acme/hooks', ['demo'], {
    [raw('acme/hooks', path)]: JSON.stringify(hookDoc({ events: [{ name: 'demo.renamed' }], icon: 'other.svg' })),
    [raw('acme/hooks', 'hooks/demo/other.svg')]: Buffer.from(SVG),
  })
  const read = await readHook(repoOf(), path, fetchers)
  assert.deepEqual(read.hook.events, [{ name: 'demo.happened', description: 'Something happened.' }])
  assert.equal(read.hook.icon, atTag('acme/hooks', 'demo-v1.0.0', 'hooks/demo/icon.svg'))
})

test('a hook whose icon, release or tagged hook.json is missing or wrong is not listed', async () => {
  const path = 'hooks/demo/hook.json'
  const tag = 'demo-v1.0.0'
  const reason = async (extra) => (await readHook(repoOf(), path, fetchersFor('acme/hooks', ['demo'], extra))).reason
  assert.equal(await reason({ [raw('acme/hooks', path)]: '{' }).then((r) => r.startsWith('hooks/demo/hook.json is not valid JSON')), true)
  assert.equal(await reason({ [atTag('acme/hooks', tag, 'hooks/demo/icon.svg')]: null }), 'hooks/demo/hook.json: its icon hooks/demo/icon.svg is not in demo-v1.0.0.')
  assert.equal(
    await reason({ [atTag('acme/hooks', tag, 'hooks/demo/icon.svg')]: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"><script/></svg>') }),
    'hooks/demo/icon.svg: not a safe icon: an SVG icon may not use <script>.',
  )
  const pngDoc = JSON.stringify(hookDoc({ icon: 'icon.png' }))
  const png = fetchersFor('acme/hooks', ['demo'], { [raw('acme/hooks', path)]: pngDoc, [atTag('acme/hooks', tag, path)]: pngDoc, [atTag('acme/hooks', tag, 'hooks/demo/icon.png')]: Buffer.from('GIF') })
  assert.equal((await readHook(repoOf(), path, png)).reason, 'hooks/demo/icon.png: not a safe icon: not a PNG: its signature is wrong.')
  // A safe icon too big for the data: URI a hook prints (mesher's MAX_ICON).
  const big = Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg"><desc>${'x'.repeat(13 * 1024)}</desc></svg>`)
  assert.match(await reason({ [atTag('acme/hooks', tag, 'hooks/demo/icon.svg')]: big }), /^hooks\/demo\/icon\.svg: as a data: URI it has \d+ bytes, and an intake's icon may have at most 16384\.$/)
  assert.equal(await reason({ [tagUrl('acme/hooks', tag)]: null }), '"demo" 1.0.0 has no release demo-v1.0.0, so there is no component to install.')
  assert.equal(await reason({ [tagUrl('acme/hooks', tag)]: { assets: [{ name: 'other.wasm' }] } }), 'Release "demo-v1.0.0" has no "demo.wasm" asset.')
  assert.equal(await reason({ [tagUrl('acme/hooks', tag)]: {} }), 'Release "demo-v1.0.0" has no "demo.wasm" asset.')
  assert.equal(
    await reason({ [tagUrl('acme/hooks', tag)]: { assets: [{ name: 'demo.wasm', digest: 'sha256:ab' }] } }),
    'Release "demo-v1.0.0" has no "demo.wasm.sha256" asset, which a host checks "demo.wasm" against.',
  )
  assert.equal(await reason({ [atTag('acme/hooks', tag, path)]: null }), 'At demo-v1.0.0: No hooks/demo/hook.json in this repository.')
  assert.equal(
    await reason({ [atTag('acme/hooks', tag, path)]: JSON.stringify(hookDoc({ version: '0.9.0' })) }),
    'hooks/demo/hook.json at demo-v1.0.0 is "demo" 0.9.0, not "demo" 1.0.0.',
  )
  assert.equal(
    await reason({ [atTag('acme/hooks', tag, path)]: JSON.stringify(hookDoc({ name: 'other' })) }),
    'hooks/demo/hook.json at demo-v1.0.0 is "other" 1.0.0, not "demo" 1.0.0.',
  )

  const bare = await readHook(
    repoOf(),
    path,
    fetchersFor('acme/hooks', ['demo'], { [tagUrl('acme/hooks', tag)]: { prerelease: true, assets: [{ name: 'demo.wasm' }, { name: 'demo.wasm.sha256' }] } }),
  )
  assert.deepEqual(bare.warnings, [
    'GitHub publishes no digest for "demo.wasm" of release "demo-v1.0.0"; a host checks it against "demo.wasm.sha256" alone.',
    'Release "demo-v1.0.0", which "demo" installs from, is marked as a pre-release.',
  ])
  assert.deepEqual(bare.hook.release, { tag, publishedAt: '', asset: { name: 'demo.wasm', size: 0, digest: '' }, checksum: 'demo.wasm.sha256' })
})

test('a repository lists the hooks that check out, and says why it left the others out', async () => {
  const fullName = 'acme/hooks'
  const fetchers = fetchersFor(fullName, ['alpha', 'beta', 'gamma', 'zeta'], {
    [tagUrl(fullName, 'beta-v1.0.0')]: null,
    [raw(fullName, 'hooks/gamma/hook.json')]: new Error('timeout'),
    // Two files claiming one name: the second is left out.
    [raw(fullName, 'hooks/zeta/hook.json')]: JSON.stringify(hookDoc({ name: 'alpha' })),
    [atTag(fullName, 'alpha-v1.0.0', 'hooks/zeta/hook.json')]: JSON.stringify(hookDoc({ name: 'alpha' })),
    [atTag(fullName, 'alpha-v1.0.0', 'hooks/zeta/icon.svg')]: Buffer.from(SVG),
  })
  const entry = await toHookEntry(repoOf(fullName), fetchers, { concurrency: 2 })
  assert.equal(entry.ok, true)
  assert.deepEqual(entry.hooks.map((hook) => hook.name), ['alpha'])
  assert.deepEqual(entry.warnings, [
    'Left out of the catalog: "beta" 1.0.0 has no release beta-v1.0.0, so there is no component to install.',
    'Left out of the catalog: hooks/gamma/hook.json could not be read: timeout',
    'Left out of the catalog: hooks/zeta/hook.json: another intake of this repository is already named "alpha".',
  ])
})

test('a read that fails keeps what the last catalog listed, rather than delisting a working hook', async () => {
  const fullName = 'acme/hooks'
  const listedBefore = (await toHookEntry(repoOf(fullName), fetchersFor(fullName, ['alpha', 'gamma']))).hooks
  const previous = { full_name: fullName, hooks: listedBefore }

  // A 502 on one hook's release lookup: that hook stays, as it was.
  const flaky = fetchersFor(fullName, ['alpha', 'gamma'], { [tagUrl(fullName, 'gamma-v1.0.0')]: new Error('502 Bad Gateway') })
  const one = await toHookEntry(repoOf(fullName), flaky, { previous })
  assert.deepEqual(one.hooks, listedBefore)
  assert.deepEqual(one.warnings, ['hooks/gamma/hook.json could not be read: 502 Bad Gateway; listed as the last catalog had it.'])

  // The index itself: the whole row stays.
  const down = fetchersFor(fullName, ['alpha', 'gamma'], { [raw(fullName, 'mesher-hooks.json')]: new Error('503 Service Unavailable') })
  const row = await toHookEntry(repoOf(fullName), down, { previous })
  assert.equal(row.ok, true)
  assert.deepEqual(row.hooks, listedBefore)
  assert.deepEqual(row.warnings, ['mesher-hooks.json could not be read: 503 Service Unavailable; listed as the last catalog had it.'])

  // Nothing listed before: left out with the reason, not a failed build.
  const fresh = await toHookEntry(repoOf(fullName), down)
  assert.equal(fresh.ok, false)
  assert.equal(fresh.reason, 'mesher-hooks.json could not be read: 503 Service Unavailable')

  // Through the whole build, with the last catalog's row.
  const catalog = await buildHooksCatalog({ ...searching([item(fullName)], down), now: () => NOW, previous: { repositories: [previous, null] } })
  assert.deepEqual(catalog.repositories[0].hooks, listedBefore)
  const broken = await buildHooksCatalog({ ...searching([item(fullName)], down), now: () => NOW, previous: { repositories: 'nope' } })
  assert.equal(broken.counts.excluded, 1)
})

test('a renamed repository keeps what the last catalog listed under its other name, and no other repository does', async () => {
  const [oldName, newName] = ['meshersh/mesher-hooks', 'meshersh/mesher-intakes']
  const build = async (now, last) => {
    const listed = (await toHookEntry(repoOf(last), fetchersFor(last, ['alpha', 'gamma']))).hooks
    const flaky = fetchersFor(now, ['alpha', 'gamma'], { [tagUrl(now, 'gamma-v1.0.0')]: new Error('502 Bad Gateway') })
    const catalog = await buildHooksCatalog({ ...searching([item(now)], flaky), now: () => NOW, previous: { repositories: [{ full_name: last, hooks: listed }] } })
    return { listed, row: catalog.repositories[0] }
  }
  for (const [now, last] of [[newName, oldName], [oldName, newName], [newName, 'Meshersh/Mesher-Hooks']]) {
    const { listed, row } = await build(now, last)
    assert.equal(row.full_name, now)
    assert.deepEqual(row.hooks.map((hook) => hook.name), ['alpha', 'gamma'])
    assert.deepEqual(row.hooks[1], listed[1])
    assert.deepEqual(row.warnings, ['hooks/gamma/hook.json could not be read: 502 Bad Gateway; listed as the last catalog had it.'])
  }
  for (const last of ['meshersh/mesher-hooks-2', 'acme/mesher-hooks', 'acme/mesher-intakes']) {
    const { row } = await build(newName, last)
    assert.deepEqual(row.hooks.map((hook) => hook.name), ['alpha'], last)
  }
})

test('a repository with no accepted licence, no index or no listable hook is excluded', async () => {
  const gpl = await toHookEntry(repoOf('acme/gpl', { license: 'GPL-3.0' }), fetchersFor('acme/gpl', ['demo']))
  assert.equal(gpl.ok, false)
  assert.match(gpl.reason, /GPL-3\.0/)
  const noIndex = await toHookEntry(repoOf('acme/none'), fetchersFor('acme/other', ['demo']))
  assert.equal(noIndex.reason, 'No mesher-intakes.json or mesher-hooks.json in this repository.')
  const none = await toHookEntry(repoOf(), fetchersFor('acme/hooks', ['a', 'b'], { [tagUrl('acme/hooks', 'a-v1.0.0')]: null, [tagUrl('acme/hooks', 'b-v1.0.0')]: null }))
  assert.equal(none.ok, false)
  assert.equal(none.reason, '"a" 1.0.0 has no release a-v1.0.0, so there is no component to install. "b" 1.0.0 has no release b-v1.0.0, so there is no component to install.')
})

test('rows are ranked, and a hook name two repositories use is flagged on both', () => {
  const hook = (name, description = 'x') => ({ name, description })
  const entries = [
    { ...repoOf('a/one', { stars: 1 }), ok: true, warnings: [], hooks: [hook('shared'), hook('own')] },
    { ...repoOf('b/two', { stars: 500 }), ok: true, warnings: ['w'], hooks: [hook('shared', '')] },
  ]
  const ranked = rankHooks(entries, NOW)
  assert.deepEqual(ranked.map((entry) => [entry.rank, entry.fullName]), [[1, 'b/two'], [2, 'a/one']])
  assert.deepEqual(ranked[0].nameConflicts, [{ name: 'shared', with: ['a/one'] }])
  assert.deepEqual(ranked[1].nameConflicts, [{ name: 'shared', with: ['b/two'] }])
  const row = toHookRow(ranked[0])
  assert.deepEqual(Object.keys(row), ['full_name', 'html_url', 'rank', 'score', 'warnings', 'nameConflicts', 'hooks'])
  assert.equal('nameConflicts' in toHookRow(rankHooks([entries[0]], NOW)[0]), false)
  assert.equal(hookCompleteness({ ...entries[1], description: '', topics: [HOOK_TOPIC], archived: true }), 0)
  assert.equal(hookCompleteness(entries[0]), 1)
  // Equal scores fall back to stars, then the name.
  const tied = rankHooks([{ ...entries[0], fullName: 'z/z' }, { ...entries[0], fullName: 'a/a' }], NOW)
  assert.deepEqual(tied.map((entry) => entry.fullName), ['a/a', 'z/z'])
})

/** Search results for the `items` that hold the topic searched for, then every other URL from `fetchers`. */
function searching(items, fetchers) {
  const fetchJson = async (url) => {
    if (url.startsWith('https://api.github.com/search/repositories?')) {
      const topic = /q=topic(?:%3A|:)(mesher-hook|mesher-intake)\+is(?:%3A|:)public/.exec(url)?.[1]
      assert.ok(topic, url)
      const found = items.filter((candidate) => candidate.topics.includes(topic))
      return { total_count: found.length, items: found }
    }
    return fetchers.fetchJson(url)
  }
  return { ...fetchers, fetchJson }
}

const item = (fullName, license = 'Apache-2.0', topics = [HOOK_TOPIC]) => ({
  full_name: fullName,
  name: fullName.split('/')[1],
  owner: { login: fullName.split('/')[0] },
  description: 'Hooks.',
  license: { spdx_id: license },
  topics,
  stargazers_count: 3,
  pushed_at: '2026-12-01T00:00:00Z',
  default_branch: 'main',
  html_url: `https://github.com/${fullName}`,
})

test('the hooks catalog lists, counts and excludes', async () => {
  const fetchers = fetchersFor('acme/hooks', ['demo'])
  const catalog = await buildHooksCatalog({ ...searching([item('acme/hooks'), item('acme/gpl', 'GPL-3.0')], fetchers), now: () => NOW })
  assert.equal(catalog.generatedAt, '2026-12-08T00:00:00.000Z')
  assert.equal(catalog.topic, 'mesher-hook')
  assert.deepEqual(catalog.counts, { found: 2, listed: 1, hooks: 1, excluded: 1, warned: 0 })
  assert.equal(catalog.repositories[0].full_name, 'acme/hooks')
  assert.equal(catalog.repositories[0].hooks[0].name, 'demo')
  assert.deepEqual(catalog.excluded.map((row) => [row.full_name, row.license]), [['acme/gpl', 'GPL-3.0']])
  assert.equal(catalog.truncated, false)
})

test('main writes both catalogs, and only when something changed', async () => {
  const fetchers = searching([item('acme/hooks')], fetchersFor('acme/hooks', ['demo']))
  const written = []
  const logs = []
  const outputs = []
  const run = (files) =>
    main({
      fetchers,
      log: (line) => logs.push(line),
      readPrevious: async (path) => files[path],
      write: async (path, contents) => written.push([path, contents]),
      setOutput: async (changed) => outputs.push(changed),
    })
  const first = await run({ [HOOKS_CATALOG_FILE]: 'not json' })
  assert.equal(first.changed, true)
  assert.deepEqual(written.map(([path]) => path), ['hooks-catalog.json', 'intakes-catalog.json'])
  assert.match(logs[0], /^1 intakes in 1 repositories \(0 with warnings\), 0 excluded\. Intakes and hooks catalogs updated\.$/)
  const files = Object.fromEntries(written)
  assert.deepEqual(toIntakesCatalog(JSON.parse(files[HOOKS_CATALOG_FILE])), JSON.parse(files[INTAKES_CATALOG_FILE]))
  const again = await run(files)
  assert.equal(again.changed, false)
  assert.equal(written.length, 2)
  assert.match(logs[1], /No change\.$/)
  // One of the two missing, or not of the other's build: both are written again.
  for (const stale of [{ [HOOKS_CATALOG_FILE]: files[HOOKS_CATALOG_FILE] }, { ...files, [INTAKES_CATALOG_FILE]: files[INTAKES_CATALOG_FILE].replace('Demo events.', 'x') }]) {
    written.length = 0
    assert.equal((await run(stale)).changed, true)
    assert.deepEqual(written.map(([path]) => path), [HOOKS_CATALOG_FILE, INTAKES_CATALOG_FILE])
  }
  assert.deepEqual(outputs, [true, false, true, true])
})

test('main tells the Actions step whether to commit', async () => {
  const outputPath = join(await mkdtemp(join(tmpdir(), 'hooks-catalog-')), 'github-output')
  process.env.GITHUB_OUTPUT = outputPath
  try {
    await main({ fetchers: searching([], fetchersFor('acme/hooks', [])), readPrevious: async () => '', write: async () => {}, log: () => {} })
    assert.equal(await readFile(outputPath, 'utf8'), 'changed=true\n')
  } finally {
    delete process.env.GITHUB_OUTPUT
  }
  const { changed } = await main({ fetchers: searching([], fetchersFor('acme/hooks', [])), readPrevious: async () => '', write: async () => {}, log: () => {} })
  assert.equal(changed, true)
})

/** Runs the file as the program it becomes on the runner, with no network. */
function runCli(cwd, env = {}) {
  return new Promise((resolve) => {
    const child = spawn(
      execPath,
      ['--import', fileURLToPath(new URL('./fixtures/offline-github.mjs', import.meta.url)), fileURLToPath(new URL('../scripts/build-hooks-catalog.mjs', import.meta.url))],
      { cwd, env: { ...process.env, GITHUB_OUTPUT: '', ...env } },
    )
    let out = ''
    child.stdout.on('data', (chunk) => (out += chunk))
    child.stderr.on('data', (chunk) => (out += chunk))
    child.on('close', (code) => resolve({ code, out }))
  })
}

test('run as a program, it writes both catalogs, and fails loudly offline', async () => {
  const cwd = await mkdtemp(join(tmpdir(), 'hooks-catalog-cli-'))
  const { code, out } = await runCli(cwd)
  assert.equal(code, 0, out)
  const catalog = JSON.parse(await readFile(join(cwd, HOOKS_CATALOG_FILE), 'utf8'))
  assert.deepEqual(catalog.repositories, [])
  assert.deepEqual(JSON.parse(await readFile(join(cwd, INTAKES_CATALOG_FILE), 'utf8')), toIntakesCatalog(catalog))
  const failed = await runCli(cwd, { OFFLINE_GITHUB_FAIL: '1' })
  assert.equal(failed.code, 1)
  assert.match(failed.out, /fetch failed/)
})

test('main warns when the search was cut short', async () => {
  const full = async (url) => (url.startsWith('https://api.github.com/search/') ? { total_count: 1001, items: [] } : null)
  const logs = []
  const { catalog } = await main({
    fetchers: { fetchJson: full, fetchText: full, fetchBytes: full },
    log: (line) => logs.push(line),
    readPrevious: async () => '',
    write: async () => {},
    setOutput: async () => {},
  })
  assert.equal(catalog.truncated, true)
  assert.equal(logs[0], 'Warning: the search found more repositories than GitHub returns; the intakes catalog is incomplete.')
})

test('a setup breaking a rule is left off the row with a warning, and the hook is still listed', async () => {
  const path = 'hooks/demo/hook.json'
  // A newer setup the rules here do not know yet, on main and at the tag.
  const newer = JSON.stringify(hookDoc({ setup: { vendor: 'Demo', docs: 'https://demo.example', steps: [{ text: 'Do it.', link: 'x' }] } }))
  const fetchers = fetchersFor('acme/hooks', ['demo'], { [raw('acme/hooks', path)]: newer, [atTag('acme/hooks', 'demo-v1.0.0', path)]: newer })
  const read = await readHook(repoOf(), path, fetchers)
  assert.equal(read.ok, true)
  assert.equal('setup' in read.hook, false)
  assert.deepEqual(read.warnings, ['hooks/demo/hook.json: setup: step 1: holds no "link"; listed without it.'])
})

test('a handshake goes on the row as the tagged hook.json has it, and a broken one leaves the hook out', async () => {
  const path = 'hooks/demo/hook.json'
  const handshake = { when: { pointer: '/type', equals: 'webhook.verification' }, respond: { status: 200, json: { challenge: '/data/challenge' } } }
  const at = (doc) => fetchersFor('acme/hooks', ['demo'], { [raw('acme/hooks', path)]: JSON.stringify(hookDoc()), [atTag('acme/hooks', 'demo-v1.0.0', path)]: JSON.stringify(doc) })
  const read = await readHook(repoOf(), path, at(hookDoc({ handshake })))
  assert.equal(read.ok, true)
  assert.deepEqual(read.hook.handshake, handshake)
  const broken = await readHook(repoOf(), path, at(hookDoc({ handshake: { ...handshake, respond: { status: 302, text: '/challenge' } } })))
  assert.deepEqual(broken, { ok: false, reason: 'At demo-v1.0.0: hooks/demo/hook.json: handshake: status 302 is not a success status, 200 to 299.' })
})

test('an intake is listed whichever layout its release tag has, with the path that is there', async () => {
  const fullName = 'acme/hooks'
  const mixed = { ...NEW, file: 'hook.json' }
  for (const head of [OLD, NEW, mixed]) {
    for (const tagged of [OLD, NEW, mixed, { ...OLD, file: 'intake.json' }]) {
      const label = `${at(head, 'x')} -> ${at(tagged, 'x')}`
      const entry = await toHookEntry(repoOf(fullName), fetchersFor(fullName, ['alpha', 'beta'], {}, { head, tagged }))
      assert.equal(entry.ok, true, `${label}: ${entry.reason}`)
      assert.deepEqual(entry.warnings, [], label)
      // A host reads `file` at the tag, and the icon next to it.
      assert.deepEqual(entry.hooks.map((hook) => hook.file), ['alpha', 'beta'].map((name) => at(tagged, name)), label)
      assert.equal(entry.hooks[0].icon, atTag(fullName, 'alpha-v1.0.0', `${tagged.dir}/alpha/icon.svg`), label)
    }
  }
})

test('after the move, released intakes stay listed beside ones released since', async () => {
  const fullName = 'acme/hooks'
  const old = fetchersFor(fullName, ['alpha'], {}, { head: NEW, tagged: OLD })
  const both = fetchersFor(fullName, ['beta'], Object.fromEntries(old.urls), { head: NEW })
  both.urls.set(raw(fullName, NEW.index), indexOf(NEW, [at(NEW, 'alpha'), at(NEW, 'beta')]))
  const entry = await toHookEntry(repoOf(fullName), both)
  assert.deepEqual(entry.hooks.map((hook) => hook.file), ['hooks/alpha/hook.json', 'intakes/beta/intake.json'])

  // The checks at the tag hold in the other layout too, and name the file read.
  const tag = 'alpha-v1.0.0'
  const reason = async (extra) => (await readHook(repoOf(fullName), at(NEW, 'alpha'), fetchersFor(fullName, ['alpha'], extra, { head: NEW, tagged: OLD }))).reason
  assert.equal(await reason({ [atTag(fullName, tag, at(OLD, 'alpha'))]: JSON.stringify(hookDoc({ name: 'other' })) }), 'hooks/alpha/hook.json at alpha-v1.0.0 is "other" 1.0.0, not "alpha" 1.0.0.')
  assert.equal(await reason({ [atTag(fullName, tag, 'hooks/alpha/icon.svg')]: null }), 'hooks/alpha/hook.json: its icon hooks/alpha/icon.svg is not in alpha-v1.0.0.')
  assert.equal(await reason({ [atTag(fullName, tag, at(OLD, 'alpha'))]: null }), 'At alpha-v1.0.0: No intakes/alpha/intake.json in this repository.')
  // With both at the tag, the path the index lists is read.
  const two = await readHook(repoOf(fullName), at(NEW, 'alpha'), fetchersFor(fullName, ['alpha'], { [atTag(fullName, tag, at(OLD, 'alpha'))]: '{' }, { head: NEW }))
  assert.equal(two.hook.file, 'intakes/alpha/intake.json')
})

test('a read that fails after the move keeps the row the last catalog had in the old layout, and the reverse', async () => {
  const fullName = 'acme/hooks'
  for (const [head, tagged] of [[NEW, OLD], [OLD, NEW]]) {
    const { hooks } = await toHookEntry(repoOf(fullName), fetchersFor(fullName, ['alpha'], {}, { head: tagged }))
    const flaky = fetchersFor(fullName, ['alpha'], { [tagUrl(fullName, 'alpha-v1.0.0')]: new Error('502 Bad Gateway') }, { head, tagged })
    const entry = await toHookEntry(repoOf(fullName), flaky, { previous: { hooks } })
    assert.deepEqual(entry.hooks, hooks)
    assert.deepEqual(entry.warnings, [`${at(head, 'alpha')} could not be read: 502 Bad Gateway; listed as the last catalog had it.`])
  }
  // A path that fails at the tag is not taken as missing: the other layout is not tried.
  const down = fetchersFor(fullName, ['alpha'], { [atTag(fullName, 'alpha-v1.0.0', at(NEW, 'alpha'))]: new Error('timeout') }, { head: NEW, tagged: OLD })
  assert.equal((await toHookEntry(repoOf(fullName), down)).reason, 'intakes/alpha/intake.json could not be read: timeout')
})

test('with both indexes the new one is read, even when it is broken or cannot be read', async () => {
  const fullName = 'acme/hooks'
  const withNew = (value) => fetchersFor(fullName, ['alpha', 'beta'], { [raw(fullName, NEW.index)]: value })
  const entry = await toHookEntry(repoOf(fullName), withNew(indexOf(NEW, [at(OLD, 'beta')])))
  assert.deepEqual(entry.hooks.map((hook) => hook.name), ['beta'])
  assert.match((await toHookEntry(repoOf(fullName), withNew('{'))).reason, /^mesher-intakes\.json is not valid JSON: /)
  assert.equal((await toHookEntry(repoOf(fullName), withNew(new Error('timeout')))).reason, 'mesher-intakes.json could not be read: timeout')
})

test('repositories with either topic are found, one with both once, and the second topic earns no score', async () => {
  const both = [HOOK_TOPIC, INTAKE_TOPIC]
  const items = [item('acme/old'), item('acme/new', 'Apache-2.0', [INTAKE_TOPIC]), item('acme/both', 'Apache-2.0', both)]
  const urls = Object.fromEntries(['acme/old', 'acme/new', 'acme/both'].flatMap((name) => [...fetchersFor(name, ['demo']).urls]))
  const catalog = await buildHooksCatalog({ ...searching(items, fetchersFor('acme/old', ['demo'], urls)), now: () => NOW })
  assert.equal(catalog.counts.found, 3)
  assert.deepEqual(catalog.repositories.map((row) => row.full_name).sort(), ['acme/both', 'acme/new', 'acme/old'])
  assert.deepEqual(catalog.repositories.find((row) => row.full_name === 'acme/both').topics, both)
  assert.equal(new Set(catalog.repositories.map((row) => row.score)).size, 1)
})

/** The two names of the renamed repository. */
const [OLD_NAME, NEW_NAME] = ['meshersh/mesher-hooks', 'meshersh/mesher-intakes']

/** Every value that differs between two JSON values: `[path, in a, in b]`. */
function differences(a, b, path = '') {
  if (a === null || b === null || typeof a !== 'object' || typeof b !== 'object') return Object.is(a, b) ? [] : [[path, a, b]]
  // The keys in order: the files must have the same shape too.
  if (JSON.stringify(Object.keys(a)) !== JSON.stringify(Object.keys(b))) return [[path, Object.keys(a), Object.keys(b)]]
  return Object.keys(a).flatMap((key) => differences(a[key], b[key], `${path}/${key}`))
}

/** What the two files list, compared: the header and the key `hooks` are each file's own. */
function listedDifferently(hooks, intakes) {
  const rows = hooks.repositories.map(({ hooks: listed, ...row }) => ({ ...row, intakes: listed }))
  return differences({ repositories: rows, excluded: hooks.excluded }, { repositories: intakes.repositories, excluded: intakes.excluded })
}

/** One build over repositories that share an intake name, one of them `renamed`, listed or (GPL) excluded. */
async function builtWith(renamed, license) {
  const names = ['acme/one', 'acme/two', renamed]
  const urls = Object.fromEntries(names.flatMap((name) => [...fetchersFor(name, ['demo', 'gone'], { [tagUrl(name, 'gone-v1.0.0')]: null }).urls]))
  const items = [item('acme/one'), item('acme/two'), item(renamed, license), item('acme/gpl', 'GPL-3.0')]
  return buildHooksCatalog({ ...searching(items, fetchersFor('acme/one', ['demo'], urls)), now: () => NOW })
}

test('intakes-catalog.json lists what hooks-catalog.json does, under the new names, and hooks-catalog.json keeps its shape', async () => {
  const built = await builtWith(OLD_NAME)
  const [hooks, intakes] = [toHooksCatalog(built), toIntakesCatalog(built)]
  const keys = ['$comment', 'schemaVersion', 'generatedAt', 'topic', 'acceptedLicenses', 'weights', 'truncated', 'counts', 'repositories', 'excluded']
  assert.deepEqual(Object.keys(hooks), keys)
  assert.deepEqual(Object.keys(intakes), keys)
  assert.equal(hooks.$comment, 'Generated by scripts/build-hooks-catalog.mjs every day at 00:00 UTC; do not edit.')
  assert.equal(hooks.schemaVersion, 1)
  assert.equal(hooks.topic, 'mesher-hook')
  assert.match(intakes.$comment, /^The intakes catalog, /)
  assert.equal(intakes.topic, 'mesher-intake')
  assert.deepEqual(Object.keys(hooks.counts), ['found', 'listed', 'hooks', 'excluded', 'warned'])
  assert.deepEqual(intakes.counts, { found: 4, listed: 3, intakes: 3, excluded: 1, warned: 3 })
  for (const row of hooks.repositories) assert.deepEqual([Object.keys(row).at(-1), row.hooks.length], ['hooks', 1])

  // Before the rename the two list the very same, and the build is hooks-catalog.json as it is.
  assert.deepEqual(listedDifferently(hooks, intakes), [])
  assert.equal(JSON.stringify(hooks), JSON.stringify(built))
})

test('after the rename the two files differ in the name of the renamed repository, and in nothing else', async () => {
  const listed = await builtWith(NEW_NAME)
  const [hooks, intakes] = [toHooksCatalog(listed), toIntakesCatalog(listed)]
  assert.deepEqual(hooks.repositories.map((row) => row.full_name), ['acme/one', 'acme/two', OLD_NAME])
  assert.deepEqual(intakes.repositories.map((row) => row.full_name), ['acme/one', 'acme/two', NEW_NAME])
  // The rows it shares an intake name with name it as its own row does.
  assert.deepEqual(listedDifferently(hooks, intakes), [
    ['/repositories/0/nameConflicts/0/with/1', OLD_NAME, NEW_NAME],
    ['/repositories/1/nameConflicts/0/with/1', OLD_NAME, NEW_NAME],
    ['/repositories/2/full_name', OLD_NAME, NEW_NAME],
  ])
  // Its URLs are GitHub's in both.
  assert.equal(hooks.repositories[2].html_url, `https://github.com/${NEW_NAME}`)
  assert.equal(hooks.repositories[2].hooks[0].icon, atTag(NEW_NAME, 'demo-v1.0.0', 'hooks/demo/icon.svg'))

  const excluded = await builtWith(NEW_NAME, 'GPL-3.0')
  assert.deepEqual(listedDifferently(toHooksCatalog(excluded), toIntakesCatalog(excluded)), [['/excluded/0/full_name', OLD_NAME, NEW_NAME]])
})

test('only a renamed repository gets another name in hooks-catalog.json: every other one is as GitHub reports it', async () => {
  for (const name of ['Acme/Mesher-Intakes', 'meshersh/mesher-intakes-2', 'acme/mesher-hooks']) {
    const built = await builtWith(name)
    assert.deepEqual(toHooksCatalog(built), built)
    assert.ok(built.repositories.some((row) => row.full_name === name))
  }
})

test('over the rename, main keeps rows whose reads fail and finds intakes under both names, in both files', async () => {
  let files = {}
  const run = async (name, extra = {}) => {
    const { changed } = await main({
      fetchers: searching([item(name)], fetchersFor(name, ['alpha', 'gamma'], extra)),
      log: () => {},
      readPrevious: async (path) => files[path],
      write: async (path, contents) => (files = { ...files, [path]: contents }),
      setOutput: async () => {},
    })
    const [hooks, intakes] = [HOOKS_CATALOG_FILE, INTAKES_CATALOG_FILE].map((path) => JSON.parse(files[path]))
    assert.equal(hooks.repositories[0].full_name, OLD_NAME)
    assert.equal(intakes.repositories[0].full_name, name)
    assert.deepEqual(intakes.repositories[0].intakes, hooks.repositories[0].hooks)
    // A workflow's trigger is resolved in either file, by either name.
    for (const index of [hookIndex(hooks), hookIndex(intakes)]) {
      for (const either of [OLD_NAME, NEW_NAME]) assert.deepEqual([...index.get(either).keys()], ['alpha', 'gamma'])
    }
    return { changed, row: hooks.repositories[0] }
  }
  const icons = ({ row }) => row.hooks.map((hook) => hook.icon.split('/').slice(3, 5).join('/'))

  assert.deepEqual(icons(await run(OLD_NAME)), [OLD_NAME, OLD_NAME])
  // The first build after the rename cannot read one intake, the next not even the index.
  const one = await run(NEW_NAME, { [tagUrl(NEW_NAME, 'gamma-v1.0.0')]: new Error('502 Bad Gateway') })
  assert.deepEqual(one.row.warnings, ['hooks/gamma/hook.json could not be read: 502 Bad Gateway; listed as the last catalog had it.'])
  assert.deepEqual(icons(one), [NEW_NAME, OLD_NAME])
  const none = await run(NEW_NAME, { [raw(NEW_NAME, OLD.index)]: new Error('503 Service Unavailable') })
  assert.deepEqual(none.row.hooks, one.row.hooks)
  // Then all is read again, and a build that finds the same writes nothing.
  const all = await run(NEW_NAME)
  assert.deepEqual([all.changed, all.row.warnings, icons(all)], [true, [], [NEW_NAME, NEW_NAME]])
  assert.equal((await run(NEW_NAME)).changed, false)
})

test('the Update catalog workflow commits every catalog, and runs on a change to what builds them', async () => {
  const workflow = await readFile(new URL('../.github/workflows/update-catalog.yml', import.meta.url), 'utf8')
  const added = /^ +git add (.*)$/m.exec(workflow)[1].split(' ')
  assert.deepEqual(added, ['catalog.json', 'catalog-excluded.json', HOOKS_CATALOG_FILE, INTAKES_CATALOG_FILE, 'workflows-catalog.json'])
  for (const script of ['build-hooks-catalog', 'hook-rules', 'repo-names']) {
    assert.ok(workflow.includes(`- "scripts/${script}.mjs"`), script)
    assert.ok(workflow.includes(`test/${script}.test.mjs`), script)
  }
})
