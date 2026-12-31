// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * Tests for scripts/hook-rules.mjs: a hooks repository's `mesher-hooks.json`
 * and each `hook.json`, held to mesher's `HookManifest::check`, in its words but for "intake".
 */

import assert from 'node:assert/strict'
import test from 'node:test'

import { hookDoc } from './fixtures/hooks.mjs'
import {
  HOOK_FILE_MAX_BYTES,
  HOOK_INDEX_FILE,
  HOOK_INDEX_MAX,
  INDEX_FILES,
  INTAKE_INDEX_FILE,
  MAX_EVENTS,
  MAX_HANDSHAKE_KEYS,
  MAX_INPUTS,
  MAX_STEPS,
  MAX_TEMPLATE,
  handshakeProblem,
  hookIconProblem,
  hookProblem,
  layoutPaths,
  parseHookFile,
  parseHookIndex,
} from '../scripts/hook-rules.mjs'

const secret = hookDoc().inputs[0]

const index = (hooks, extra = {}) => JSON.stringify({ manifestVersion: 1, hooks: hooks.map((manifest) => ({ manifest })), ...extra })

test('an index lists hook.json paths in path order', () => {
  assert.deepEqual(parseHookIndex(index(['hooks/a/hook.json', 'hooks/b/hook.json'])), { ok: true, hooks: ['hooks/a/hook.json', 'hooks/b/hook.json'] })
  const reason = (source) => parseHookIndex(source).reason
  assert.equal(reason(null), 'No mesher-hooks.json in this repository.')
  assert.match(reason('{'), /^mesher-hooks\.json is not valid JSON: /)
  assert.equal(reason('[]'), 'mesher-hooks.json must be a JSON object.')
  assert.equal(reason(index(['hooks/a/hook.json'], { group: 'x' })), 'mesher-hooks.json: holds only "manifestVersion" and "hooks", not "group".')
  assert.equal(reason(JSON.stringify({ manifestVersion: 2, hooks: [] })), 'mesher-hooks.json: "manifestVersion" must be 1.')
  assert.match(reason(index([])), /"hooks" lists each intake as \{ "manifest": "intakes\/<name>\/intake\.json" \}, at least one\.$/)
  assert.match(reason(JSON.stringify({ manifestVersion: 1, hooks: 'x' })), /at least one/)
  const many = Array.from({ length: HOOK_INDEX_MAX + 1 }, (_, i) => `hooks/h${String(i).padStart(4, '0')}/hook.json`)
  assert.equal(reason(index(many)), 'mesher-hooks.json: lists 1001 intakes, at most 1000 are allowed.')
  assert.match(reason(JSON.stringify({ manifestVersion: 1, hooks: [{ manifest: 'hooks/a/hook.json', x: 1 }] })), /each intake is \{ "manifest": "<path>\/intake\.json" \} and nothing else\./)
  assert.match(reason(JSON.stringify({ manifestVersion: 1, hooks: ['hooks/a/hook.json'] })), /and nothing else/)
  assert.match(reason(index(['../a/hook.json'])), /no empty, "\." or "\.\." segment/)
  assert.equal(reason(index(['hooks/a/manifest.json'])), 'mesher-hooks.json: "hooks/a/manifest.json" is not an intake.json or a hook.json.')
  assert.equal(reason(index(['hooks/b/hook.json', 'hooks/a/hook.json'])), 'mesher-hooks.json: "hooks/a/hook.json" is listed twice or out of path order.')
  assert.match(reason(index(['hooks/a/hook.json', 'hooks/a/hook.json'])), /listed twice/)
})

