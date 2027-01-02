// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/workflow-rules.mjs: mesher's schemas as copied here, the
 * index and the package against them and beyond them (§2), the codes their
 * violations carry, the manifest's `workflow` block and its settings (§1),
 * cron, and the JSON Schema checks.
 */

import assert from 'node:assert/strict'
import test from 'node:test'

import {
  BUILT_IN_CONNECTORS,
  CATALOG_RULE,
  MANIFEST_RULE,
  RULE,
  SCHEMAS,
  SCHEMA_FILES,
  cronProblem,
  declaresSetting,
  describeSchemaError,
  describeViolation,
  describeViolations,
  graphViolations,
  isTimeZone,
  packageAgainstSpec,
  packagePath,
  parseWorkflowFile,
  parseWorkflowIndex,
  pathProblem,
  pointerSegments,
  rulesOf,
  schemaErrors,
  settingsViolations,
  uncheckedKeywords,
  urlPath,
  valueAt,
  violation,
  workflowManifestViolations,
} from '../scripts/workflow-rules.mjs'
import { manifestDoc, packageDoc, specDoc } from './fixtures/workflows.mjs'

const PATH = 'workflows/pr-ci-loop/workflow.json'
const index = (doc) => parseWorkflowIndex(JSON.stringify(doc))
const pkg = (overrides) => parseWorkflowFile(JSON.stringify(packageDoc(overrides)), { path: PATH })
/** Where and which rule each violation of a result is. */
const where = (result) => result.violations.map((found) => [found.path, found.rule])
const errors = (schema, value) => schemaErrors(schema, value).errors.map(describeSchemaError)
const relative = (path) => `${JSON.stringify(path)} is not a relative path of at most 255 bytes with no empty, "." or ".." segment and no backslash`

test("mesher's schemas are here, and use only keywords the checks know", () => {
  assert.deepEqual(SCHEMA_FILES, { package: 'mesher-workflow.schema.json', index: 'mesher-workflows.schema.json', manifest: 'manifest.schema.json' })
  assert.equal(SCHEMAS.package.$id, 'https://mesher.sh/schemas/mesher-workflow/v1.json')
  assert.equal(SCHEMAS.index.$id, 'https://mesher.sh/schemas/mesher-workflows/v1.json')
  assert.equal(SCHEMAS.manifest.$id, 'https://mesher.sh/schemas/manifest/v1.json')
  assert.ok(SCHEMAS.manifest.$defs.workflow.properties.settings)
  for (const schema of Object.values(SCHEMAS)) assert.deepEqual(uncheckedKeywords(schema), [])
  // What lists a setting's values is mesher-manifest's to check.
  assert.deepEqual(uncheckedKeywords({ type: 'string', 'x-options': { connector: 'agentrq' } }), [])
  const odd = { $defs: { a: { dependentRequired: {} } }, anyOf: [{ unevaluatedProperties: false }], items: true, not: { $dynamicRef: '#x' }, properties: 7 }
  assert.deepEqual(uncheckedKeywords(odd), ['dependentRequired', 'unevaluatedProperties', '$dynamicRef'])
})

test('violations read as mesher-manifest prints them, with their codes', () => {
  assert.equal(describeViolation(violation('/name', RULE.name, 'x')), '/name: x [package-name]')
  assert.equal(describeViolation(violation('', RULE.shape, 'x')), '/: x [package-shape]')
  assert.equal(describeViolation(violation(null, CATALOG_RULE.release, 'x')), 'x [catalog-release]')
  const two = [violation('/a', RULE.text, 'x'), violation('/b', RULE.text, 'y'), violation('/c', RULE.repo, 'z')]
  assert.equal(describeViolations(two), '/a: x [package-text]; /b: y [package-text]; /c: z [package-repo]')
  assert.deepEqual(rulesOf(two), ['package-text', 'package-repo'])
  assert.equal(MANIFEST_RULE.workflowGraph, 'workflow-graph')
})

test('an index lists its packages, in the order it gives', () => {
  const listed = index({ $schema: 'x', manifestVersion: 1, workflows: [{ package: 'workflow.json' }, { package: 'a b/workflow.json' }] })
  assert.deepEqual(listed, { ok: true, workflows: ['workflow.json', 'a b/workflow.json'] })
})

