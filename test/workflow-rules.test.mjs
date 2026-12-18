// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/workflow-rules.mjs: the index, the package (§2), the
 * manifest's `workflow` block and its settings (§1), cron, and the JSON
 * Schema checks a workflow's input and settings get.
 */

import assert from 'node:assert/strict'
import test from 'node:test'

import {
  BUILT_IN_CONNECTORS,
  cronProblem,
  declaresSetting,
  isTimeZone,
  jsonObject,
  packageAgainstSpec,
  packagePath,
  parseWorkflowFile,
  parseWorkflowIndex,
  pointerSegments,
  schemaErrors,
  settingsSchemaProblem,
  valueAt,
  workflowSpecProblem,
} from '../scripts/workflow-rules.mjs'
import { packageDoc, specDoc } from './fixtures/workflows.mjs'

const PATH = 'workflows/pr-ci-loop/workflow.json'
const index = (doc) => parseWorkflowIndex(JSON.stringify(doc))
const pkg = (overrides) => parseWorkflowFile(JSON.stringify(packageDoc(overrides)), { path: PATH })
const reason = (overrides) => pkg(overrides).reason

test('an index lists its packages in path order', () => {
  const listed = index({ $schema: 'x', manifestVersion: 1, workflows: [{ package: 'a/workflow.json' }, { package: 'workflow.json' }] })
  assert.deepEqual(listed, { ok: true, workflows: ['a/workflow.json', 'workflow.json'] })
})

test('an index that breaks a rule lists nothing, and says why', () => {
  assert.equal(parseWorkflowIndex(null).reason, 'No mesher-workflows.json in this repository.')
  assert.match(parseWorkflowIndex('{').reason, /^mesher-workflows\.json is not valid JSON/)
  assert.equal(parseWorkflowIndex('[]').reason, 'mesher-workflows.json must be a JSON object.')
  const bad = (doc) => index(doc).reason.replace('mesher-workflows.json: ', '')
  assert.equal(bad({ manifestVersion: 1, workflows: [], extra: 1 }), 'holds only "$schema", "manifestVersion" and "workflows", not "extra".')
  assert.equal(bad({ $schema: 1, manifestVersion: 1 }), '"$schema" must be a string.')
  assert.equal(bad({ manifestVersion: 2 }), '"manifestVersion" must be 1.')
  assert.match(bad({ manifestVersion: 1, workflows: [] }), /^"workflows" lists each workflow/)
  assert.equal(bad({ manifestVersion: 1, workflows: Array(1001).fill({ package: 'workflow.json' }) }), 'lists 1001 workflows, at most 1000 are allowed.')
  assert.match(bad({ manifestVersion: 1, workflows: [{ manifest: 'workflow.json' }] }), /^each workflow is/)
  assert.match(bad({ manifestVersion: 1, workflows: [{ package: '../workflow.json' }] }), /no empty, "\." or "\.\." segment/)
  assert.equal(bad({ manifestVersion: 1, workflows: [{ package: 'a/manifest.json' }] }), '"a/manifest.json" is not a workflow.json.')
  assert.equal(
    bad({ manifestVersion: 1, workflows: [{ package: 'b/workflow.json' }, { package: 'a/workflow.json' }] }),
    '"a/workflow.json" is listed twice or out of path order.',
  )
})

test('a package names its files relative to itself, never above it', () => {
  assert.deepEqual(packagePath('examples/x.json', PATH, ['.json']), { ok: true, path: 'workflows/pr-ci-loop/examples/x.json' })
  assert.deepEqual(packagePath('README.md', 'workflow.json', ['.md']), { ok: true, path: 'README.md' })
  assert.match(packagePath('', PATH, ['.md']).reason, /^"" is not a path: 1 to 256/)
  assert.match(packagePath(7, PATH, ['.md']).reason, /^"7" is not a path/)
  assert.match(packagePath(undefined, PATH, ['.md']).reason, /^"null" is not a path/)
  assert.match(packagePath('../x.md', PATH, ['.md']).reason, /no empty, "\." or "\.\." segment/)
  assert.match(packagePath('a//x.md', PATH, ['.md']).reason, /no empty/)
  assert.match(packagePath('./x.md', PATH, ['.md']).reason, /no empty/)
  assert.equal(packagePath('x.txt', PATH, ['.svg', '.png']).reason, '"x.txt" must end in .svg or .png.')
})