test('an index under either name lists files under either name, by its own key', () => {
  const read = (file, doc) => parseHookIndex(JSON.stringify({ manifestVersion: 1, ...doc }), { file })
  const paths = ['hooks/a/hook.json', 'intakes/b/intake.json']
  const listed = paths.map((manifest) => ({ manifest }))
  assert.deepEqual(INDEX_FILES, ['mesher-intakes.json', 'mesher-hooks.json'])
  assert.deepEqual(read(INTAKE_INDEX_FILE, { intakes: listed }), { ok: true, hooks: paths })
  assert.deepEqual(read(HOOK_INDEX_FILE, { hooks: listed }), { ok: true, hooks: paths })
  assert.equal(read(INTAKE_INDEX_FILE, { hooks: listed }).reason, 'mesher-intakes.json: holds only "manifestVersion" and "intakes", not "hooks".')
  assert.equal(read(HOOK_INDEX_FILE, { intakes: listed }).reason, 'mesher-hooks.json: holds only "manifestVersion" and "hooks", not "intakes".')
  assert.match(read(INTAKE_INDEX_FILE, { intakes: [] }).reason, /^mesher-intakes\.json: "intakes" lists each intake as/)
  for (const path of ['intake.json', 'intakes/a/my-intake.json']) {
    assert.equal(read(INTAKE_INDEX_FILE, { intakes: [{ manifest: path }] }).reason, `mesher-intakes.json: "${path}" is not an intake.json or a hook.json.`)
  }
})

test('a path is looked for in the other layout too, the listed one first', () => {
  assert.deepEqual(layoutPaths('intakes/a/intake.json'), ['intakes/a/intake.json', 'hooks/a/hook.json', 'intakes/a/hook.json', 'hooks/a/intake.json'])
  assert.deepEqual(layoutPaths('hooks/a/hook.json'), ['hooks/a/hook.json', 'intakes/a/intake.json', 'hooks/a/intake.json', 'intakes/a/hook.json'])
  // Only the outer directory is the layout's: an intake may be called "hooks".
  assert.deepEqual(layoutPaths('pkg/hooks/hooks/hook.json')[1], 'pkg/intakes/hooks/intake.json')
  assert.deepEqual(layoutPaths('a/hook.json'), ['a/hook.json', 'a/intake.json'])
})

test('an intake.json has its icon next to it, as a hook.json does', () => {
  const parsed = parseHookFile(JSON.stringify(hookDoc()), { path: 'intakes/demo/intake.json' })
  assert.equal(parsed.hook.file, 'intakes/demo/intake.json')
  assert.equal(parsed.hook.icon, 'intakes/demo/icon.svg')
})

test('a hook.json is read into the row the catalog shows', () => {
  const labels = { name: 'labels', label: 'Labels', placeholder: 'bug, p1', type: 'array', items: 'string' }
  const token = { name: 'token', type: 'string', secret: true, fromProvider: true }
  const parsed = parseHookFile(JSON.stringify(hookDoc({ inputs: [secret, labels, token] })), { path: 'hooks/demo/hook.json' })
  assert.deepEqual(parsed, {
    ok: true,
    warnings: [],
    hook: {
      name: 'demo',
      version: '1.0.0',
      description: 'Demo events.',
      group: 'software',
      category: 'developer-tools',
      file: 'hooks/demo/hook.json',
      icon: 'hooks/demo/icon.svg',
      inputs: [
        { name: 'webhookSecret', label: 'Webhook secret', type: 'string', secret: true, required: true },
        // A form needs the placeholder, an array's items and whether the vendor issues a secret.
        labels,
        token,
      ],
      events: [{ name: 'demo.happened', description: 'Something happened.' }],
    },
  })
  const bare = parseHookFile(JSON.stringify(hookDoc({ description: undefined, events: [{ name: 'x' }] })))
  assert.equal(bare.hook.description, '')
  assert.equal(bare.hook.icon, 'icon.svg')
  assert.deepEqual(bare.hook.events, [{ name: 'x' }])
})

test('a hook.json is filed, names its icon file, and holds no other key', () => {
  const reason = (doc) => parseHookFile(typeof doc === 'string' ? doc : JSON.stringify(doc), { path: 'hooks/demo/hook.json' }).reason
  assert.equal(parseHookFile(null, { path: 'hooks/demo/hook.json' }).reason, 'No hooks/demo/hook.json in this repository.')
  assert.equal(reason(hookDoc({ extra: 1 })), 'hooks/demo/hook.json: holds no "extra".')
  assert.match(reason(hookDoc({ group: 'nope' })), /^hooks\/demo\/hook\.json: "nope" is not a group/)
  for (const icon of [undefined, 'icon.gif', '../icon.svg', 'art/icon.svg', '.svg', 'data:image/svg+xml;base64,AA==']) {
    assert.equal(reason(hookDoc({ icon })), 'hooks/demo/hook.json: "icon" is the name of a .svg or .png file next to it, such as "icon.svg".', String(icon))
  }
  assert.equal(parseHookFile(JSON.stringify(hookDoc({ icon: 'logo.png' }))).ok, true)
  assert.equal(reason(hookDoc({ version: '' })), 'hooks/demo/hook.json: version must be 1 to 32 characters.')
})

