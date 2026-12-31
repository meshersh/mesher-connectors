// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/build-workflows-catalog.mjs: what makes a workflow
 * listable (its release, its package and manifest at the tag, its files, the
 * catalogs it resolves against), what leaves it or its repository out, the
 * ranking, and the file written. GitHub is a map of URLs: no test touches
 * the network.
 */

import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { execPath } from 'node:process'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

import { buildQuery, matchingTagsUrl, releaseByTagUrl, searchUrl } from '../scripts/build-catalog.mjs'
import {
  WORKFLOWS_CATALOG_FILE,
  WORKFLOW_TOPIC,
  buildWorkflowsCatalog,
  connectorIndex,
  exclusion,
  hookIndex,
  main,
  rankWorkflows,
  readWorkflow,
  resolve,
  toWorkflowEntries,
  workflowCompleteness,
} from '../scripts/build-workflows-catalog.mjs'
import { describeViolation, parseWorkflowFile } from '../scripts/workflow-rules.mjs'
import { SVG, connectorCatalog, hooksCatalog, manifestDoc, packageDoc, specDoc } from './fixtures/workflows.mjs'

const NOW = Date.parse('2026-12-18T00:00:00Z')
const REPO = 'acme/workflows'
const PATH = 'workflows/pr-ci-loop/workflow.json'
const DIR = 'workflows/pr-ci-loop'
const TAG = 'pr-ci-loop-v0.1.0'

const repoOf = (fullName = REPO, overrides = {}) => ({
  fullName,
  owner: fullName.split('/')[0],
  name: fullName.split('/')[1],
  description: 'Workflows.',
  license: 'Apache-2.0',
  topics: [WORKFLOW_TOPIC],
  stars: 5,
  archived: false,
  pushedAt: '2026-12-10T00:00:00Z',
  defaultBranch: 'main',
  url: `https://github.com/${fullName}`,
  ...overrides,
})

const raw = (fullName, path) => `https://raw.githubusercontent.com/${fullName}/main/${path}`
const atTag = (fullName, tag, path) => `https://raw.githubusercontent.com/${fullName}/refs/tags/${tag}/${path}`
const catalogs = () => ({ connectors: connectorIndex(connectorCatalog()), hooks: hookIndex(hooksCatalog()) })

/**
 * GitHub as a map of URLs: one repository holding the package at PATH,
 * released as TAG, with `extra` URLs overriding (null for a 404, an Error
 * to throw).
 */
function fetchersFor(fullName = REPO, extra = {}) {
  const urls = new Map()
  const at = (path) => atTag(fullName, TAG, path)
  urls.set(raw(fullName, 'mesher-workflows.json'), JSON.stringify({ manifestVersion: 1, workflows: [{ package: PATH }] }))
  urls.set(raw(fullName, PATH), JSON.stringify(packageDoc()))
  urls.set(matchingTagsUrl(fullName, 'pr-ci-loop-v'), [{ ref: `refs/tags/${TAG}` }, { ref: 'refs/tags/pr-ci-loop-v0.0.9' }])
  urls.set(releaseByTagUrl(fullName, TAG), {
    tag_name: TAG,
    published_at: '2026-12-12T00:00:00Z',
    assets: [{ name: 'pr-ci-loop.wasm', size: 10, digest: 'sha256:ab' }, { name: 'pr-ci-loop.wasm.sha256', size: 80 }],
  })
  urls.set(at(PATH), JSON.stringify(packageDoc()))
  urls.set(at(`${DIR}/manifest.json`), JSON.stringify(manifestDoc()))
  urls.set(at(`${DIR}/README.md`), Buffer.from('# PR CI loop\n'))
  urls.set(at(`${DIR}/icon.svg`), Buffer.from(SVG))
  urls.set(at(`${DIR}/examples/ci-failed.json`), JSON.stringify({ repo: 'acme/api' }))
  for (const [url, value] of Object.entries(extra)) urls.set(url, value)
  const get = async (url) => {
    const value = urls.has(url) ? urls.get(url) : null
    if (value instanceof Error) throw value
    return value
  }
  return { fetchJson: get, fetchText: get, fetchBytes: get, urls }
}

const at = (path) => atTag(REPO, TAG, path)
const read = (extra) => readWorkflow(repoOf(), PATH, fetchersFor(REPO, extra), catalogs())