test('pointers name keys in settings', () => {
  assert.deepEqual(pointerSegments('/llm/provider'), ['llm', 'provider'])
  assert.deepEqual(pointerSegments('/repos/acme~1api/x~0y'), ['repos', 'acme/api', 'x~y'])
  for (const bad of ['', 'llm', '/', '/a//b', 7, `/${'a'.repeat(300)}`]) assert.equal(pointerSegments(bad), null)
  assert.equal(valueAt({ a: { b: 1 } }, ['a', 'b']), 1)
  assert.equal(valueAt({ a: 1 }, ['a', 'b']), undefined)
  assert.equal(valueAt({}, ['a']), undefined)
})

test('a schedule is the cron mesher reads', () => {
  for (const ok of ['0 9 * * mon-fri', '*/15 * * * *', '@daily', ' @hourly ', '0 0 1,15 jan-jun/2 *', '0 0 31 * *', '0 0 29 2 *', '0 0 30 2 mon', '5 4 * * 7', '0 22 * * 1-5/2']) {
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
  const errors = (schema, value) => schemaErrors(schema, value).errors
  assert.deepEqual(errors({ type: 'object' }, {}), [])
  assert.deepEqual(errors({ type: 'number' }, 3), [])
  assert.deepEqual(errors({ type: ['string', 'null'] }, null), [])
  assert.deepEqual(errors({ type: 'integer' }, 1.5), ['/: must be integer, not number'])
  assert.deepEqual(errors({ type: 'array' }, {}), ['/: must be array, not object'])
  assert.deepEqual(errors({ enum: [{ a: 1, b: 2 }] }, { b: 2, a: 1 }), [])
  assert.deepEqual(errors({ enum: ['a'] }, 'b'), ['/: must be one of ["a"]'])
  assert.deepEqual(errors({ const: [1] }, [2]), ['/: must be [1]'])
  assert.deepEqual(errors(true, 1), [])
  assert.deepEqual(errors(false, 1), ['/: no value is allowed here'])
})

test('JSON Schema: strings, numbers and arrays', () => {
  const errors = (schema, value) => schemaErrors(schema, value).errors
  assert.deepEqual(errors({ minLength: 2, maxLength: 3, pattern: '^a' }, 'abcd'), ['/: must have at most 3 characters'])
  assert.deepEqual(errors({ minLength: 2, pattern: '^a' }, 'b'), ['/: must have at least 2 characters', '/: must match "^a"'])
  assert.deepEqual(errors({ pattern: '(' }, 'x'), ['/: must match "("'])
  assert.deepEqual(errors({ minimum: 1, maximum: 2 }, 0), ['/: must be at least 1'])
  assert.deepEqual(errors({ maximum: 2 }, 3), ['/: must be at most 2'])
  assert.deepEqual(errors({ exclusiveMinimum: 1, exclusiveMaximum: 3, multipleOf: 2 }, 3), ['/: must be under 3', '/: must be a multiple of 2'])
  assert.deepEqual(errors({ exclusiveMinimum: 1 }, 1), ['/: must be over 1'])
  assert.deepEqual(errors({ minItems: 2 }, [1]), ['/: must have at least 2 items'])
  assert.deepEqual(errors({ maxItems: 1, uniqueItems: true }, [1, 1]), ['/: must have at most 1 items', '/: must not repeat an item'])
  assert.deepEqual(errors({ prefixItems: [{ type: 'string' }], items: { type: 'number' } }, ['a', 1, 'b']), ['/2: must be number, not string'])
  assert.deepEqual(errors({ prefixItems: [{ type: 'string' }, { type: 'string' }] }, ['a']), [])
  assert.deepEqual(errors({ contains: { const: 2 } }, [1]), ['/: has no item that matches "contains"'])
  assert.deepEqual(errors({ contains: { const: 2 } }, [2]), [])
})

test('JSON Schema: objects', () => {
  const errors = (schema, value) => schemaErrors(schema, value).errors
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
    '/b~1c is required',
    '/a: must be string, not number',
    '/x-y: must be number, not string',
    '/long: must have at most 3 characters',
    '/long is not allowed',
  ])
  assert.deepEqual(errors({ minProperties: 1 }, {}), ['/: must have at least 1 properties'])
  assert.deepEqual(errors({ additionalProperties: { type: 'number' } }, { a: 'x' }), ['/a: must be number, not string'])
})