test('a hook is held to mesher\'s HookManifest::check, word for word', () => {
  const problem = (overrides) => hookProblem(hookDoc(overrides))
  const input = (extra) => ({ inputs: [secret, { name: 'x', type: 'string', ...extra }] })
  const long = 'x'.repeat(513)
  const cases = [
    [{ abiVersion: 2 }, 'abiVersion 2 is not supported; want 1'],
    [{ abiVersion: undefined }, 'abiVersion null is not supported; want 1'],
    [{ name: 'Demo' }, 'name "Demo" must be lowercase letters, digits and -, starting with a letter, at most 64'],
    [{ name: undefined }, 'name null must be lowercase letters, digits and -, starting with a letter, at most 64'],
    [{ version: 'x'.repeat(33) }, 'version must be 1 to 32 characters'],
    [{ version: 1 }, 'version must be 1 to 32 characters'],
    [{ description: 1 }, 'description must be a string'],
    [{ description: long }, 'description is over 512 bytes'],
    [{ inputs: {} }, 'inputs must be an array'],
    [{ events: {} }, 'events must be an array'],
    [{ inputs: Array(MAX_INPUTS + 1).fill(secret) }, 'more than 32 inputs'],
    [{ events: [] }, 'must declare 1 to 64 events'],
    [{ events: undefined }, 'must declare 1 to 64 events'],
    [{ events: Array.from({ length: MAX_EVENTS + 1 }, (_, i) => ({ name: `e${i}` })) }, 'must declare 1 to 64 events'],
    [{ inputs: [secret, 'x'] }, 'each input must be an object.'],
    [input({ size: 1 }), 'an input holds no "size".'],
    [{ inputs: [secret, { name: '1x', type: 'string' }] }, 'input name "1x" must be letters, digits and _, starting with a letter, at most 64'],
    [{ inputs: [secret, { type: 'string' }] }, 'input name null must be letters, digits and _, starting with a letter, at most 64'],
    [input({ label: 1 }), 'input "x": label must be a string'],
    [input({ placeholder: long }), 'input "x": placeholder is over 512 bytes'],
    [input({ type: 'date' }), 'input "x": type is string, number, boolean or array'],
    [input({ required: 'yes' }), 'input "x": required is true or false'],
    [input({ type: 'number', secret: true }), 'input "x": only a string can be secret'],
    [input({ fromProvider: true }), 'input "x": only a secret comes from the provider'],
    [input({ type: 'array' }), 'input "x": an array\'s items must be string or number'],
    [input({ type: 'array', items: 'boolean' }), 'input "x": an array\'s items must be string or number'],
    [input({ items: 'string' }), 'input "x": items is for an array'],
    [{ inputs: [secret, secret] }, 'input "webhookSecret" is declared twice'],
    [{ inputs: [{ ...secret, required: false }] }, 'must declare a required secret input, which the intake checks'],
    [{ inputs: undefined }, 'must declare a required secret input, which the intake checks'],
    [{ events: ['x'] }, 'each event must be an object'],
    [{ events: [{ name: 'x', at: 1 }] }, 'an event holds no "at"'],
    [{ events: [{ name: 'X' }] }, 'event name "X" must be lowercase letters, digits, \'.\', \'_\' and \'-\', starting with a letter, at most 64'],
    [{ events: [{}] }, 'event name null must be lowercase letters, digits, \'.\', \'_\' and \'-\', starting with a letter, at most 64'],
    [{ events: [{ name: 'x' }, { name: 'x' }] }, 'event "x" is declared twice'],
    [{ events: [{ name: 'x', description: 1 }] }, 'event "x": description must be a string'],
    [{ events: [{ name: 'x', description: long }] }, 'event "x": description is over 512 bytes'],
  ]
  for (const [overrides, expected] of cases) assert.equal(problem(overrides), expected, JSON.stringify(overrides).slice(0, 80))
  assert.equal(problem({ inputs: [secret, { name: 'n', type: 'array', items: 'number', fromProvider: false }] }), null)
  assert.equal(problem({ inputs: [{ ...secret, fromProvider: true }], description: undefined }), null)
})