test('an index that breaks a rule lists nothing, and says which', () => {
  assert.deepEqual(parseWorkflowIndex(null).violations, [violation(null, 'index-shape', 'there is no mesher-workflows.json')])
  assert.deepEqual(where(parseWorkflowIndex(undefined)), [[null, 'index-shape']])
  assert.match(describeViolations(parseWorkflowIndex('{').violations), /^mesher-workflows\.json is not JSON: .* \[index-shape\]$/)
  assert.deepEqual(describeViolations(parseWorkflowIndex('[]').violations), '/: must be object, not array [index-shape]')
  const many = Array.from({ length: 257 }, (_, i) => ({ package: `w${i}/workflow.json` }))
  const cases = [
    [{ manifestVersion: 1, workflows: [{ package: 'workflow.json' }], extra: 1 }, [['/extra', 'index-shape']]],
    [{ manifestVersion: 2, workflows: [{ package: 'workflow.json' }] }, [['/manifestVersion', 'index-shape']]],
    [{ manifestVersion: 1 }, [['', 'index-shape']]],
    [{ manifestVersion: 1, workflows: {} }, [['/workflows', 'index-shape']]],
    [{ manifestVersion: 1, workflows: [] }, [['/workflows', 'index-workflows']]],
    [{ manifestVersion: 1, workflows: many }, [['/workflows', 'index-workflows']]],
    [{ manifestVersion: 1, workflows: [{ package: 'a/workflow.json' }, { package: 'a/workflow.json' }] }, [['/workflows', 'index-duplicate']]],
    [{ manifestVersion: 1, workflows: [{ manifest: 'workflow.json' }] }, [['/workflows/0', 'index-shape'], ['/workflows/0/manifest', 'index-shape']]],
    [{ manifestVersion: 1, workflows: [{ package: 1 }] }, [['/workflows/0/package', 'index-shape']]],
    [{ manifestVersion: 1, workflows: [{ package: '../workflow.json' }] }, [['/workflows/0/package', 'index-path']]],
    [{ manifestVersion: 1, workflows: [{ package: 'a/manifest.json' }] }, [['/workflows/0/package', 'index-path']]],
    [{ manifestVersion: 1, workflows: [{ package: 'a\u007f/workflow.json' }] }, [['/workflows/0/package', 'index-path']]],
  ]
  for (const [doc, expected] of cases) assert.deepEqual(where(index(doc)), expected, JSON.stringify(doc).slice(0, 80))
  assert.equal(describeViolations(index({ manifestVersion: 1, workflows: [] }).violations), '/workflows: an index lists 1 to 256 workflows, not 0 [index-workflows]')
  assert.equal(index({ manifestVersion: 1, workflows: [{ package: '../workflow.json' }] }).violations[0].message, relative('../workflow.json'))
  assert.equal(index({ manifestVersion: 1, workflows: [{ package: 'a/manifest.json' }] }).violations[0].message, '"a/manifest.json" is not a workflow.json')
})

test('a package names its files relative to itself, never above it', () => {
  assert.equal(packagePath('examples/x.json', PATH), 'workflows/pr-ci-loop/examples/x.json')
  assert.equal(packagePath('READ ME.txt', 'workflow.json'), 'READ ME.txt')
  assert.equal(urlPath('a b/c#d.md'), 'a%20b/c%23d.md')
  for (const path of ['', 7, '../x.md', 'a//x.md', './x.md', '/x.md', 'a\\x.md', 'a\nx.md', 'a/', 'x'.repeat(256), 'é'.repeat(128)]) {
    assert.equal(pathProblem(path), relative(path), JSON.stringify(path))
  }
  assert.equal(pathProblem(undefined), relative(null))
  assert.equal(pathProblem('x'.repeat(255)), null)
})

test('pointers name keys in settings, and in arrays', () => {
  assert.deepEqual(pointerSegments('/llm/provider'), ['llm', 'provider'])
  assert.deepEqual(pointerSegments('/repos/acme~1api/x~0y'), ['repos', 'acme/api', 'x~y'])
  assert.deepEqual(pointerSegments('/a//b'), ['a', '', 'b'])
  for (const bad of ['', 'llm', '/a~2', '/a~', 7]) assert.equal(pointerSegments(bad), null)
  assert.equal(valueAt({ a: { b: 1 } }, ['a', 'b']), 1)
  assert.equal(valueAt({ a: 1 }, ['a', 'b']), undefined)
  assert.equal(valueAt({}, ['a']), undefined)
  assert.equal(valueAt({ a: [1, { b: 2 }] }, ['a', '1', 'b']), 2)
  for (const segment of ['2', '01', '-1', 'x']) assert.equal(valueAt([1, 2], [segment]), undefined, segment)
})

test('a schedule is the cron mesher reads', () => {
  for (const ok of ['0 9 * * mon-fri', '*/15 * * * *', '@daily', ' @hourly ', '0 0 1,15 jan-jun/2 *', '0 0 31 * *', '0 0 29 2 *', '0 0 30 2 mon', '5 4 * * 7', '0 22 * * 1-5/2', '5/15 * * * *']) {
    assert.equal(cronProblem(ok), null, ok)
  }
  assert.equal(cronProblem(''), 'a schedule is a cron expression of 1 to 100 characters')
  assert.equal(cronProblem(5), 'a schedule is a cron expression of 1 to 100 characters')
  assert.equal(cronProblem('x'.repeat(101)), 'a schedule is a cron expression of 1 to 100 characters')
  assert.equal(cronProblem('@often'), '@often: not a known macro')
  assert.equal(cronProblem('* * * *'), 'expected five fields: minute hour day-of-month month day-of-week')
  assert.equal(cronProblem('60 * * * *'), 'minute: "60" is not a number from 0 to 59')
  assert.equal(cronProblem('0 0 * foo *'), 'month: "foo" is not a number from 1 to 12')
  assert.equal(cronProblem('*/0 * * * *'), 'minute: "0" is not a step')
  assert.equal(cronProblem('*/x * * * *'), 'minute: "x" is not a step')
  assert.equal(cronProblem('1/2/3 * * * *'), 'minute: "2" is not a step')
  assert.equal(cronProblem('0 5-1 * * *'), 'hour: "5-1" runs backwards')
  assert.equal(cronProblem('0 0 30 2 *'), 'it never fires')
  assert.equal(cronProblem('0 0 31 4,6 *'), 'it never fires')
})