test('JSON Schema: combinations and references', () => {
  const errors = (schema, value) => schemaErrors(schema, value).errors
  const defs = { $defs: { name: { type: 'string' } }, definitions: { n: { type: 'number' } } }
  assert.deepEqual(errors({ ...defs, $ref: '#/$defs/name' }, 1), ['/: must be string, not number'])
  assert.deepEqual(errors({ ...defs, anyOf: [{ $ref: '#/$defs/name' }, { $ref: '#/definitions/n' }] }, true), ['/: matches none of "anyOf"'])
  assert.deepEqual(errors({ ...defs, anyOf: [{ $ref: '#/$defs/name' }, true] }, 1), [])
  assert.deepEqual(errors({ oneOf: [{ type: 'number' }, { type: 'integer' }] }, 1), ['/: matches 2 of "oneOf", not exactly one'])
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
  let deep = { type: 'number' }
  for (let i = 0; i < 40; i += 1) deep = { allOf: [deep] }
  assert.deepEqual(schemaErrors(deep, 'x').unchecked, ['(depth)'])
})

test('settings hold no secrets, and are the schema of an object', () => {
  assert.equal(settingsSchemaProblem(specDoc().settings), null)
  assert.equal(settingsSchemaProblem([]), 'settings must be a JSON Schema object')
  assert.equal(settingsSchemaProblem({ type: 'object', description: 'x'.repeat(33 * 1024) }), 'settings is over 32768 bytes')
  assert.equal(settingsSchemaProblem({ type: 'array' }), 'settings must be the schema of an object ("type": "object")')
  assert.match(settingsSchemaProblem({ type: 'object', properties: { a: { writeOnly: true } } }), /^settings\/properties\/a: settings hold no secrets, so nothing is "writeOnly"/)
  assert.match(settingsSchemaProblem({ type: 'object', $defs: { k: { format: 'password' } } }), /^settings\/\$defs\/k: settings hold no secrets, so no "format": "password"/)
  assert.match(settingsSchemaProblem({ type: 'object', properties: { apiToken: {} } }), /the property "apiToken" looks like a credential/)
  assert.match(settingsSchemaProblem({ type: 'object', items: { properties: { clientSecret: {} } } }), /^settings\/items: the property "clientSecret"/)
  assert.match(settingsSchemaProblem({ type: 'object', required: ['Password'] }), /the property "Password"/)
  assert.match(settingsSchemaProblem({ type: 'object', anyOf: [{ required: [1, 'token'] }] }), /^settings\/anyOf\/0: the property "token"/)
  assert.equal(declaresSetting(specDoc().settings, ['llm', 'provider']), true)
  assert.equal(declaresSetting(specDoc().settings, ['llm', 'model']), false)
  assert.equal(declaresSetting({ type: 'object' }, ['llm']), false)
})