test('a version is counted in bytes, as mesher does, and must name a release tag', () => {
  // 16 two-byte characters: 16 UTF-16 units, 32 bytes; 17 are 34 bytes, over mesher's 32.
  assert.equal(hookProblem(hookDoc({ version: 'é'.repeat(16) })), null)
  assert.equal(hookProblem(hookDoc({ version: 'é'.repeat(17) })), 'version must be 1 to 32 characters')
  const reason = (doc) => parseHookFile(JSON.stringify(doc), { path: 'hooks/demo/hook.json' }).reason
  assert.equal(reason(hookDoc({ version: '1.0.0+build_2-rc' })), undefined)
  assert.equal(
    reason(hookDoc({ version: '1.0/../x' })),
    'hooks/demo/hook.json: version "1.0/../x" cannot name a release tag: letters, digits, \'.\', \'+\', \'_\' and \'-\' only.',
  )
})

test('a hook.json larger than a host reads is not listed', () => {
  const doc = JSON.stringify(hookDoc())
  const padded = doc + ' '.repeat(HOOK_FILE_MAX_BYTES - doc.length)
  assert.equal(parseHookFile(padded).ok, true)
  assert.equal(parseHookFile(`${padded} `).reason, `intake.json has ${HOOK_FILE_MAX_BYTES + 1} bytes, and a host reads at most ${HOOK_FILE_MAX_BYTES}.`)
})

test('an icon must fit the 16 KiB data: URI a hook prints', () => {
  // "data:image/png;base64," is 22 bytes; 12,270 bytes encode to 16,360.
  assert.equal(hookIconProblem('image/png', Buffer.alloc(12270)), null)
  assert.equal(hookIconProblem('image/png', Buffer.alloc(12273)), "as a data: URI it has 16386 bytes, and an intake's icon may have at most 16384")
  // The SVG prefix is 4 bytes longer.
  assert.equal(hookIconProblem('image/svg+xml', Buffer.alloc(12270)), "as a data: URI it has 16386 bytes, and an intake's icon may have at most 16384")
})

const setup = (overrides = {}) => ({
  vendor: 'PagerDuty',
  docs: 'https://docs.pagerduty.com/integrations/webhooks',
  steps: [
    { text: 'Open **Integrations › Generic Webhooks (v3)** and select **New Webhook**.' },
    { text: 'Paste the hook URL as **Webhook URL**.', copy: '{{url}}' },
    { text: 'Under **Event Subscription**, tick these.', events: ['incident.triggered'] },
    { text: 'Save, then paste the **Secret** PagerDuty shows.', input: 'webhookSecret' },
    { text: 'Use this payload.', template: '{ "title": "$EVENT_TITLE" }', language: 'json' },
  ],
  ...overrides,
})

test('a hook.json\'s setup is carried on the row as is, and left off without one', () => {
  const parsed = parseHookFile(JSON.stringify(hookDoc({ setup: setup() })))
  assert.equal(parsed.ok, true)
  assert.deepEqual(parsed.hook.setup, setup())
  assert.equal('setup' in parseHookFile(JSON.stringify(hookDoc())).hook, false)
  const at = (n) => 'x'.repeat(n)
  const edges = setup({
    vendor: 'é'.repeat(32),
    docs: `https://${at(504)}`,
    // Every limit at once, within the 256 KiB a host reads of a hook.json.
    steps: [
      { text: at(512), copy: at(512), events: Array.from({ length: MAX_EVENTS }, (_, i) => String(i).padStart(512, 'x')), template: at(MAX_TEMPLATE), language: 'json' },
      ...Array.from({ length: MAX_STEPS - 1 }, () => ({ text: at(512), copy: at(512), template: at(MAX_TEMPLATE), language: 'json' })),
    ],
  })
  assert.deepEqual(parseHookFile(JSON.stringify(hookDoc({ setup: edges }))).hook.setup, edges)
})