test('a released workflow is listed as its package and manifest at the tag, resolved against the catalogs', async () => {
  const result = await read()
  assert.deepEqual(result.warnings, [])
  const { workflow } = result
  assert.equal(workflow.name, 'pr-ci-loop')
  assert.equal(workflow.version, '0.1.0')
  assert.equal(workflow.tag, TAG)
  assert.equal(workflow.icon, at(`${DIR}/icon.svg`))
  assert.equal(workflow.readme, at(`${DIR}/README.md`))
  assert.equal(workflow.settings, true)
  assert.deepEqual(workflow.connectors, [
    { name: 'github-actions', repo: 'meshersh/mesher-connectors', why: 'Reads the logs of the failed jobs', kind: 'remote' },
    { name: 'agentrq', repo: 'agentrq/agentrq', why: 'Follows up on the task', kind: 'remote' },
    {
      choice: 'llm',
      setting: '/llm/provider',
      why: 'Explains the failure',
      options: [
        { name: 'anthropic', repo: 'meshersh/mesher-connectors', kind: 'component' },
        { name: 'openai', repo: 'meshersh/mesher-connectors', kind: 'component' },
      ],
    },
  ])
  assert.deepEqual(workflow.triggers, [{ hook: 'github', repo: 'meshersh/mesher-hooks', events: ['ci.failed'] }])
  assert.deepEqual(workflow.release, {
    tag: TAG,
    publishedAt: '2026-12-12T00:00:00Z',
    asset: { name: 'pr-ci-loop.wasm', size: 10, digest: 'sha256:ab' },
    checksum: 'pr-ci-loop.wasm.sha256',
  })
})

test('the row is read at the release tag, not the default branch', async () => {
  const moved = JSON.stringify(packageDoc({ title: 'Renamed on main' }))
  const result = await read({ [raw(REPO, PATH)]: moved })
  assert.equal(result.workflow.title, 'CI failure → back to the agent')
})

test('a release with no digest, or marked as a pre-release, is listed with a warning', async () => {
  const release = { tag_name: TAG, prerelease: true, assets: [{ name: 'pr-ci-loop.wasm' }, { name: 'pr-ci-loop.wasm.sha256' }] }
  const result = await read({ [releaseByTagUrl(REPO, TAG)]: release })
  assert.deepEqual(result.warnings, [
    `GitHub publishes no digest for "pr-ci-loop.wasm" of release "${TAG}"; an import checks it against "pr-ci-loop.wasm.sha256" alone.`,
    `Release "${TAG}", which "pr-ci-loop" installs from, is marked as a pre-release.`,
  ])
  assert.deepEqual(result.workflow.release, { tag: TAG, publishedAt: '', asset: { name: 'pr-ci-loop.wasm', size: 0, digest: '' }, checksum: 'pr-ci-loop.wasm.sha256' })
})

test('what a schema keyword or the manifest only warns about is passed on', async () => {
  const loose = manifestDoc({ extra: 1 }, specDoc({ input: { type: 'object', dependentRequired: {} }, settings: { type: 'object' } }))
  const result = await read({ [at(`${DIR}/manifest.json`)]: JSON.stringify(loose) })
  assert.deepEqual(result.warnings, [
    `${DIR}/manifest.json has a key the server does not know: "extra". Today's server refuses a manifest with an unknown key.`,
    `${PATH}: the choice "llm" is kept at /llm/provider, which "workflow.settings" does not declare.`,
    `${PATH}: schedules/0 "input" was checked without dependentRequired, which the catalog does not check.`,
    `${DIR}/examples/ci-failed.json was checked without dependentRequired, which the catalog does not check.`,
  ])
})

test('a workflow with no input schema takes any example input', async () => {
  const result = await read({ [at(`${DIR}/manifest.json`)]: JSON.stringify(manifestDoc({}, specDoc({ input: undefined }))), [at(`${DIR}/examples/ci-failed.json`)]: '[1]' })
  assert.equal(result.ok, true)
})