test("a manifest's workflow block holds to mesher-manifest's checks", () => {
  assert.equal(workflowSpecProblem(specDoc()), null)
  assert.equal(workflowSpecProblem(specDoc({ input: undefined, uses: undefined, settings: undefined })), null)
  assert.equal(workflowSpecProblem(specDoc({ input: true })), null)
  const problem = (overrides) => workflowSpecProblem(specDoc(overrides))
  assert.equal(workflowSpecProblem(undefined), 'the manifest has no "workflow" block, so it is not a workflow')
  assert.equal(problem({ graph: 1 }), '"workflow" holds no "graph"')
  assert.equal(problem({ start: 1 }), '"workflow.start" names the first step')
  assert.equal(problem({ input: 'x' }), '"workflow.input" is a JSON Schema')
  assert.equal(problem({ steps: [] }), 'a workflow has 1 to 64 steps')
  assert.equal(problem({ steps: 'x' }), 'a workflow has 1 to 64 steps')
  assert.equal(problem({ steps: [1] }), 'workflow.steps/0 must be an object')
  assert.equal(problem({ steps: [{ name: 'a', after: [] }] }), 'workflow.steps/0 holds no "after"')
  assert.match(problem({ steps: [{ name: 'Read' }] }), /^workflow\.steps\/0: "Read" is not a step name/)
  assert.match(problem({ steps: [{}] }), /^workflow\.steps\/0: null is not a step name/)
  assert.match(problem({ steps: [{ name: `a${'b'.repeat(64)}` }] }), /is not a step name/)
  assert.equal(problem({ steps: [{ name: 'a' }, { name: 'a' }] }), 'two steps are called a')
  assert.equal(problem({ steps: [{ name: 'read_logs', retries: 4 }] }), 'read_logs makes a failed call again 4 times; at most 3')
  assert.equal(problem({ steps: [{ name: 'read_logs', retries: 'x' }] }), 'read_logs makes a failed call again "x" times; at most 3')
  assert.equal(problem({ steps: [{ name: 'read_logs', ok: 'b' }] }), 'read_logs: "ok" lists step names')
  assert.equal(problem({ steps: [{ name: 'read_logs', err: [1] }] }), 'read_logs: "err" lists step names')
  assert.equal(problem({ steps: [{ name: 'read_logs', err: ['gone'] }] }), 'read_logs leads to gone, which is not declared')
  assert.equal(problem({ start: 'begin' }), 'the start step "begin" is not declared')
  assert.equal(problem({ uses: 'github' }), '"workflow.uses" lists connector names')
  assert.equal(problem({ uses: Array.from({ length: 33 }, (_, i) => `c${i}`) }), 'a workflow names at most 32 connectors it uses, not 33')
  assert.equal(problem({ uses: ['Not An Id'] }), '"workflow.uses": "Not An Id" is not a connector name')
  assert.equal(problem({ uses: ['gmail', 'gmail'] }), '"workflow.uses": gmail is named twice')
  assert.equal(problem({ settings: { type: 'string' } }), 'settings must be the schema of an object ("type": "object")')
})

test('a valid package is read with its paths from the root and its connectors in order', () => {
  const read = pkg()
  assert.equal(read.ok, true)
  const { workflow } = read
  assert.equal(workflow.manifest, 'workflows/pr-ci-loop/manifest.json')
  assert.equal(workflow.readme, 'workflows/pr-ci-loop/README.md')
  assert.equal(workflow.icon, 'workflows/pr-ci-loop/icon.svg')
  assert.deepEqual(workflow.examples, [{ title: 'A failed Actions run', input: 'workflows/pr-ci-loop/examples/ci-failed.json' }])
  assert.deepEqual(workflow.entries.map((entry) => entry.name ?? entry.choice), ['github-actions', 'agentrq', 'llm'])
  assert.deepEqual(workflow.choices[0].segments, ['llm', 'provider'])
  assert.deepEqual(workflow.schedules, [{ title: 'Every weekday', schedule: '0 9 * * mon-fri', timeZone: 'Europe/Istanbul', input: { repo: 'acme/api' } }])
  const bare = pkg({ connectors: undefined, triggers: undefined, schedules: undefined, examples: undefined, settingsExample: undefined, $schema: undefined })
  assert.deepEqual([bare.workflow.entries, bare.workflow.triggers, bare.workflow.schedules, bare.workflow.examples], [[], [], [], []])
  assert.equal('settingsExample' in bare.workflow, false)
  const optional = pkg({
    connectors: [{ name: 'discord', repo: 'meshersh/mesher-connectors', why: 'Posts it', optional: true }],
    triggers: [{ hook: 'buildkite', repo: 'meshersh/mesher-hooks', events: ['build.failed'], optional: true }],
    schedules: [{ title: 'Nightly', schedule: '@daily', optional: true }],
  })
  assert.equal(optional.workflow.connectors[0].optional, true)
  assert.equal(optional.workflow.triggers[0].optional, true)
  assert.deepEqual(optional.workflow.schedules, [{ title: 'Nightly', schedule: '@daily', optional: true }])
})