test('a hook.json\'s setup is held to mesher-intakes\' setup::check, word for word', () => {
  const reason = (value) => {
    const parsed = parseHookFile(JSON.stringify(hookDoc({ setup: value })), { path: 'hooks/demo/hook.json' })
    // A setup breaking a rule is left off; the hook is still listed.
    assert.equal(parsed.ok, true)
    assert.equal('setup' in parsed.hook, false)
    return parsed.warnings[0]
  }
  const step = (extra) => setup({ steps: [{ text: 'Do it.', ...extra }] })
  const steps = (n) => setup({ steps: Array.from({ length: n }, () => ({ text: 'Do it.' })) })
  const cases = [
    ['x', 'must be an object'],
    [[], 'must be an object'],
    [null, 'must be an object'],
    [setup({ extra: 1 }), 'holds no "extra"'],
    [setup({ vendor: undefined }), '"vendor" is 1 to 64 bytes'],
    [setup({ vendor: '' }), '"vendor" is 1 to 64 bytes'],
    [setup({ vendor: 1 }), '"vendor" is 1 to 64 bytes'],
    [setup({ vendor: 'é'.repeat(33) }), '"vendor" is 1 to 64 bytes'],
    [setup({ docs: undefined }), '"docs" is the https URL of the vendor\'s documentation'],
    [setup({ docs: 'http://example.com' }), '"docs" is the https URL of the vendor\'s documentation'],
    [setup({ docs: `https://${'x'.repeat(505)}` }), '"docs" is the https URL of the vendor\'s documentation'],
    [setup({ docs: 'https://example.com/a b' }), '"docs" is the https URL of the vendor\'s documentation'],
    [setup({ docs: 'https://example.com/a b' }), '"docs" is the https URL of the vendor\'s documentation'],
    [setup({ steps: undefined }), '"steps" lists 1 to 12 steps'],
    [setup({ steps: {} }), '"steps" lists 1 to 12 steps'],
    [steps(0), '"steps" lists 1 to 12 steps'],
    [steps(MAX_STEPS + 1), '"steps" lists 1 to 12 steps'],
    [setup({ steps: [{ text: 'Do it.' }, 'x'] }), 'step 2: must be an object'],
    [step({ link: 'x' }), 'step 1: holds no "link"'],
    // The first unknown key in key order, as mesher-intakes names it.
    [step({ zeta: 1, alpha: 2 }), 'step 1: holds no "alpha"'],
    [setup({ steps: [{}] }), 'step 1: "text" is 1 to 512 bytes'],
    [step({ text: ' \n\t' }), 'step 1: "text" is 1 to 512 bytes'],
    [step({ text: 1 }), 'step 1: "text" is 1 to 512 bytes'],
    [step({ text: 'é'.repeat(257) }), 'step 1: "text" is 1 to 512 bytes'],
    [step({ text: 'Open <b>Settings</b>.' }), 'step 1: "text" is markdown with bold and code only: no "<" or "["'],
    [step({ text: 'Open [Settings](javascript:alert(1)).' }), 'step 1: "text" is markdown with bold and code only: no "<" or "["'],
    [step({ copy: '{{input.apiKey}}' }), 'step 1: "copy" fills in {{input.apiKey}}, not an input the intake declares'],
    [step({ copy: '{{url}}&s={{input.webhookSecret}}' }), 'step 1: "copy" fills in {{input.webhookSecret}}, a secret, which no step shows'],
    [step({ template: '{"s": "{{input.webhookSecret"}', language: 'json' }), 'step 1: "template" opens {{input. and never closes it'],
    [step({ copy: '' }), 'step 1: "copy" is 1 to 512 bytes'],
    [step({ copy: 1 }), 'step 1: "copy" is 1 to 512 bytes'],
    [step({ copy: 'x'.repeat(513) }), 'step 1: "copy" is 1 to 512 bytes'],
    [step({ events: [] }), 'step 1: "events" lists 1 to 64 of the vendor\'s event names, each a name or {"name", "sends"}'],
    [step({ events: 'a' }), 'step 1: "events" lists 1 to 64 of the vendor\'s event names, each a name or {"name", "sends"}'],
    [step({ events: Array(MAX_EVENTS + 1).fill('a') }), 'step 1: "events" lists 1 to 64 of the vendor\'s event names, each a name or {"name", "sends"}'],
    [step({ events: ['a', ''] }), 'step 1: "events" lists 1 to 64 of the vendor\'s event names, each a name or {"name", "sends"}'],
    [step({ events: ['a', 1] }), 'step 1: "events" lists 1 to 64 of the vendor\'s event names, each a name or {"name", "sends"}'],
    [step({ events: ['x'.repeat(513)] }), 'step 1: "events" lists 1 to 64 of the vendor\'s event names, each a name or {"name", "sends"}'],
    [step({ input: 'apiKey' }), 'step 1: "input" "apiKey" is not an input the intake declares'],
    [step({ input: 1 }), 'step 1: "input" "" is not an input the intake declares'],
    [step({ template: '{}' }), 'step 1: "template" and "language" go together'],
    [step({ language: 'json' }), 'step 1: "template" and "language" go together'],
    [step({ template: '', language: 'json' }), 'step 1: "template" is 1 to 4096 bytes'],
    [step({ template: 1, language: 'json' }), 'step 1: "template" is 1 to 4096 bytes'],
    [step({ template: 'x'.repeat(MAX_TEMPLATE + 1), language: 'json' }), 'step 1: "template" is 1 to 4096 bytes'],
    [step({ template: '{}', language: '' }), 'step 1: "language" names the template\'s language, such as "json"'],
    [step({ template: '{}', language: 'JSON' }), 'step 1: "language" names the template\'s language, such as "json"'],
    [step({ template: '{}', language: 'c++' }), 'step 1: "language" names the template\'s language, such as "json"'],
    [step({ template: '{}', language: 1 }), 'step 1: "language" names the template\'s language, such as "json"'],
  ]
  for (const [value, expected] of cases) assert.equal(reason(value), `hooks/demo/hook.json: setup: ${expected}; listed without it.`, JSON.stringify(value)?.slice(0, 80))
})