test('every way a workflow cannot be installed or imported keeps it out, with the rules it breaks', async () => {
  const why = async (extra) => {
    const result = await read(extra)
    assert.equal(result.ok, false)
    return exclusion(PATH, result)
  }
  const manifest = (overrides, spec) => ({ [at(`${DIR}/manifest.json`)]: JSON.stringify(manifestDoc(overrides, spec)) })
  const example = `${DIR}/examples/ci-failed.json`
  const cases = [
    [{ [raw(REPO, PATH)]: '{' }, ['package-shape'], new RegExp(`^${PATH}: ${PATH} is not JSON: .* \\[package-shape\\]$`)],
    [{ [raw(REPO, PATH)]: JSON.stringify(packageDoc({ title: '' })) }, ['package-text'], `${PATH}: /title: must have at least 1 characters [package-text]`],
    [{ [matchingTagsUrl(REPO, 'pr-ci-loop-v')]: [] }, ['catalog-release'], `${PATH}: "pr-ci-loop" has no pr-ci-loop-v<version> tag that is not a pre-release, so there is no component to install [catalog-release]`],
    [{ [releaseByTagUrl(REPO, TAG)]: null }, ['catalog-release'], `${PATH}: the tag ${TAG} has no release, so there is no component to install [catalog-release]`],
    [{ [releaseByTagUrl(REPO, TAG)]: {} }, ['catalog-release'], `${PATH}: release "${TAG}" has no "pr-ci-loop.wasm" asset [catalog-release]`],
    [{ [releaseByTagUrl(REPO, TAG)]: { assets: [{ name: 'pr-ci-loop.wasm' }] } }, ['catalog-release'], `${PATH}: release "${TAG}" has no "pr-ci-loop.wasm.sha256" asset, which an import checks "pr-ci-loop.wasm" against [catalog-release]`],
    [{ [at(PATH)]: null }, ['package-file'], `${PATH} at ${TAG}: there is no ${PATH} [package-file]`],
    [{ [at(PATH)]: JSON.stringify(packageDoc({ name: 'other' })) }, ['catalog-release'], `${PATH} at ${TAG}: the package is "other" at ${TAG}, a tag of "pr-ci-loop" [catalog-release]`],
    [{ [at(`${DIR}/manifest.json`)]: null }, ['package-file'], `${PATH} at ${TAG}: /manifest: there is no file ${DIR}/manifest.json [package-file]`],
    [{ [at(`${DIR}/manifest.json`)]: '{' }, ['package-manifest'], new RegExp(`^${PATH} at ${TAG}: /manifest: ${DIR}/manifest\\.json is not valid JSON: .* \\[package-manifest\\]$`)],
    [manifest({ workflow: undefined }), ['package-manifest'], `${PATH} at ${TAG}: /manifest: ${DIR}/manifest.json is not a workflow's: it has no workflow block [package-manifest]`],
    [
      manifest({ tools: [{}] }, specDoc({ steps: [{ name: 'read_logs' }, { name: 'explain' }] })),
      ['package-manifest'],
      `${PATH} at ${TAG}: /manifest: ${DIR}/manifest.json: /tools: a workflow has no tools of its own (the host adds startRun, getRun, listRuns, cancelRun and sendEvent) [workflow-shape] [package-manifest]; ` +
        `/manifest: ${DIR}/manifest.json: /workflow/steps/1: explain can never run: no path leads to it from the start [workflow-graph] [package-manifest]`,
    ],
    [manifest({ name: 'other' }), ['package-name'], `${PATH} at ${TAG}: /name: "pr-ci-loop" is not the manifest's name, "other" [package-name]`],
    [manifest({ version: '0.2.0' }), ['catalog-release'], `${PATH} at ${TAG}: ${DIR}/manifest.json at ${TAG} is version 0.2.0: a release is tagged pr-ci-loop-v<manifest version> [catalog-release]`],
    [manifest({}, specDoc({ uses: ['gmail'] })), ['package-uses'], `${PATH} at ${TAG}: /connectors: the manifest's workflow.uses/0 is gmail, which is neither listed here (directly or as an option) nor built in (cron, workflows, time, math, hash, strings, slices, manage) [package-uses]`],
    [{ [at(`${DIR}/README.md`)]: null }, ['package-file'], `${PATH} at ${TAG}: /readme: there is no file ${DIR}/README.md [package-file]`],
    [{ [at(`${DIR}/README.md`)]: Buffer.alloc(64 * 1024 + 1, 'x') }, ['package-readme'], `${PATH} at ${TAG}: /readme: ${DIR}/README.md has 65537 bytes, over the limit of 65536 [package-readme]`],
    [{ [at(`${DIR}/README.md`)]: Buffer.from([0xff, 0xfe]) }, ['package-readme'], `${PATH} at ${TAG}: /readme: ${DIR}/README.md is not UTF-8 text [package-readme]`],
    [{ [at(`${DIR}/icon.svg`)]: null }, ['package-file'], `${PATH} at ${TAG}: /icon: there is no file ${DIR}/icon.svg [package-file]`],
    [{ [at(`${DIR}/icon.svg`)]: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg"><script/></svg>') }, ['package-icon'], `${PATH} at ${TAG}: /icon: ${DIR}/icon.svg: not a safe icon: an SVG icon may not use <script> [package-icon]`],
    [{ [at(example)]: null }, ['package-file'], `${PATH} at ${TAG}: /examples/0/input: there is no file ${example} [package-file]`],
    [{ [at(example)]: ' '.repeat(256 * 1024 + 1) }, ['package-example-input'], `${PATH} at ${TAG}: /examples/0/input: ${example} has 262145 bytes, over the limit of 262144 [package-example-input]`],
    [{ [at(example)]: '{' }, ['package-example-input'], new RegExp(`^${PATH} at ${TAG}: /examples/0/input: ${example} is not JSON: .* \\[package-example-input\\]$`)],
    [{ [at(example)]: '{}' }, ['package-example-input'], `${PATH} at ${TAG}: /examples/0/input: ${example}: /: "repo" is required [package-example-input]`],
  ]
  for (const [extra, rules, reason] of cases) {
    const got = await why(extra)
    assert.deepEqual(got.rules, rules, got.reason)
    if (reason instanceof RegExp) assert.match(got.reason, reason)
    else assert.equal(got.reason, reason)
  }
  const png = JSON.stringify(packageDoc({ icon: 'icon.png' }))
  assert.equal(
    (await why({ [raw(REPO, PATH)]: png, [at(PATH)]: png, [at(`${DIR}/icon.png`)]: Buffer.from('GIF') })).reason,
    `${PATH} at ${TAG}: /icon: ${DIR}/icon.png: not a safe icon: not a PNG: its signature is wrong [package-icon]`,
  )
})

test('once its manifest is read, every rule a workflow breaks is said at once', async () => {
  const result = await read({
    [at(`${DIR}/manifest.json`)]: JSON.stringify(manifestDoc({}, specDoc({ uses: ['gmail'] }))),
    [at(`${DIR}/README.md`)]: null,
    [at(`${DIR}/icon.svg`)]: null,
    [at(`${DIR}/examples/ci-failed.json`)]: '{}',
    [at(PATH)]: JSON.stringify(packageDoc({ connectors: [...packageDoc().connectors, { name: 'gmail', repo: 'meshersh/mesher-connectors', why: 'x' }], settingsExample: { llm: {} } })),
  })
  assert.deepEqual(exclusion(PATH, result).rules, ['package-settings-example', 'package-file', 'package-example-input', 'package-unknown-connector'])
})

test('connectors and triggers resolve against the catalogs, from any repository', () => {
  const workflow = (overrides) => parseWorkflowFile(JSON.stringify(packageDoc(overrides)), { path: PATH }).workflow
  const ok = resolve(workflow({ connectors: [{ name: 'agentrq', repo: 'AgentRQ/AgentRQ', why: 'x', optional: true }] }), catalogs())
  assert.deepEqual(ok.connectors, [{ name: 'agentrq', repo: 'AgentRQ/AgentRQ', kind: 'remote', why: 'x', optional: true }])
  assert.deepEqual(ok.violations, [])
  const broken = (overrides) => resolve(workflow(overrides), catalogs()).violations.map(describeViolation)
  assert.deepEqual(broken({ connectors: [{ name: 'gmail', repo: 'meshersh/mesher-connectors', why: 'x' }, { name: 'agentrq', repo: 'someone/else', why: 'x' }] }), [
    '/connectors/0: meshersh/mesher-connectors publishes no connector gmail that catalog.json lists [package-unknown-connector]',
    '/connectors/1: someone/else publishes no connector agentrq that catalog.json lists [package-unknown-connector]',
  ])
  // Optional or not, and every option of a choice: an import could not set it up.
  assert.deepEqual(broken({ connectors: [{ name: 'gmail', repo: 'meshersh/mesher-connectors', why: 'x', optional: true }] }), [
    '/connectors/0: meshersh/mesher-connectors publishes no connector gmail that catalog.json lists [package-unknown-connector]',
  ])
  const options = [{ name: 'anthropic', repo: 'meshersh/mesher-connectors' }, { name: 'mistral', repo: 'meshersh/mesher-connectors' }]
  assert.deepEqual(broken({ connectors: [{ choice: 'llm', setting: '/llm/provider', why: 'x', options }] }), [
    '/connectors/0/options/1: meshersh/mesher-connectors publishes no connector mistral that catalog.json lists [package-unknown-connector]',
  ])
  assert.deepEqual(
    broken({
      triggers: [
        { hook: 'agentrq', repo: 'meshersh/mesher-hooks', events: ['task.completed'] },
        { hook: 'circleci', repo: 'meshersh/mesher-hooks', events: ['workflow.failed'], optional: true },
        { hook: 'github', repo: 'meshersh/mesher-hooks', events: ['ci.failed', 'ci.broke', 'x.y'] },
      ],
    }),
    [
      '/triggers/0: meshersh/mesher-hooks publishes no intake agentrq that hooks-catalog.json lists [package-unknown-hook]',
      '/triggers/1: meshersh/mesher-hooks publishes no intake circleci that hooks-catalog.json lists [package-unknown-hook]',
      '/triggers/2/events/1: the intake github declares no event ci.broke [package-hook-event]',
      '/triggers/2/events/2: the intake github declares no event x.y [package-hook-event]',
    ],
  )
  const optional = [{ hook: 'buildkite', repo: 'Meshersh/Mesher-Hooks', events: ['build.failed'], optional: true }]
  assert.deepEqual(resolve(workflow({ triggers: optional }), catalogs()).triggers, optional)
})

test('the catalogs are indexed by repository, whatever they hold', () => {
  assert.deepEqual(connectorIndex(null), new Map())
  assert.deepEqual(connectorIndex({ repositories: [{ full_name: 'A/B', remote: {} }, { full_name: 'c/d' }] }), new Map([['a/b', new Map()], ['c/d', new Map()]]))
  assert.deepEqual(hookIndex({ repositories: [{ full_name: 'a/b', hooks: [{ name: 'h' }] }, { full_name: 'c/d' }] }), new Map([['a/b', new Map([['h', new Set()]])], ['c/d', new Map()]]))
  assert.deepEqual(hookIndex({}), new Map())
  // intakes-catalog.json reads the same.
  const renamed = { repositories: hooksCatalog().repositories.map(({ hooks, ...row }) => ({ ...row, intakes: hooks })) }
  assert.deepEqual(hookIndex(renamed), hookIndex(hooksCatalog()))
})

test('a trigger that names its intake in `intake` is listed with `hook`, which released servers read', async () => {
  const build = (trigger) => {
    const source = JSON.stringify(packageDoc({ triggers: [{ ...trigger, repo: 'meshersh/mesher-hooks', events: ['ci.failed'] }] }))
    return buildWorkflowsCatalog({ ...searching([item(REPO)], { [raw(REPO, PATH)]: source, [atTag(REPO, TAG, PATH)]: source }), catalog: connectorCatalog(), hooksCatalog: hooksCatalog(), now: () => NOW })
  }
  const [renamed, old] = [await build({ intake: 'github' }), await build({ hook: 'github' })]
  assert.deepEqual(renamed.workflows[0].triggers, [{ hook: 'github', repo: 'meshersh/mesher-hooks', events: ['ci.failed'] }])
  assert.deepEqual(renamed, old)
  const both = await build({ intake: 'github', hook: 'github' })
  assert.deepEqual(both.workflows, [])
  assert.deepEqual(both.excluded[0].rules, ['package-shape'])
})

test('a trigger names a renamed hooks repository by either name, and an unrelated one is still refused', async () => {
  const listedAs = (full_name) => ({ repositories: [{ ...hooksCatalog().repositories[0], full_name }] })
  const [oldName, newName] = ['meshersh/mesher-hooks', 'meshersh/mesher-intakes']
  const build = async (repo, catalogName) => {
    const source = JSON.stringify(packageDoc({ triggers: [{ hook: 'github', repo, events: ['ci.failed'] }] }))
    const fetchers = searching([item(REPO)], { [raw(REPO, PATH)]: source, [atTag(REPO, TAG, PATH)]: source })
    return buildWorkflowsCatalog({ ...fetchers, catalog: connectorCatalog(), hooksCatalog: listedAs(catalogName), now: () => NOW })
  }
  for (const repo of [oldName, newName, 'Meshersh/Mesher-Hooks']) {
    for (const catalogName of [oldName, newName, 'Meshersh/Mesher-Intakes']) {
      const { workflows, excluded } = await build(repo, catalogName)
      assert.deepEqual(excluded, [], `${repo} against ${catalogName}`)
      // The row says what the package says.
      assert.deepEqual(workflows[0].triggers, [{ hook: 'github', repo, events: ['ci.failed'] }])
    }
  }
  for (const [repo, catalogName] of [['acme/mesher-hooks', newName], ['acme/mesher-intakes', oldName], ['meshersh/mesher-hooks-2', newName], [oldName, 'acme/mesher-intakes']]) {
    const { counts, excluded } = await build(repo, catalogName)
    assert.equal(counts.listed, 0, `${repo} against ${catalogName}`)
    assert.deepEqual(excluded[0].rules, ['package-unknown-hook'])
  }
  // An event the hook does not declare is still one, under either name.
  const event = resolve({ entries: [], triggers: [{ hook: 'github', repo: oldName, events: ['x.y'] }] }, { connectors: new Map(), hooks: hookIndex(listedAs(newName)) })
  assert.deepEqual(event.violations.map(describeViolation), ['/triggers/0/events/0: the intake github declares no event x.y [package-hook-event]'])
})

test('a repository lists the workflows that check out and excludes the others, each with why', async () => {
  const index = JSON.stringify({ manifestVersion: 1, workflows: [{ package: 'broken/workflow.json' }, { package: PATH }] })
  const fetchers = fetchersFor(REPO, { [raw(REPO, 'mesher-workflows.json')]: index })
  const { listed, excluded } = await toWorkflowEntries(repoOf(), fetchers, catalogs())
  assert.deepEqual(listed.map((row) => [row.repo, row.name, row.file, row.stars, row.html_url, row.license]), [[REPO, 'pr-ci-loop', PATH, 5, `https://github.com/${REPO}`, 'Apache-2.0']])
  assert.deepEqual(excluded, [
    {
      repo: REPO,
      html_url: `https://github.com/${REPO}`,
      license: 'Apache-2.0',
      file: 'broken/workflow.json',
      rules: ['package-file'],
      reason: 'broken/workflow.json: there is no broken/workflow.json [package-file]',
    },
  ])
})

test('two packages of one repository cannot share a name', async () => {
  const index = JSON.stringify({ manifestVersion: 1, workflows: [{ package: 'again/workflow.json' }, { package: PATH }] })
  const copy = JSON.stringify(packageDoc())
  const fetchers = fetchersFor(REPO, {
    [raw(REPO, 'mesher-workflows.json')]: index,
    [raw(REPO, 'again/workflow.json')]: copy,
    [atTag(REPO, TAG, 'again/workflow.json')]: copy,
    [atTag(REPO, TAG, 'again/manifest.json')]: JSON.stringify(manifestDoc()),
    [atTag(REPO, TAG, 'again/README.md')]: Buffer.from('# again'),
    [atTag(REPO, TAG, 'again/icon.svg')]: Buffer.from(SVG),
    [atTag(REPO, TAG, 'again/examples/ci-failed.json')]: '{"repo":"a/b"}',
  })
  const { listed, excluded } = await toWorkflowEntries(repoOf(), fetchers, catalogs())
  assert.deepEqual(listed.map((row) => row.file), ['again/workflow.json'])
  assert.deepEqual(excluded.map((row) => [row.rules, row.reason]), [[['catalog-duplicate-name'], `${PATH}: /name: another workflow of this repository is already named "pr-ci-loop" [catalog-duplicate-name]`]])
})

test('a repository is excluded for its licence or a broken index', async () => {
  const unlicensed = await toWorkflowEntries(repoOf(REPO, { license: 'GPL-3.0' }), fetchersFor(), catalogs())
  assert.match(unlicensed.excluded[0].reason, /^Licensed as "GPL-3\.0".* \[catalog-license\]$/)
  assert.deepEqual(unlicensed.excluded[0].rules, ['catalog-license'])
  assert.equal(unlicensed.excluded[0].license, 'GPL-3.0')
  const none = await toWorkflowEntries(repoOf(REPO, { license: '' }), fetchersFor(), catalogs())
  assert.equal(none.excluded[0].license, null)
  const broken = await toWorkflowEntries(repoOf(), fetchersFor(REPO, { [raw(REPO, 'mesher-workflows.json')]: null }), catalogs())
  assert.deepEqual(broken, {
    listed: [],
    excluded: [{ repo: REPO, html_url: `https://github.com/${REPO}`, license: 'Apache-2.0', rules: ['index-shape'], reason: 'mesher-workflows.json: there is no mesher-workflows.json [index-shape]' }],
  })
  const empty = await toWorkflowEntries(repoOf(), fetchersFor(REPO, { [raw(REPO, 'mesher-workflows.json')]: '{"manifestVersion":1,"workflows":[]}' }), catalogs())
  assert.deepEqual(empty.excluded.map((row) => [row.rules, row.reason]), [[['index-workflows'], 'mesher-workflows.json: /workflows: an index lists 1 to 256 workflows, not 0 [index-workflows]']])
})

test('a read that fails keeps what the last catalog listed, with a warning, or says it could not be read', async () => {
  const last = { repo: REPO, name: 'pr-ci-loop', file: PATH, rank: 3, score: 9, nameConflicts: ['x/y'], warnings: [], examples: [], stars: 1 }
  const down = new Error('503 Service Unavailable')
  const indexDown = fetchersFor(REPO, { [raw(REPO, 'mesher-workflows.json')]: down })
  const kept = await toWorkflowEntries(repoOf(), indexDown, catalogs(), { previous: [last] })
  assert.deepEqual(kept.listed, [{ repo: REPO, name: 'pr-ci-loop', file: PATH, examples: [], stars: 1, warnings: ['mesher-workflows.json could not be read: 503 Service Unavailable; listed as the last catalog had it.'] }])
  const lost = await toWorkflowEntries(repoOf(), indexDown, catalogs())
  assert.deepEqual([lost.excluded[0].rules, lost.excluded[0].reason], [['catalog-read'], 'mesher-workflows.json: could not be read: 503 Service Unavailable [catalog-read]'])
  const packageDown = fetchersFor(REPO, { [at(`${DIR}/README.md`)]: down })
  const keptOne = await toWorkflowEntries(repoOf(), packageDown, catalogs(), { previous: [last] })
  assert.deepEqual(keptOne.listed[0].warnings, [`${PATH} could not be read: 503 Service Unavailable; listed as the last catalog had it.`])
  assert.equal(keptOne.listed[0].pushedAt, '2026-12-10T00:00:00Z')
  const lostOne = await toWorkflowEntries(repoOf(), packageDown, catalogs())
  assert.deepEqual([lostOne.excluded[0].rules, lostOne.excluded[0].reason], [['catalog-read'], `${PATH}: could not be read: 503 Service Unavailable [catalog-read]`])
})

test('rows are ranked by stars, freshness and completeness, and name conflicts are flagged', () => {
  const row = (repo, name, overrides = {}) => ({ repo, name, stars: 0, pushedAt: '2026-12-10T00:00:00Z', description: 'd', archived: false, warnings: [], examples: [{}], ...overrides })
  const ranked = rankWorkflows([row('a/x', 'one'), row('b/x', 'one', { stars: 100 }), row('c/x', 'two', { warnings: ['w'], archived: true }), row('a/x', 'aaa')], NOW)
  assert.deepEqual(ranked.map((entry) => [entry.rank, entry.repo, entry.name, entry.nameConflicts]), [
    [1, 'b/x', 'one', ['a/x']],
    [2, 'a/x', 'aaa', undefined],
    [3, 'a/x', 'one', ['b/x']],
    [4, 'c/x', 'two', undefined],
  ])
  assert.equal('pushedAt' in ranked[0] || 'description' in ranked[0] || 'archived' in ranked[0], false)
  assert.equal(workflowCompleteness(row('a/x', 'y', { examples: [], description: '' })), 0.5)
  const tie = rankWorkflows([row('b/x', 'one'), row('a/x', 'one', { stars: 0 })], NOW)
  assert.deepEqual(tie.map((entry) => entry.repo), ['a/x', 'b/x'])
})

/** GitHub's search answering one page with `items`. */
function searching(items, extra = {}) {
  const fetchers = fetchersFor(REPO, extra)
  const searched = searchUrl(buildQuery(WORKFLOW_TOPIC), 1)
  const fetchJson = async (url) => (url === searched ? { total_count: items.length, items } : fetchers.fetchJson(url))
  return { ...fetchers, fetchJson }
}

const item = (fullName, overrides = {}) => ({
  full_name: fullName,
  name: fullName.split('/')[1],
  owner: { login: fullName.split('/')[0] },
  description: 'Workflows.',
  license: { spdx_id: 'Apache-2.0' },
  topics: [WORKFLOW_TOPIC],
  stargazers_count: 2,
  pushed_at: '2026-12-10T00:00:00Z',
  default_branch: 'main',
  html_url: `https://github.com/${fullName}`,
  ...overrides,
})

test('the catalog lists workflows and their exclusions, with counts', async () => {
  const fetchers = searching([item(REPO), item('acme/closed', { license: { spdx_id: 'GPL-3.0' } })])
  const catalog = await buildWorkflowsCatalog({ ...fetchers, catalog: connectorCatalog(), hooksCatalog: hooksCatalog(), now: () => NOW })
  assert.equal(catalog.generatedAt, '2026-12-18T00:00:00.000Z')
  assert.equal(catalog.topic, 'mesher-workflow')
  assert.deepEqual(catalog.resolvedAgainst, ['catalog.json', 'hooks-catalog.json'])
  assert.deepEqual(catalog.counts, { found: 2, listed: 1, repositories: 1, excluded: 1, warned: 0 })
  assert.equal(catalog.workflows[0].rank, 1)
  assert.equal(catalog.workflows[0].repo, REPO)
  assert.equal(catalog.excluded[0].repo, 'acme/closed')
  const kept = await buildWorkflowsCatalog({
    ...searching([item(REPO)], { [raw(REPO, 'mesher-workflows.json')]: new Error('timeout') }),
    catalog: connectorCatalog(),
    hooksCatalog: hooksCatalog(),
    now: () => NOW,
    previous: { workflows: [{ ...catalog.workflows[0], repo: 'ACME/workflows' }, { repo: 'other/x', file: PATH }, null] },
  })
  assert.deepEqual(kept.counts, { found: 1, listed: 1, repositories: 1, excluded: 0, warned: 1 })
})

test('main writes the catalog only when something but the time changed, and needs both catalogs', async () => {
  const written = []
  const logged = []
  const options = (previous) => ({
    fetchers: searching([item(REPO)]),
    log: (line) => logged.push(line),
    readPrevious: async () => previous,
    readConnectorCatalog: async () => JSON.stringify(connectorCatalog()),
    readHooksCatalog: async () => JSON.stringify(hooksCatalog()),
    write: async (contents) => written.push(contents),
    setOutput: async () => {},
  })
  const first = await main(options('not json'))
  assert.equal(first.changed, true)
  assert.equal(written.length, 1)
  assert.match(logged[0], /^1 workflows in 1 repositories \(0 with warnings\), 0 excluded\. Workflows catalog updated\.$/)
  const again = await main(options(written[0]))
  assert.equal(again.changed, false)
  assert.equal(written.length, 1)
  assert.match(logged[1], /No change\.$/)

  const missing = { ...options(null), readHooksCatalog: async () => { throw new Error('ENOENT') } }
  await assert.rejects(main(missing), /^Error: hooks-catalog\.json could not be read, and workflows are resolved against it: ENOENT$/)
  const empty = { ...options(null), readConnectorCatalog: async () => '{}' }
  await assert.rejects(main(empty), /^Error: catalog\.json lists no repositories, and workflows are resolved against it\.$/)

  const truncated = { ...options(null), fetchers: { ...searching([]), fetchJson: async () => ({ total_count: 1001, items: [] }) } }
  await main(truncated)
  assert.match(logged.at(-2), /^Warning: the search found more repositories than GitHub returns/)
})

test('run as a program, it writes workflows-catalog.json, and exits non-zero when GitHub cannot be reached', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'workflows-catalog-'))
  await writeFile(join(dir, 'catalog.json'), JSON.stringify(connectorCatalog()))
  await writeFile(join(dir, 'hooks-catalog.json'), JSON.stringify(hooksCatalog()))
  const run = (env) =>
    new Promise((done) => {
      const child = spawn(
        execPath,
        ['--import', fileURLToPath(new URL('./fixtures/offline-github.mjs', import.meta.url)), fileURLToPath(new URL('../scripts/build-workflows-catalog.mjs', import.meta.url))],
        { cwd: dir, env: { PATH: process.env.PATH, GITHUB_OUTPUT: join(dir, 'out'), ...env } },
      )
      let stderr = ''
      child.stderr.on('data', (chunk) => (stderr += chunk))
      child.on('close', (code) => done({ code, stderr }))
    })
  assert.equal((await run({})).code, 0)
  const written = JSON.parse(await readFile(join(dir, WORKFLOWS_CATALOG_FILE), 'utf8'))
  assert.deepEqual(written.counts, { found: 0, listed: 0, repositories: 0, excluded: 0, warned: 0 })
  assert.equal(await readFile(join(dir, 'out'), 'utf8'), 'changed=true\n')
  const failed = await run({ OFFLINE_GITHUB_FAIL: '1' })
  assert.equal(failed.code, 1)
  assert.match(failed.stderr, /fetch failed/)
  await rm(dir, { recursive: true })
})