test('a package file that is not one is refused', () => {
  assert.equal(parseWorkflowFile(null, { path: PATH }).reason, `No ${PATH} in this repository.`)
  assert.equal(parseWorkflowFile(' '.repeat(256 * 1024 + 1)).reason, 'workflow.json has 262145 bytes, at most 262144.')
  assert.deepEqual(jsonObject('[]', 'x.json'), { ok: false, reason: 'x.json must be a JSON object.' })
})

test('every rule of the package, broken, says which', () => {
  const cases = [
    [{ extra: 1 }, 'a workflow.json holds no "extra"'],
    [{ $schema: 1 }, '"$schema" must be a string'],
    [{ manifestVersion: 2 }, '"manifestVersion" must be 1'],
    [{ name: 'PR' }, '"PR" is not a workflow name'],
    [{ name: undefined }, 'null is not a workflow name'],
    [{ manifest: '../manifest.json' }, '"manifest": "../manifest.json" is not a path relative to the package'],
    [{ title: '' }, '"title" is 1 to 80 characters'],
    [{ title: 'x'.repeat(81) }, '"title" is 1 to 80 characters'],
    [{ title: 'a\nb' }, '"title" is 1 to 80 characters'],
    [{ summary: ' ' }, '"summary" says what the workflow does'],
    [{ readme: 'README.txt' }, '"readme": "README.txt" must end in .md'],
    [{ icon: 'icon.gif' }, '"icon": "icon.gif" must end in .svg or .png'],
    [{ group: 'nope' }, '"nope" is not a group'],
    [{ connectors: {} }, '"connectors" must be an array'],
    [{ connectors: Array(33).fill({}) }, 'lists 33 connectors, at most 32'],
    [{ connectors: [1] }, 'connectors/0 must be an object'],
    [{ connectors: [{ name: 'a', repo: 'o/r', why: 'x', kind: 1 }] }, 'connectors/0: a connector holds no "kind"'],
    [{ connectors: [{ choice: 'llm', name: 'a' }] }, 'connectors/0: a choice holds no "name"'],
    [{ connectors: [{ name: 'a', repo: 'o/r' }] }, 'connectors/0: "why" says, in 1 to 512 bytes'],
    [{ connectors: [{ name: 'A', repo: 'o/r', why: 'x' }] }, 'connectors/0: "A" is not a connector name'],
    [{ connectors: [{ repo: 'o/r', why: 'x' }] }, 'connectors/0: null is not a connector name'],
    [{ connectors: [{ name: 'a', repo: 'o', why: 'x' }] }, 'connectors/0: "repo" is the GitHub repository that publishes a'],
    [{ connectors: [{ name: 'a', repo: 'o/r', why: 'x', optional: 'yes' }] }, 'connectors/0: "optional" is true or false'],
    [{ connectors: [{ choice: 'LLM', setting: '/a', why: 'x', options: [] }] }, 'connectors/0: "choice" "LLM" is a name'],
    [{ connectors: [{ choice: 1, setting: '/a', why: 'x', options: [] }] }, 'connectors/0: "choice" 1 is a name'],
    [{ connectors: [{ choice: 'llm', setting: 'llm', why: 'x', options: [] }] }, 'connectors/0: "setting" is the JSON pointer'],
    [{ connectors: [{ choice: 'llm', setting: '/llm', why: 'x', options: [{}] }] }, 'connectors/0: "options" lists 2 to 8 connectors'],
    [{ connectors: [{ choice: 'llm', setting: '/llm', why: 'x' }] }, 'connectors/0: "options" lists 2 to 8 connectors'],
    [{ connectors: [{ choice: 'llm', setting: '/llm', why: 'x', options: [1, 2] }] }, 'connectors/0/options/0 must be an object'],
    [{ connectors: [{ choice: 'llm', setting: '/llm', why: 'x', options: [{ name: 'a', repo: 'o/r', why: 'x' }, {}] }] }, 'connectors/0/options/0: an option holds only "name" and "repo", not "why"'],
    [{ connectors: [{ choice: 'llm', setting: '/llm', why: 'x', options: [{ name: 'a', repo: 'o/r' }, { name: 'b' }] }] }, 'connectors/0/options/1: "repo" is the GitHub repository'],
    [
      { connectors: [{ choice: 'llm', setting: '/a', why: 'x', options: [{ name: 'a', repo: 'o/r' }, { name: 'b', repo: 'o/r' }] }, { choice: 'llm', setting: '/b', why: 'x', options: [{ name: 'c', repo: 'o/r' }, { name: 'd', repo: 'o/r' }] }] },
      'connectors/1: the choice "llm" is declared twice',
    ],
    [
      { connectors: [{ choice: 'a', setting: '/a', why: 'x', options: [{ name: 'a', repo: 'o/r' }, { name: 'b', repo: 'o/r' }] }, { choice: 'b', setting: '/a', why: 'x', options: [{ name: 'c', repo: 'o/r' }, { name: 'd', repo: 'o/r' }] }] },
      'connectors/1: another choice is kept at /a',
    ],
    [{ connectors: [{ name: 'a', repo: 'o/r', why: 'x' }, { choice: 'b', setting: '/b', why: 'x', options: [{ name: 'a', repo: 'o/r' }, { name: 'b', repo: 'o/r' }] }] }, 'connectors/1: a is listed twice'],
    [{ triggers: {} }, '"triggers" must be an array'],
    [{ triggers: Array(9).fill({}) }, 'lists 9 triggers, at most 8'],
    [{ triggers: [1] }, 'triggers/0 must be an object'],
    [{ triggers: [{ hook: 'github', on: 1 }] }, 'triggers/0: a trigger holds no "on"'],
    [{ triggers: [{ hook: 'GitHub' }] }, 'triggers/0: "GitHub" is not a hook name'],
    [{ triggers: [{}] }, 'triggers/0: null is not a hook name'],
    [{ triggers: [{ hook: 'github', repo: 'x' }] }, 'triggers/0: "repo" is the GitHub repository that publishes the hook github'],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: [] }] }, 'triggers/0: "events" lists 1 to 8'],
    [{ triggers: [{ hook: 'github', repo: 'o/r' }] }, 'triggers/0: "events" lists 1 to 8'],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: ['CI'] }] }, 'triggers/0: "CI" is not an event name'],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: ['a', 'a'] }] }, 'triggers/0: "events" names an event twice'],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: ['a'], optional: 1 }] }, 'triggers/0: "optional" is true or false'],
    [{ triggers: [{ hook: 'github', repo: 'o/r', events: ['a'] }, { hook: 'github', repo: 'O/R', events: ['b'] }] }, 'triggers/1: the hook github of O/R is listed twice'],
    [{ schedules: {} }, '"schedules" must be an array'],
    [{ schedules: Array(9).fill({}) }, 'lists 9 schedules, at most 8'],
    [{ schedules: [1] }, 'schedules/0 must be an object'],
    [{ schedules: [{ cron: 1 }] }, 'schedules/0: a schedule holds no "cron"'],
    [{ schedules: [{ schedule: '@daily' }] }, 'schedules/0: "title" is 1 to 80 characters'],
    [{ schedules: [{ title: 't', schedule: '@often' }] }, 'schedules/0: "schedule": @often: not a known macro'],
    [{ schedules: [{ title: 't', schedule: '@daily', timeZone: 'Mars/Olympus' }] }, 'schedules/0: "Mars/Olympus" is not a time zone'],
    [{ schedules: [{ title: 't', schedule: '@daily', input: 'x'.repeat(64 * 1024) }] }, 'schedules/0: "input" is over 65536 bytes'],
    [{ schedules: [{ title: 't', schedule: '@daily', optional: 'no' }] }, 'schedules/0: "optional" is true or false'],
    [{ settingsExample: [] }, '"settingsExample" is an object'],
    [{ settingsExample: { a: 'x'.repeat(64 * 1024) } }, '"settingsExample" is over 65536 bytes'],
    [{ examples: {} }, '"examples" must be an array'],
    [{ examples: Array(9).fill({}) }, 'lists 9 examples, at most 8'],
    [{ examples: [1] }, 'examples/0 must be an object'],
    [{ examples: [{ title: 't', input: 'a.json', output: 1 }] }, 'examples/0: an example holds only "title" and "input", not "output"'],
    [{ examples: [{ input: 'a.json' }] }, 'examples/0: "title" is 1 to 80 characters'],
    [{ examples: [{ title: 't', input: 'a.yaml' }] }, 'examples/0: "input": "a.yaml" must end in .json.'],
  ]
  for (const [overrides, expected] of cases) {
    const got = reason(overrides)
    assert.ok(got?.startsWith(`${PATH}: ${expected}`), `${JSON.stringify(overrides).slice(0, 80)}: ${got}`)
  }
})