test('time zones are IANA names', () => {
  assert.equal(isTimeZone('Europe/Istanbul'), true)
  assert.equal(isTimeZone('UTC'), true)
  assert.equal(isTimeZone('Mars/Olympus'), false)
  assert.equal(isTimeZone(''), false)
  assert.equal(isTimeZone(3), false)
})

test('JSON Schema: types, enums and constants', () => {
  assert.deepEqual(errors({ type: 'object' }, {}), [])
  assert.deepEqual(errors({ type: 'number' }, 3), [])
  assert.deepEqual(errors({ type: ['string', 'null'] }, null), [])
  assert.deepEqual(errors({ type: 'integer' }, 1.5), ['/: must be integer, not number'])
  assert.deepEqual(errors({ type: 'array' }, {}), ['/: must be array, not object'])
  assert.deepEqual(errors({ enum: [{ a: 1, b: 2 }] }, { b: 2, a: 1 }), [])
  assert.deepEqual(errors({ enum: ['a'] }, 'b'), ['/: must be one of ["a"]'])
  assert.deepEqual(errors({ const: [1] }, [2]), ['/: must be [1]'])
  assert.deepEqual(errors(true, 1), [])
  assert.deepEqual(schemaErrors(false, 1).errors, [{ path: '', keyword: 'false', message: 'no value is allowed here' }])
})

test('JSON Schema: strings, numbers and arrays', () => {
  assert.deepEqual(errors({ minLength: 2, maxLength: 3, pattern: '^a' }, 'abcd'), ['/: must have at most 3 characters'])
  assert.deepEqual(errors({ minLength: 2, pattern: '^a' }, 'b'), ['/: must have at least 2 characters', '/: "b" does not match "^a"'])
  assert.deepEqual(errors({ pattern: '(' }, 'x'), ['/: "x" does not match "("'])
  assert.deepEqual(errors({ minimum: 1, maximum: 2 }, 0), ['/: must be at least 1'])
  assert.deepEqual(errors({ maximum: 2 }, 3), ['/: must be at most 2'])
  assert.deepEqual(errors({ exclusiveMinimum: 1, exclusiveMaximum: 3, multipleOf: 2 }, 3), ['/: must be under 3', '/: must be a multiple of 2'])
  assert.deepEqual(errors({ exclusiveMinimum: 1 }, 1), ['/: must be over 1'])
  assert.deepEqual(errors({ minItems: 2 }, [1]), ['/: must have at least 2 items'])
  assert.deepEqual(errors({ maxItems: 1, uniqueItems: true }, [1, 1]), ['/: must have at most 1 items, not 2', '/: must not repeat an item'])
  assert.deepEqual(errors({ prefixItems: [{ type: 'string' }], items: { type: 'number' } }, ['a', 1, 'b']), ['/2: must be number, not string'])
  assert.deepEqual(errors({ prefixItems: [{ type: 'string' }, { type: 'string' }] }, ['a']), [])
  assert.deepEqual(errors({ contains: { const: 2 } }, [1]), ['/: has no item that matches "contains"'])
  assert.deepEqual(errors({ contains: { const: 2 } }, [2]), [])
})

test('JSON Schema: objects', () => {
  const schema = {
    type: 'object',
    properties: { a: { type: 'string' } },
    patternProperties: { '^x-': { type: 'number' } },
    additionalProperties: false,
    required: ['a', 'b/c'],
    minProperties: 1,
    maxProperties: 2,
    propertyNames: { maxLength: 3 },
  }
  assert.deepEqual(errors(schema, { a: 1, 'x-y': 'z', long: 1 }), [
    '/: must have at most 2 properties',
    '/: "b/c" is required',
    '/a: must be string, not number',
    '/x-y: must be number, not string',
    '/long: must have at most 3 characters',
    '/long: is not allowed here',
  ])
  assert.deepEqual(errors({ minProperties: 1 }, {}), ['/: must have at least 1 properties'])
  assert.deepEqual(errors({ additionalProperties: { type: 'number' } }, { a: 'x' }), ['/a: must be number, not string'])
})

test('JSON Schema: combinations and references', () => {
  const defs = { $defs: { name: { type: 'string' } }, definitions: { n: { type: 'number' } } }
  assert.deepEqual(errors({ ...defs, $ref: '#/$defs/name' }, 1), ['/: must be string, not number'])
  // No branch holds: the errors are those of the one that came closest.
  assert.deepEqual(errors({ ...defs, anyOf: [{ $ref: '#/$defs/name' }, { $ref: '#/definitions/n' }] }, true), ['/: must be string, not boolean'])
  const closest = { oneOf: [{ required: ['a', 'b'] }, { required: ['c'] }, { required: ['d', 'e'] }] }
  assert.deepEqual(errors({ properties: { x: closest } }, { x: {} }), ['/x: "c" is required'])
  assert.deepEqual(errors({ ...defs, anyOf: [{ $ref: '#/$defs/name' }, true] }, 1), [])
  assert.deepEqual(errors({ oneOf: [{ type: 'number' }, { type: 'integer' }] }, 1), ['/: matches 2 of "oneOf", not exactly one'])
  assert.deepEqual(errors({ oneOf: [{ type: 'number' }, { type: 'string' }] }, 1), [])
  assert.deepEqual(errors({ allOf: [{ minimum: 2 }, { maximum: 0 }] }, 1), ['/: must be at least 2', '/: must be at most 0'])
  assert.deepEqual(errors({ not: { type: 'string' } }, 'x'), ['/: matches "not"'])
  assert.deepEqual(errors({ if: { type: 'string' }, then: { minLength: 2 }, else: { minimum: 5 } }, 'a'), ['/: must have at least 2 characters'])
  assert.deepEqual(errors({ if: { type: 'string' }, then: { minLength: 2 }, else: { minimum: 5 } }, 1), ['/: must be at least 5'])
  assert.deepEqual(errors({ properties: { a: { $ref: '#' } }, type: 'object' }, { a: 1 }), ['/a: must be object, not number'])
  assert.equal(errors({ allOf: Array(20).fill({ type: 'string' }) }, 1).length, 8)
})