const twoEvents = hookDoc({ events: [{ name: 'demo.happened', description: 'Something happened.' }, { name: 'demo.ended', description: 'Something ended.' }] })

/** setup() whose step 3 ticks `boxes`, with `sendsUnticked` when given. */
const ticks = (boxes, unticked) => {
  const value = setup()
  value.steps[2] = { ...value.steps[2], events: boxes }
  return unticked === undefined ? value : { ...value, sendsUnticked: unticked }
}

test('a box may say which of the intake\'s events it sends, and the row carries it', () => {
  const cases = [
    // Every event sent by a box, beside a box that says nothing.
    ticks([{ name: 'Demos', sends: ['demo.happened', 'demo.ended'] }, 'Other demos']),
    // Two boxes send the same event; the other comes with none ticked.
    ticks([{ name: 'Demos', sends: ['demo.happened'] }, { name: 'All demos', sends: ['demo.happened'] }], ['demo.ended']),
    // Only names: what the boxes send is not said, so nothing is held.
    ticks(['Demos']),
  ]
  for (const value of cases) {
    const parsed = parseHookFile(JSON.stringify({ ...twoEvents, setup: value }))
    assert.deepEqual(parsed.warnings, [], JSON.stringify(value))
    assert.deepEqual(parsed.hook.setup, value)
  }
})

test('what a box sends is held to mesher-intakes\' setup::check, word for word', () => {
  const reason = (value) => parseHookFile(JSON.stringify({ ...twoEvents, setup: value }), { path: 'hooks/demo/hook.json' }).warnings[0]
  const both = { name: 'Demos', sends: ['demo.happened', 'demo.ended'] }
  const wrong = 'step 3: "events" lists 1 to 64 of the vendor\'s event names, each a name or {"name", "sends"}'
  const cases = [
    [ticks([{ name: 'Demos', sends: ['demo.happened'], at: 1 }]), 'step 3: a box holds no "at"'],
    [ticks([{ sends: ['demo.happened'] }]), wrong],
    [ticks([1]), wrong],
    [ticks([null]), wrong],
    [ticks(['Demos', { name: 'Demos', sends: ['demo.happened'] }]), 'step 3: "events" names the box "Demos" twice'],
    [ticks([{ name: 'Demos' }]), 'step 3: the box "Demos": "sends" lists 1 to 64 of the intake\'s events'],
    [ticks([{ name: 'Demos', sends: [] }]), 'step 3: the box "Demos": "sends" lists 1 to 64 of the intake\'s events'],
    [ticks([{ name: 'Demos', sends: Array(MAX_EVENTS + 1).fill('demo.happened') }]), 'step 3: the box "Demos": "sends" lists 1 to 64 of the intake\'s events'],
    [ticks([{ name: 'Demos', sends: ['demo.gone'] }]), 'step 3: the box "Demos": "sends" names "demo.gone", not one of the intake\'s events'],
    [ticks([{ name: 'Demos', sends: [7] }]), 'step 3: the box "Demos": "sends" names 7, not one of the intake\'s events'],
    [ticks([{ name: 'Demos', sends: ['demo.ended', 'demo.ended'] }]), 'step 3: the box "Demos": "sends" names "demo.ended" twice'],
    [ticks([both], 'demo.ended'), '"sendsUnticked" lists 1 to 64 of the intake\'s events'],
    [ticks([both], ['demo.gone']), '"sendsUnticked" names "demo.gone", not one of the intake\'s events'],
    [ticks([both], ['demo.ended']), '"sendsUnticked" names "demo.ended", which the box "Demos" sends'],
    [ticks([{ name: 'Demos', sends: ['demo.happened'] }, 'Ends']), 'no box sends the event "demo.ended": name it in a box\'s "sends", or in "sendsUnticked" if the vendor sends it with none ticked'],
    [ticks(['Demos'], ['demo.ended']), 'no box sends the event "demo.happened": name it in a box\'s "sends", or in "sendsUnticked" if the vendor sends it with none ticked'],
  ]
  for (const [value, expected] of cases) assert.equal(reason(value), `hooks/demo/hook.json: setup: ${expected}; listed without it.`, JSON.stringify(value).slice(0, 120))
})