test('the package and its manifest agree', () => {
  const workflow = pkg().workflow
  assert.deepEqual(packageAgainstSpec(workflow, specDoc()), { warnings: [] })
  assert.ok(BUILT_IN_CONNECTORS.has('time'))
  const problem = (spec, overrides = {}) => packageAgainstSpec(pkg(overrides).workflow, specDoc(spec)).problem
  assert.equal(problem({ uses: ['github', 'gmail', 'cron'] }), 'the workflow uses github, gmail, which "connectors" does not list')
  assert.equal(problem({ settings: undefined }, { settingsExample: undefined }), 'the choice "llm" is kept at /llm/provider, but the manifest declares no "workflow.settings"')
  assert.equal(problem({ settings: { type: 'object', properties: { llm: {} } } }), 'the choice "llm" is kept at /llm/provider, which "workflow.settings" does not declare')
  assert.equal(problem({ settings: undefined, uses: [] }, { connectors: [], settingsExample: { a: 1 } }), '"settingsExample" is given, but the manifest declares no "workflow.settings"')
  assert.equal(problem({}, { settingsExample: { llm: {} } }), '"settingsExample" does not hold to its schema: /llm/provider is required')
  assert.equal(problem({}, { settingsExample: { llm: { provider: 'anthropic' }, repos: { a: { workspaceId: 'short' } } } }), '"settingsExample" does not hold to its schema: /repos/a/workspaceId: must have at least 11 characters')
  const offChoice = specDoc()
  offChoice.settings.properties.llm.properties.provider = { type: 'string' }
  assert.equal(packageAgainstSpec(pkg({ settingsExample: { llm: { provider: 'mistral' } } }).workflow, offChoice).problem, '"settingsExample" picks "mistral" at /llm/provider, not an option of the choice "llm"')
  assert.equal(problem({}, { schedules: [{ title: 't', schedule: '@daily' }] }), 'schedules/0 "input" does not hold to its schema: /: must be object, not null')
  assert.deepEqual(packageAgainstSpec(pkg({ settingsExample: undefined }).workflow, specDoc()), { warnings: [] })
  assert.deepEqual(packageAgainstSpec(pkg({ schedules: [{ title: 't', schedule: '@daily' }] }).workflow, specDoc({ input: undefined })), { warnings: [] })
  const loose = specDoc({ input: { type: 'object', dependentRequired: {} } })
  assert.deepEqual(packageAgainstSpec(pkg().workflow, loose), {
    warnings: [`${PATH}: schedules/0 "input" was checked without dependentRequired, which the catalog does not check.`],
  })
})