test('JSON Schema: what it cannot check is said, not failed', () => {
  assert.deepEqual(schemaErrors({ $ref: 'https://example.com/s.json', dependentRequired: {}, title: 't', format: 'email' }, 1), {
    errors: [],
    unchecked: ['dependentRequired', '$ref https://example.com/s.json'],
  })
  assert.deepEqual(schemaErrors({ $ref: '#/$defs/none' }, 1).unchecked, ['$ref #/$defs/none'])
  assert.deepEqual(schemaErrors({ items: 5 }, [1]).unchecked, ['(not a schema)'])
  assert.deepEqual(schemaErrors({ anyOf: [{ dependentRequired: {} }, false] }, 1).unchecked, ['dependentRequired'])
  let deep = { type: 'number' }
  for (let i = 0; i < 40; i += 1) deep = { allOf: [deep] }
  assert.deepEqual(schemaErrors(deep, 'x').unchecked, ['(depth)'])
})

test('settings hold no secrets, and fit in 32 KiB', () => {
  assert.deepEqual(settingsViolations(specDoc().settings), [])
  assert.deepEqual(settingsViolations({ type: 'object', default: { token: 'x' }, enum: [{ writeOnly: true }], properties: { a: { examples: [{ format: 'password' }] } } }), [])
  assert.deepEqual(settingsViolations({ type: 'object', required: ['password'], properties: [] }), [])
  const [size] = settingsViolations({ type: 'object', description: 'x'.repeat(33 * 1024) })
  assert.equal(size[0], '')
  assert.match(size[1], /^the settings schema takes \d+ bytes as JSON, over the limit of 32768$/)
  assert.deepEqual(
    settingsViolations({ type: 'object', properties: { a: { writeOnly: true }, apiToken: {} }, $defs: { k: { format: 'password' } } }).map(([at]) => at),
    ['/properties/apiToken', '/properties/a/writeOnly', '/$defs/k/format'],
  )
  assert.deepEqual(settingsViolations({ items: { patternProperties: { '^Api-Key': {} } } }).map(([at]) => at), ['/items/patternProperties/^Api-Key'])
  assert.deepEqual(settingsViolations({ anyOf: [{ type: 'string' }, { properties: { clientSecret: {} } }] }), [
    ['/anyOf/1/properties/clientSecret', '"clientSecret" looks like a credential (token, secret, password or API key): settings are not secret, so it belongs to a connector'],
  ])
  assert.equal(declaresSetting(specDoc().settings, ['llm', 'provider']), true)
  assert.equal(declaresSetting(specDoc().settings, ['llm', 'model']), false)
  assert.equal(declaresSetting({ type: 'object' }, ['llm']), false)
})

test("a workflow's graph: step names, uses, the start, every target, and every step reachable", () => {
  assert.deepEqual(graphViolations(specDoc()), [])
  assert.deepEqual(graphViolations({ start: 'a', steps: [{ name: 'a' }] }), [])
  const graph = (spec) => graphViolations(specDoc(spec))
  assert.deepEqual(graph({ steps: [{ name: 'read_logs', ok: ['explain'] }, { name: 'Explain' }, { name: `a${'b'.repeat(64)}` }, { name: 'explain' }, { name: 'explain' }] }), [
    ['/steps/1/name', '"Explain" is not a step name: lowercase letters, digits and underscores, starting with a letter, at most 64'],
    ['/steps/2/name', `"a${'b'.repeat(64)}" is not a step name: lowercase letters, digits and underscores, starting with a letter, at most 64`],
    ['/steps/4/name', 'two steps are called explain'],
    ['/steps/1', 'Explain can never run: no path leads to it from the start'],
    ['/steps/2', `a${'b'.repeat(64)} can never run: no path leads to it from the start`],
  ])
  assert.deepEqual(graph({ uses: ['Not An Id', 'gmail', 'gmail'] }), [
    ['/uses/0', '"Not An Id" is not a connector id'],
    ['/uses/2', 'gmail is named twice'],
  ])
  assert.deepEqual(graph({ start: 'begin' }), [['/start', 'the start step "begin" is not declared']])
  assert.deepEqual(graph({ steps: [{ name: 'read_logs', err: ['gone'], ok: ['explain'] }, { name: 'explain' }] }), [['/steps/0/err/0', 'read_logs leads to gone, which is not declared']])
})