test('a setup fills in only inputs it may show, and leaves a vendor\'s own template syntax', () => {
  const doc = hookDoc({ inputs: [secret, { name: 'site', type: 'string' }] })
  const value = setup({
    steps: [
      { text: 'Paste this.', copy: '{{url}}&site={{input.site}}' },
      { text: 'Use this body.', template: '{"type": "{{{ALERT_TYPE}}}", "id": {{ toJson .ID }}, "site": "{{input.site}}"}', language: 'json' },
    ],
  })
  const parsed = parseHookFile(JSON.stringify({ ...doc, setup: value }))
  assert.deepEqual(parsed.warnings, [])
  assert.deepEqual(parsed.hook.setup, value)
})

// AgentRQ's, as meshersh/mesher-intakes' agentrq intake declares it.
const handshake = (respond = { status: 200, json: { challenge: '/data/challenge' } }, when = { pointer: '/type', equals: 'webhook.verification' }) => ({ when, respond })

test('a handshake is carried on the row as is, and left off without one', () => {
  const read = (value) => parseHookFile(JSON.stringify(hookDoc({ handshake: value })), { path: 'hooks/demo/hook.json' })
  assert.deepEqual(read(handshake()).hook.handshake, handshake())
  // Slack's url_verification, answered as text; an empty pointer is the whole body.
  const slack = handshake({ status: 299, text: '/challenge' }, { pointer: '', equals: '' })
  assert.deepEqual(read(slack).hook.handshake, slack)
  // serde reads null as none: a null handshake is no handshake, and a null json or text is left out.
  assert.equal('handshake' in read(null).hook, false)
  assert.equal('handshake' in parseHookFile(JSON.stringify(hookDoc())).hook, false)
  assert.deepEqual(read(handshake({ status: 200, json: null, text: '/c' })).hook.handshake, handshake({ status: 200, text: '/c' }))
  assert.deepEqual(read(handshake({ status: 200, json: { a: '/a' }, text: null })).hook.handshake, handshake({ status: 200, json: { a: '/a' } }))
  // At most MAX_HANDSHAKE_KEYS fields, in the order the hook.json has them; ~0 and ~1 are escapes.
  const json = Object.fromEntries(Array.from({ length: MAX_HANDSHAKE_KEYS }, (_, i) => [`k${MAX_HANDSHAKE_KEYS - i}`, `/a~0b/c~1d/${i}`]))
  assert.deepEqual(read(handshake({ status: 200, json })).hook.handshake.respond.json, json)
  assert.deepEqual(Object.keys(read(handshake({ status: 200, json })).hook.handshake.respond.json), Object.keys(json))
})