test("a workflow's manifest: nothing only a connector has, the schema's workflow block, settings and graph", () => {
  // As the builder reads it: JSON, where a key left out is not there.
  const manifest = (overrides, spec) => JSON.parse(JSON.stringify(manifestDoc(overrides, spec)))
  assert.deepEqual(workflowManifestViolations(manifest()), [])
  assert.deepEqual(workflowManifestViolations(manifest({ tools: [], permissions: { http: [] } }, specDoc({ input: undefined, uses: undefined, settings: undefined }))), [])
  const broken = (overrides, spec) => workflowManifestViolations(manifest(overrides, spec)).map(describeViolation)
  assert.deepEqual(broken({ tools: [{}], auth: {}, inputs: [{}], remote: null, permissions: { http: ['x'], fs: {}, commands: [] } }), [
    '/tools: a workflow has no tools of its own (the host adds startRun, getRun, listRuns, cancelRun and sendEvent) [workflow-shape]',
    '/auth: a workflow has no auth [workflow-shape]',
    '/inputs: a workflow has no inputs [workflow-shape]',
    '/remote: a workflow has no a remote server [workflow-shape]',
    '/permissions/http: a workflow only handles results: it has no network, files or machine tools [workflow-shape]',
    '/permissions/fs: a workflow only handles results: it has no network, files or machine tools [workflow-shape]',
  ])
  // Its shape is the schema's; a block of the wrong shape has no graph to check.
  assert.deepEqual(broken({}, specDoc({ input: true, start: 'nowhere', graph: 1 })), ['/workflow/input: must be object, not boolean [manifest-schema]', '/workflow/graph: is not allowed here [manifest-schema]'])
  assert.deepEqual(broken({}, specDoc({ steps: [] })), ['/workflow/steps: must have at least 1 items [manifest-schema]'])
  assert.deepEqual(broken({}, specDoc({ steps: [{ name: 'read_logs', retries: 4 }] })), ['/workflow/steps/0/retries: must be at most 3 [manifest-schema]'])
  assert.deepEqual(broken({ workflow: 'x' }), ['/workflow: must be object, not string [manifest-schema]'])
  assert.deepEqual(broken({}, specDoc({ settings: { properties: { token: {} } }, start: 'begin' })), [
    '/workflow/settings/properties/token: "token" looks like a credential (token, secret, password or API key): settings are not secret, so it belongs to a connector [workflow-settings]',
    '/workflow/start: the start step "begin" is not declared [workflow-graph]',
  ])
  assert.deepEqual(broken({}, specDoc({ settings: [] })), ['/workflow/settings: must be object, not array [manifest-schema]'])
})

test('a valid package is read with its paths from the root and its connectors in order', () => {
  const read = pkg()
  assert.equal(read.ok, true)
  const { workflow } = read
  assert.equal(workflow.manifest, 'workflows/pr-ci-loop/manifest.json')
  assert.equal(workflow.readme, 'workflows/pr-ci-loop/README.md')
  assert.equal(workflow.icon, 'workflows/pr-ci-loop/icon.svg')
  assert.equal(workflow.iconType, 'image/svg+xml')
  assert.equal(pkg({ icon: 'icon.PNG' }).workflow.iconType, 'image/png')
  assert.deepEqual(workflow.examples, [{ title: 'A failed Actions run', input: 'workflows/pr-ci-loop/examples/ci-failed.json' }])
  assert.deepEqual(workflow.entries.map((entry) => [entry.index, entry.name ?? entry.choice]), [[0, 'github-actions'], [1, 'agentrq'], [2, 'llm']])
  assert.deepEqual(workflow.choices[0].segments, ['llm', 'provider'])
  assert.deepEqual(workflow.schedules, [{ title: 'Every weekday', schedule: '0 9 * * mon-fri', timeZone: 'Europe/Istanbul', input: { repo: 'acme/api' } }])
  const bare = pkg({ connectors: undefined, triggers: undefined, schedules: undefined, examples: undefined, settingsExample: undefined, $schema: undefined })
  assert.deepEqual([bare.workflow.entries, bare.workflow.triggers, bare.workflow.schedules, bare.workflow.examples], [[], [], [], []])
  assert.equal('settingsExample' in bare.workflow, false)
  const optional = pkg({
    connectors: [{ name: 'discord', repo: 'meshersh/mesher-connectors', why: 'Posts it', optional: true }],
    triggers: [{ hook: 'buildkite', repo: 'meshersh/mesher-hooks', events: ['build.failed'], optional: true }],
    schedules: [{ title: 'Nightly', schedule: ' @daily ', optional: true }],
  })
  assert.equal(optional.workflow.connectors[0].optional, true)
  assert.equal(optional.workflow.triggers[0].optional, true)
  assert.deepEqual(optional.workflow.schedules, [{ title: 'Nightly', schedule: '@daily', optional: true }])
  assert.equal(parseWorkflowFile(JSON.stringify(packageDoc())).workflow.manifest, 'manifest.json')
})

test('a package file that is not one is refused', () => {
  assert.deepEqual(parseWorkflowFile(null, { path: PATH }).violations, [violation(null, 'package-file', `there is no ${PATH}`)])
  assert.deepEqual(parseWorkflowFile(' '.repeat(256 * 1024 + 1)).violations, [violation(null, 'package-shape', 'workflow.json has 262145 bytes, at most 262144')])
  assert.match(describeViolations(parseWorkflowFile('{').violations), /^workflow\.json is not JSON: .* \[package-shape\]$/)
  assert.deepEqual(where(parseWorkflowFile('[]')), [['', 'package-shape']])
})

test("every rule of the package's schema, broken, carries validate_package's code", () => {
  const ref = (name, overrides = {}) => ({ name, repo: 'o/r', why: 'x', ...overrides })
  const choice = (overrides = {}) => ({ choice: 'llm', setting: '/llm', why: 'x', options: [{ name: 'a', repo: 'o/r' }, { name: 'b', repo: 'o/r' }], ...overrides })
  const cases = [
    [{ extra: 1 }, [['/extra', 'package-shape']]],
    [{ $schema: 1 }, [['/$schema', 'package-shape']]],
    [{ manifestVersion: 2 }, [['/manifestVersion', 'package-shape']]],
    [{ name: undefined }, [['', 'package-shape']]],
    [{ name: 'PR' }, [['/name', 'package-name']]],
    [{ manifest: '../manifest.json' }, [['/manifest', 'package-path']]],
    [{ manifest: 5 }, [['/manifest', 'package-shape']]],
    [{ readme: '' }, [['/readme', 'package-path']]],
    [{ icon: '/icon.svg' }, [['/icon', 'package-path']]],
    [{ icon: 'icon.gif' }, [['/icon', 'package-icon']]],
    [{ title: '' }, [['/title', 'package-text']]],
    [{ title: 'é'.repeat(129) }, [['/title', 'package-text']]],
    [{ summary: 'x'.repeat(513) }, [['/summary', 'package-text']]],
    [{ group: 'nope' }, [['/group', 'package-classification']]],
    [{ category: 'crm' }, [['/category', 'package-classification']]],
    [{ connectors: {} }, [['/connectors', 'package-shape']]],
    [{ connectors: Array(33).fill(ref('a')) }, [['/connectors', 'package-connectors']]],
    [{ connectors: [1] }, [['/connectors/0', 'package-shape']]],
    [{ connectors: [ref('a', { kind: 1 })] }, [['/connectors/0/kind', 'package-shape']]],
    [{ connectors: [ref('a', { why: undefined })] }, [['/connectors/0', 'package-shape']]],
    [{ connectors: [ref('a', { why: 'x'.repeat(257) })] }, [['/connectors/0/why', 'package-text']]],
    [{ connectors: [ref('A')] }, [['/connectors/0/name', 'package-connector']]],
    [{ connectors: [ref('a', { repo: 'o' })] }, [['/connectors/0/repo', 'package-repo']]],
    [{ connectors: [ref('a', { optional: 'yes' })] }, [['/connectors/0/optional', 'package-shape']]],
    [{ connectors: [choice({ choice: 'LLM' })] }, [['/connectors/0/choice', 'package-choice']]],
    [{ connectors: [choice({ setting: 'llm' })] }, [['/connectors/0/setting', 'package-choice-setting']]],
    [{ connectors: [choice({ options: [{ name: 'a', repo: 'o/r' }] })] }, [['/connectors/0/options', 'package-choice-options']]],
    [{ connectors: [choice({ options: [{ name: 'a', repo: 'o/r' }, { name: 'B', repo: 'x' }] })] }, [['/connectors/0/options/1/name', 'package-connector'], ['/connectors/0/options/1/repo', 'package-repo']]],
    [{ connectors: [choice({ options: [{ name: 'a', repo: 'o/r', why: 'x' }, { name: 'b', repo: 'o/r' }] })] }, [['/connectors/0/options/0/why', 'package-shape']]],
    [{ triggers: Array(9).fill({ hook: 'h', repo: 'o/r', events: ['e'] }) }, [['/triggers', 'package-triggers']]],
    [{ triggers: [{ hook: 'GitHub', repo: 'o/r', events: ['e'] }] }, [['/triggers/0/hook', 'package-trigger']]],
    [{ triggers: [{ hook: 'github', repo: 'x', events: ['e'] }] }, [['/triggers/0/repo', 'package-repo']]],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: [] }] }, [['/triggers/0/events', 'package-trigger-events']]],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: ['CI'] }] }, [['/triggers/0/events/0', 'package-trigger-events']]],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: ['a', 'a'] }] }, [['/triggers/0/events', 'package-trigger-events']]],
    [{ triggers: [{ hook: 'github', repo: 'o/r' }] }, [['/triggers/0', 'package-shape']]],
    [{ schedules: Array(9).fill({ title: 't', schedule: '@daily' }) }, [['/schedules', 'package-schedules']]],
    [{ schedules: [{ title: '', schedule: '' }] }, [['/schedules/0/title', 'package-text'], ['/schedules/0/schedule', 'package-cron']]],
    [{ schedules: [{ title: 't', schedule: '@daily', timeZone: '' }] }, [['/schedules/0/timeZone', 'package-time-zone']]],
    [{ schedules: [{ title: 't', schedule: '@daily', cron: 1 }] }, [['/schedules/0/cron', 'package-shape']]],
    [{ settingsExample: [] }, [['/settingsExample', 'package-settings-example']]],
    [{ examples: Array(9).fill({ title: 't', input: 'a.json' }) }, [['/examples', 'package-examples']]],
    [{ examples: [{ title: '', input: '../a.json' }] }, [['/examples/0/title', 'package-text'], ['/examples/0/input', 'package-path']]],
    [{ examples: [{ title: 't', input: 'a.json', output: 1 }] }, [['/examples/0/output', 'package-shape']]],
  ]
  for (const [overrides, expected] of cases) assert.deepEqual(where(pkg(overrides)), expected, JSON.stringify(overrides).slice(0, 100))
  assert.deepEqual(pkg({ manifest: '../manifest.json' }).violations[0].message, relative('../manifest.json'))
  assert.deepEqual(pkg({ icon: 'icon.gif' }).violations[0].message, '"icon.gif" is neither an .svg nor a .png')
})