test('a handshake is held to mesher\'s Handshake, word for word, and a broken one leaves the hook out', () => {
  const cases = [
    ['x', 'handshake: "handshake" is {"when": {"pointer", "equals"}, "respond": {"status", "json" | "text"}}'],
    [[], 'handshake: "handshake" is {"when": {"pointer", "equals"}, "respond": {"status", "json" | "text"}}'],
    [{ ...handshake(), also: 1 }, 'handshake: holds no "also"'],
    [{ respond: handshake().respond }, 'handshake: "when" is {"pointer", "equals"}, both strings'],
    [handshake(undefined, { pointer: '/type' }), 'handshake: "when" is {"pointer", "equals"}, both strings'],
    [handshake(undefined, { pointer: 1, equals: 'x' }), 'handshake: "when" is {"pointer", "equals"}, both strings'],
    [handshake(undefined, { pointer: '/type', equals: 1 }), 'handshake: "when" is {"pointer", "equals"}, both strings'],
    [handshake(undefined, { pointer: '/type', equals: 'x', not: 'y' }), 'handshake: "when" holds no "not"'],
    [{ when: handshake().when }, 'handshake: "respond" is {"status", "json"} or {"status", "text"}'],
    [handshake([]), 'handshake: "respond" is {"status", "json"} or {"status", "text"}'],
    [handshake({ status: 200, text: '/c', headers: {} }), 'handshake: "respond" holds no "headers"'],
    [handshake({ status: 200 }), 'handshake: a handshake responds with either json or text'],
    [handshake({ status: 200, json: null, text: null }), 'handshake: a handshake responds with either json or text'],
    [handshake({ status: 200, json: { a: '/a' }, text: '/c' }), 'handshake: a handshake responds with either json or text'],
    [handshake({ status: 200, json: ['/a'] }), 'handshake: "json" maps each field of the answer to a JSON pointer, a string'],
    [handshake({ status: 200, json: { a: 1 } }), 'handshake: "json" maps each field of the answer to a JSON pointer, a string'],
    [handshake({ status: 200, text: 1 }), 'handshake: "text" is a JSON pointer, a string'],
    [handshake(undefined, { pointer: 'type', equals: 'x' }), 'handshake: when.pointer "type" is not a JSON pointer'],
    [handshake(undefined, { pointer: '/a~2', equals: 'x' }), 'handshake: when.pointer "/a~2" is not a JSON pointer'],
    [handshake(undefined, { pointer: '/a~', equals: 'x' }), 'handshake: when.pointer "/a~" is not a JSON pointer'],
    [handshake({ text: '/c' }), 'handshake: status null is not a success status, 200 to 299'],
    [handshake({ status: '200', text: '/c' }), 'handshake: status "200" is not a success status, 200 to 299'],
    [handshake({ status: 200.5, text: '/c' }), 'handshake: status 200.5 is not a success status, 200 to 299'],
    [handshake({ status: 199, text: '/c' }), 'handshake: status 199 is not a success status, 200 to 299'],
    [handshake({ status: 300, text: '/c' }), 'handshake: status 300 is not a success status, 200 to 299'],
    [handshake({ status: 200, text: 'c' }), 'handshake: text "c" is not a JSON pointer'],
    [handshake({ status: 200, json: {} }), 'handshake: a JSON answer has 1 to 8 fields, not 0'],
    [
      handshake({ status: 200, json: Object.fromEntries(Array.from({ length: MAX_HANDSHAKE_KEYS + 1 }, (_, i) => [`k${i}`, '/a'])) }),
      'handshake: a JSON answer has 1 to 8 fields, not 9',
    ],
    [handshake({ status: 200, json: { '': '/a' } }), 'handshake: a field of the JSON answer has no name'],
    // The first field in a BTreeMap's order, by UTF-8 bytes: "Z" (0x5A) before "a", "a" before "é".
    [handshake({ status: 200, json: { é: 'x', a: 'y', Z: '/ok' } }), 'handshake: json.a "y" is not a JSON pointer'],
  ]
  for (const [value, expected] of cases) {
    assert.equal(handshakeProblem(value), expected, JSON.stringify(value))
    assert.equal(hookProblem(hookDoc({ handshake: value })), expected)
    assert.equal(parseHookFile(JSON.stringify(hookDoc({ handshake: value })), { path: 'hooks/demo/hook.json' }).reason, `hooks/demo/hook.json: ${expected}.`)
  }
  // mesher's Handshake::check runs after every other rule of the manifest.
  assert.equal(hookProblem(hookDoc({ events: [], handshake: 'x' })), 'must declare 1 to 64 events')
  assert.equal(handshakeProblem(handshake()), null)
})