test("every rule of the package beyond its schema, broken, carries validate_package's code", () => {
  const options = (a, b) => [{ name: a, repo: 'o/r' }, { name: b, repo: 'o/r' }]
  const cases = [
    [{ title: ' ', summary: '\n' }, [['/title', 'package-text'], ['/summary', 'package-text']]],
    [{ manifest: 'a/', readme: 'é'.repeat(128), icon: 'a\u007f.svg' }, [['/manifest', 'package-path'], ['/readme', 'package-path'], ['/icon', 'package-path']]],
    [{ connectors: [{ name: 'a', repo: 'o/..', why: ' ' }] }, [['/connectors/0/why', 'package-text'], ['/connectors/0/repo', 'package-repo']]],
    [
      {
        connectors: [
          { choice: 'llm', setting: '/a', why: 'x', options: options('a', 'b') },
          { choice: 'llm', setting: '/a', why: 'x', options: options('c', 'a') },
          { name: 'c', repo: 'o/r', why: 'x' },
        ],
      },
      [['/connectors/1/choice', 'package-choice'], ['/connectors/1/setting', 'package-choice-setting'], ['/connectors/1/options/1/name', 'package-connector'], ['/connectors/2/name', 'package-connector']],
    ],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: ['a'] }, { hook: 'github', repo: 'O/R', events: ['b'] }, { hook: 'github', repo: 'o/.', events: ['c'] }] }, [['/triggers/1/hook', 'package-trigger'], ['/triggers/2/repo', 'package-repo']]],
    [
      {
        schedules: [
          { title: ' ', schedule: '@often' },
          { title: 't', schedule: '@daily', timeZone: 'Mars/Olympus' },
          { title: 't', schedule: '@daily', input: 'x'.repeat(64 * 1024) },
        ],
      },
      [['/schedules/0/title', 'package-text'], ['/schedules/0/schedule', 'package-cron'], ['/schedules/1/timeZone', 'package-time-zone'], ['/schedules/2/input', 'package-schedule-input']],
    ],
    [{ settingsExample: { a: 'x'.repeat(64 * 1024) } }, [['/settingsExample', 'package-settings-example']]],
    [{ examples: [{ title: ' ', input: 'a/' }] }, [['/examples/0/title', 'package-text'], ['/examples/0/input', 'package-path']]],
  ]
  for (const [overrides, expected] of cases) assert.deepEqual(where(pkg(overrides)), expected, JSON.stringify(overrides).slice(0, 100))
  const messages = pkg({ triggers: [{ hook: 'github', repo: 'o/r', events: ['a'] }, { hook: 'github', repo: 'O/R', events: ['b'] }] }).violations.map(describeViolation)
  assert.deepEqual(messages, ['/triggers/1/hook: github of O/R is a trigger twice: list its events once [package-trigger]'])
  assert.equal(describeViolation(pkg({ schedules: [{ title: 't', schedule: '0 0 30 2 *' }] }).violations[0]), '/schedules/0/schedule: it never fires [package-cron]')
})

test('a trigger names its intake in `intake` or `hook`, and a violation is at the key it uses', () => {
  const triggers = (...list) => pkg({ triggers: list.map((trigger) => ({ repo: 'o/r', events: ['a'], ...trigger })) })
  const read = triggers({ intake: 'github', optional: true }, { hook: 'sentry' })
  assert.deepEqual(read.workflow.triggers, [{ hook: 'github', repo: 'o/r', events: ['a'], optional: true }, { hook: 'sentry', repo: 'o/r', events: ['a'] }])
  assert.deepEqual(triggers({ intake: 'github', hook: 'github' }).violations.map(describeViolation), [
    '/triggers/0: a trigger names its intake in `intake` or in `hook`, not in both [package-shape]',
  ])
  assert.deepEqual(where(triggers({ intake: 'a', hook: 'b' }, { intake: 'c', hook: null })), [['/triggers/0', 'package-shape'], ['/triggers/1', 'package-shape'], ['/triggers/1/hook', 'package-shape']])
  assert.deepEqual(where(triggers({ intake: 'GitHub' }, { hook: 'GitHub' })), [['/triggers/0/intake', 'package-trigger'], ['/triggers/1/hook', 'package-trigger']])
  assert.deepEqual(where(triggers({ intake: null })), [['/triggers/0/intake', 'package-shape']])
  assert.deepEqual(where(triggers({})), [['/triggers/0', 'package-shape']])
  // The same intake under either key is one trigger, listed twice.
  assert.deepEqual(where(triggers({ hook: 'github' }, { intake: 'github' })), [['/triggers/1/intake', 'package-trigger']])
  assert.deepEqual(where(triggers({ intake: 'github' }, { hook: 'github' })), [['/triggers/1/hook', 'package-trigger']])
  // What is not a trigger at all is still the schema's to refuse.
  assert.deepEqual(where(pkg({ triggers: ['github'] })), [['/triggers/0', 'package-shape']])
  assert.deepEqual(where(pkg({ triggers: { intake: 'github' } })), [['/triggers', 'package-shape']])
})

test('one hook under both names of a renamed repository is a trigger twice', () => {
  const triggers = (...repos) => pkg({ triggers: repos.map((repo) => ({ hook: 'github', repo, events: ['a'] })) })
  assert.deepEqual(triggers('meshersh/mesher-hooks', 'Meshersh/Mesher-Intakes').violations.map(describeViolation), [
    '/triggers/1/hook: github of Meshersh/Mesher-Intakes is a trigger twice: list its events once [package-trigger]',
  ])
  assert.deepEqual(where(triggers('meshersh/mesher-intakes', 'meshersh/mesher-hooks')), [['/triggers/1/hook', 'package-trigger']])
  assert.equal(triggers('meshersh/mesher-hooks', 'acme/mesher-intakes').ok, true)
})

test('the package and its manifest agree', () => {
  const workflow = pkg().workflow
  assert.deepEqual(packageAgainstSpec(workflow, specDoc()), { violations: [], warnings: [] })
  assert.deepEqual(packageAgainstSpec(workflow, specDoc({ uses: undefined })), { violations: [], warnings: [] })
  assert.ok(BUILT_IN_CONNECTORS.has('time'))
  const broken = (spec, overrides = {}) => packageAgainstSpec(pkg(overrides).workflow, specDoc(spec)).violations.map(describeViolation)
  assert.deepEqual(broken({ uses: ['github', 'gmail', 'cron'] }), [
    "/connectors: the manifest's workflow.uses/0 is github, which is neither listed here (directly or as an option) nor built in (cron, workflows, time, math, hash, strings, slices, manage) [package-uses]",
    "/connectors: the manifest's workflow.uses/1 is gmail, which is neither listed here (directly or as an option) nor built in (cron, workflows, time, math, hash, strings, slices, manage) [package-uses]",
  ])
  const undeclared = `${PATH}: the choice "llm" is kept at /llm/provider, which "workflow.settings" does not declare.`
  assert.deepEqual(packageAgainstSpec(pkg({ settingsExample: undefined }).workflow, specDoc({ settings: undefined })), { violations: [], warnings: [undeclared] })
  assert.deepEqual(packageAgainstSpec(pkg({ settingsExample: undefined }).workflow, specDoc({ settings: { type: 'object', properties: { llm: {} } } })), { violations: [], warnings: [undeclared] })
  assert.deepEqual(broken({ settings: undefined, uses: [] }, { connectors: [], settingsExample: { a: 1 } }), ['/settingsExample: the manifest declares no workflow.settings for it to fit [package-settings-example]'])
  assert.deepEqual(broken({}, { settingsExample: { llm: {} } }), ['/settingsExample/llm: "provider" is required [package-settings-example]'])
  assert.deepEqual(broken({}, { settingsExample: { llm: { provider: 'anthropic' }, repos: { a: { workspaceId: 'short' } } } }), [
    '/settingsExample/repos/a/workspaceId: must have at least 11 characters [package-settings-example]',
  ])
  const offChoice = specDoc()
  offChoice.settings.properties.llm.properties.provider = { type: 'string' }
  assert.deepEqual(packageAgainstSpec(pkg({ settingsExample: { llm: { provider: 'mistral' } } }).workflow, offChoice).violations.map(describeViolation), [
    '/connectors/2/setting: the settings example has "mistral" at /llm/provider, not one of the options (anthropic, openai) [package-choice-setting]',
  ])
  // Without a settings schema, the choices it sets are still checked.
  assert.deepEqual(broken({ settings: undefined }, { settingsExample: { llm: { provider: 'mistral' } } }), [
    '/settingsExample: the manifest declares no workflow.settings for it to fit [package-settings-example]',
    '/connectors/2/setting: the settings example has "mistral" at /llm/provider, not one of the options (anthropic, openai) [package-choice-setting]',
  ])
  assert.deepEqual(broken({}, { schedules: [{ title: 't', schedule: '@daily', input: [] }] }), ['/schedules/0/input: must be object, not array [package-schedule-input]'])
  assert.deepEqual(packageAgainstSpec(pkg({ settingsExample: undefined, schedules: [{ title: 't', schedule: '@daily' }] }).workflow, specDoc()), { violations: [], warnings: [] })
  assert.deepEqual(packageAgainstSpec(pkg({ schedules: [{ title: 't', schedule: '@daily', input: 1 }] }).workflow, specDoc({ input: undefined })), { violations: [], warnings: [] })
  const loose = specDoc({ input: { type: 'object', dependentRequired: {} } })
  assert.deepEqual(packageAgainstSpec(pkg().workflow, loose), {
    violations: [],
    warnings: [`${PATH}: schedules/0 "input" was checked without dependentRequired, which the catalog does not check.`],
  })
})
