// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The files an intakes repository publishes, and whether they are those files.
 *
 * An intake is a WASI command a host runs for every webhook delivery
 * (meshersh/mesher-intakes). A repository with the `mesher-intake` topic lists
 * its intakes in a `mesher-intakes.json` at its root, each by its
 * `intake.json`: what the intake prints for `<name> manifest`, with `icon`
 * naming the icon file next to it instead of a `data:` URI, plus the `group`
 * and `category` the catalog files it under and, optionally, the `setup` steps
 * that show how to point the vendor at the intake. An intake may also declare
 * a verification `handshake`, which a host answers itself
 * (`crates/domain/src/hook/handshake.rs`, the same shape and rules as
 * `mesher_intake_sdk::Handshake`).
 *
 * Intakes were called hooks, and everything published under that name is still
 * read: the topic `mesher-hook`, the index `mesher-hooks.json` with its key
 * `hooks`, and the file `hook.json`. The names in this code are the old ones
 * too, as in mesher's.
 *
 * The rules below are mesher's (`crates/domain/src/hook/manifest.rs`,
 * `HookManifest::check`), in its words but for "intake", so an intake listed
 * here is one a host accepts; the index rules are `crates/hook-file` of
 * meshersh/mesher-intakes. When those change, this changes with them.
 */

import { parseClassification, parseFilePath } from './catalog-rules.mjs'

/** The file at a repository's root that lists its intakes, and its former name. */
export const INTAKE_INDEX_FILE = 'mesher-intakes.json'
export const HOOK_INDEX_FILE = 'mesher-hooks.json'

/** Both, in the order they are looked for: with both there, the new one is read. */
export const INDEX_FILES = Object.freeze([INTAKE_INDEX_FILE, HOOK_INDEX_FILE])

/** The file each intake is described by, and its former name. */
export const INTAKE_FILE = 'intake.json'
export const HOOK_FILE = 'hook.json'

/** The only index version there is. */
export const HOOK_INDEX_VERSION = 1

/** The most intakes one repository lists. */
export const HOOK_INDEX_MAX = 1000

/** The key each index lists its intakes under. */
const INDEX_KEY = { [INTAKE_INDEX_FILE]: 'intakes', [HOOK_INDEX_FILE]: 'hooks' }

/** The keys an `intake.json` holds. */
export const HOOK_KEYS = new Set(['abiVersion', 'name', 'version', 'description', 'group', 'category', 'icon', 'inputs', 'events', 'setup', 'handshake'])

/** The keys of one input, and of one event. */
export const HOOK_INPUT_KEYS = new Set(['name', 'label', 'placeholder', 'type', 'items', 'secret', 'fromProvider', 'required'])
export const HOOK_EVENT_KEYS = new Set(['name', 'description'])

/** mesher's `HookManifest` limits. */
export const ABI_VERSION = 1
export const MAX_INPUTS = 32
export const MAX_EVENTS = 64
export const MAX_TEXT = 512

/** mesher's `MAX_HOOK_FILE`: the most bytes of an `intake.json` a host reads. */
export const HOOK_FILE_MAX_BYTES = 256 * 1024

/** mesher's `MAX_ICON`: the most bytes of the `data:` URI an intake prints as its icon. */
export const HOOK_ICON_URI_MAX = 16 * 1024

/** The `data:` URI prefix an intake's icon has, by MIME type. */
const ICON_URI_PREFIX = { 'image/svg+xml': 'data:image/svg+xml;base64,', 'image/png': 'data:image/png;base64,' }

/** The keys of a `handshake`, of its `when` and of its `respond`. */
export const HOOK_HANDSHAKE_KEYS = new Set(['when', 'respond'])
export const HOOK_WHEN_KEYS = new Set(['pointer', 'equals'])
export const HOOK_RESPOND_KEYS = new Set(['status', 'json', 'text'])

/** mesher's `MAX_HANDSHAKE_KEYS`: the most fields of a handshake's JSON answer. */
export const MAX_HANDSHAKE_KEYS = 8

/** The keys of `setup`, and of one of its steps. */
export const HOOK_SETUP_KEYS = new Set(['vendor', 'docs', 'steps', 'sendsUnticked'])
export const HOOK_STEP_KEYS = new Set(['text', 'copy', 'events', 'input', 'template', 'language'])

/** The keys of a box in a step's `events` that says which of the intake's events it sends. */
export const HOOK_BOX_KEYS = new Set(['name', 'sends'])

/** `crates/hook-file/src/setup.rs` limits of meshersh/mesher-intakes. */
export const MAX_VENDOR = 64
export const MAX_STEPS = 12
export const MAX_TEMPLATE = 4096

const HOOK_NAME_RE = /^[a-z][a-z0-9-]{0,63}$/
const INPUT_NAME_RE = /^[a-zA-Z][a-zA-Z0-9_]{0,63}$/
const EVENT_NAME_RE = /^[a-z][a-z0-9._-]{0,63}$/
const INPUT_TYPES = new Set(['string', 'number', 'boolean', 'array'])
const ICON_FILE_RE = /^[A-Za-z0-9_-][A-Za-z0-9_.-]*\.(svg|png)$/
/** What mesher installs a release tag `<name>-v<version>` from: `crates/infrastructure/src/github_catalog/hooks.rs`. */
const TAG_VERSION_RE = /^[A-Za-z0-9.+_-]+$/

const fail = (reason) => ({ ok: false, reason })
const isPlainObject = (value) => typeof value === 'object' && value !== null && !Array.isArray(value)
const bytes = (text) => Buffer.byteLength(text, 'utf8')
const unknownKeys = (object, keys) => Object.keys(object).filter((key) => !keys.has(key))

/** Parses JSON that must be an object, or says why it is not one. */
function object(source, path) {
  if (source === null || source === undefined) return fail(`No ${path} in this repository.`)
  let doc
  try {
    doc = JSON.parse(source)
  } catch (error) {
    return fail(`${path} is not valid JSON: ${error.message}`)
  }
  return isPlainObject(doc) ? { ok: true, doc } : fail(`${path} must be a JSON object.`)
}

/** Where a path's file name starts: after its directory. */
const nameAt = (path) => path.lastIndexOf('/') + 1

/** Each name of a repository's layout, and its other one. */
const OTHER_DIR = new Map([['intakes', 'hooks'], ['hooks', 'intakes']])
const OTHER_FILE = new Map([[INTAKE_FILE, HOOK_FILE], [HOOK_FILE, INTAKE_FILE]])

/**
 * Where the intake at `path` may be at another commit of its repository:
 * `path` itself first, then with the directory (`hooks/` or `intakes/`) and
 * the file (`hook.json` or `intake.json`) under their other names, both and
 * then either. A release's tag keeps the layout of its day, whichever the
 * default branch has now.
 */
export function layoutPaths(path) {
  const dir = path.slice(0, nameAt(path))
  const file = path.slice(nameAt(path))
  const segments = dir.split('/')
  const at = segments.findIndex((segment) => OTHER_DIR.has(segment))
  const otherDir = at === -1 ? dir : segments.with(at, OTHER_DIR.get(segments[at])).join('/')
  const otherFile = OTHER_FILE.get(file)
  return [...new Set([path, `${otherDir}${otherFile}`, `${dir}${otherFile}`, `${otherDir}${file}`])]
}

/**
 * Reads a repository's index, its `mesher-intakes.json` or
 * `mesher-hooks.json` as `file` says: `{ ok, hooks: [path, …] }`, the
 * `intake.json` or `hook.json` paths it lists, or why it lists none.
 */
export function parseHookIndex(source, { file = HOOK_INDEX_FILE } = {}) {
  const read = object(source, file)
  if (!read.ok) return read
  const { doc } = read
  const key = INDEX_KEY[file]
  const bad = (why) => fail(`${file}: ${why}`)
  const unknown = unknownKeys(doc, new Set(['manifestVersion', key]))
  if (unknown.length > 0) return bad(`holds only "manifestVersion" and "${key}", not ${unknown.map((name) => `"${name}"`).join(', ')}.`)
  if (doc.manifestVersion !== HOOK_INDEX_VERSION) return bad(`"manifestVersion" must be ${HOOK_INDEX_VERSION}.`)
  const listed = doc[key]
  if (!Array.isArray(listed) || listed.length === 0) return bad(`"${key}" lists each intake as { "manifest": "intakes/<name>/${INTAKE_FILE}" }, at least one.`)
  if (listed.length > HOOK_INDEX_MAX) return bad(`lists ${listed.length} intakes, at most ${HOOK_INDEX_MAX} are allowed.`)
  const paths = []
  for (const entry of listed) {
    if (!isPlainObject(entry) || Object.keys(entry).length !== 1) return bad(`each intake is { "manifest": "<path>/${INTAKE_FILE}" } and nothing else.`)
    const parsed = parseFilePath(entry.manifest)
    if (!parsed.ok) return bad(parsed.reason)
    if (!parsed.path.includes('/') || !OTHER_FILE.has(parsed.path.slice(nameAt(parsed.path)))) return bad(`"${parsed.path}" is not an ${INTAKE_FILE} or a ${HOOK_FILE}.`)
    if (paths.length > 0 && paths.at(-1) >= parsed.path) return bad(`"${parsed.path}" is listed twice or out of path order.`)
    paths.push(parsed.path)
  }
  return { ok: true, hooks: paths }
}

/** mesher's `HookInput::check`: null, or why `input` is refused. */
function inputProblem(input) {
  if (!isPlainObject(input)) return 'each input must be an object.'
  const unknown = unknownKeys(input, HOOK_INPUT_KEYS)
  if (unknown.length > 0) return `an input holds no ${unknown.map((key) => `"${key}"`).join(', ')}.`
  const { name } = input
  if (typeof name !== 'string' || !INPUT_NAME_RE.test(name)) {
    return `input name ${JSON.stringify(name ?? null)} must be letters, digits and _, starting with a letter, at most 64`
  }
  for (const key of ['label', 'placeholder']) {
    if (input[key] !== undefined && typeof input[key] !== 'string') return `input ${JSON.stringify(name)}: ${key} must be a string`
    if (bytes(input[key] ?? '') > MAX_TEXT) return `input ${JSON.stringify(name)}: ${key} is over ${MAX_TEXT} bytes`
  }
  if (!INPUT_TYPES.has(input.type)) return `input ${JSON.stringify(name)}: type is string, number, boolean or array`
  for (const key of ['secret', 'fromProvider', 'required']) {
    if (input[key] !== undefined && typeof input[key] !== 'boolean') return `input ${JSON.stringify(name)}: ${key} is true or false`
  }
  if (input.secret && input.type !== 'string') return `input ${JSON.stringify(name)}: only a string can be secret`
  if (input.fromProvider && !input.secret) return `input ${JSON.stringify(name)}: only a secret comes from the provider`
  if (input.type === 'array') {
    return input.items === 'string' || input.items === 'number' ? null : `input ${JSON.stringify(name)}: an array's items must be string or number`
  }
  return input.items === undefined ? null : `input ${JSON.stringify(name)}: items is for an array`
}

/** mesher's `HookManifest::check` on what the intake prints: null, or why it is refused. */
export function hookProblem(doc) {
  if (doc.abiVersion !== ABI_VERSION) return `abiVersion ${JSON.stringify(doc.abiVersion ?? null)} is not supported; want ${ABI_VERSION}`
  if (typeof doc.name !== 'string' || !HOOK_NAME_RE.test(doc.name)) {
    return `name ${JSON.stringify(doc.name ?? null)} must be lowercase letters, digits and -, starting with a letter, at most 64`
  }
  if (typeof doc.version !== 'string' || doc.version.length === 0 || bytes(doc.version) > 32) return 'version must be 1 to 32 characters'
  if (doc.description !== undefined && typeof doc.description !== 'string') return 'description must be a string'
  if (bytes(doc.description ?? '') > MAX_TEXT) return `description is over ${MAX_TEXT} bytes`
  const inputs = doc.inputs ?? []
  const events = doc.events ?? []
  if (!Array.isArray(inputs)) return 'inputs must be an array'
  if (!Array.isArray(events)) return 'events must be an array'
  if (inputs.length > MAX_INPUTS) return `more than ${MAX_INPUTS} inputs`
  if (events.length === 0 || events.length > MAX_EVENTS) return `must declare 1 to ${MAX_EVENTS} events`
  const seen = new Set()
  for (const input of inputs) {
    const problem = inputProblem(input)
    if (problem) return problem
    if (seen.has(input.name)) return `input ${JSON.stringify(input.name)} is declared twice`
    seen.add(input.name)
  }
  if (!inputs.some((input) => input.secret && input.required)) return 'must declare a required secret input, which the intake checks'
  seen.clear()
  for (const event of events) {
    if (!isPlainObject(event)) return 'each event must be an object'
    const unknown = unknownKeys(event, HOOK_EVENT_KEYS)
    if (unknown.length > 0) return `an event holds no ${unknown.map((key) => `"${key}"`).join(', ')}`
    if (typeof event.name !== 'string' || !EVENT_NAME_RE.test(event.name)) {
      return `event name ${JSON.stringify(event.name ?? null)} must be lowercase letters, digits, '.', '_' and '-', starting with a letter, at most 64`
    }
    if (seen.has(event.name)) return `event ${JSON.stringify(event.name)} is declared twice`
    seen.add(event.name)
    if (event.description !== undefined && typeof event.description !== 'string') return `event ${JSON.stringify(event.name)}: description must be a string`
    if (bytes(event.description ?? '') > MAX_TEXT) return `event ${JSON.stringify(event.name)}: description is over ${MAX_TEXT} bytes`
  }
  // serde reads a null `handshake` as none, as if the key were not there.
  return doc.handshake === undefined || doc.handshake === null ? null : handshakeProblem(doc.handshake)
}

/** mesher's `is_json_pointer`: RFC 6901, empty or `/` tokens in which `~` is only `~0` or `~1`. */
const isJsonPointer = (value) =>
  (value === '' || value.startsWith('/')) && value.split('~').slice(1).every((rest) => rest.startsWith('0') || rest.startsWith('1'))

/** Keys in the order of a Rust `BTreeMap<String, _>`: by their UTF-8 bytes. */
const byteOrder = (keys) => keys.sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)))

/** The present one of `respond`'s optional `json` and `text`: serde reads null as none. */
const given = (value) => value !== undefined && value !== null

/**
 * mesher's `Handshake` (`crates/domain/src/hook/handshake.rs`): what serde
 * reads, then `Handshake::check`, word for word. null, or why it is refused.
 */
export function handshakeProblem(handshake) {
  const shape = '"handshake" is {"when": {"pointer", "equals"}, "respond": {"status", "json" | "text"}}'
  if (!isPlainObject(handshake)) return `handshake: ${shape}`
  const unknown = unknownKeys(handshake, HOOK_HANDSHAKE_KEYS)
  if (unknown.length > 0) return `handshake: holds no ${unknown.map((key) => `"${key}"`).join(', ')}`
  const { when, respond } = handshake
  if (!isPlainObject(when) || typeof when.pointer !== 'string' || typeof when.equals !== 'string') {
    return 'handshake: "when" is {"pointer", "equals"}, both strings'
  }
  const unknownWhen = unknownKeys(when, HOOK_WHEN_KEYS)
  if (unknownWhen.length > 0) return `handshake: "when" holds no ${unknownWhen.map((key) => `"${key}"`).join(', ')}`
  if (!isPlainObject(respond)) return 'handshake: "respond" is {"status", "json"} or {"status", "text"}'
  const unknownRespond = unknownKeys(respond, HOOK_RESPOND_KEYS)
  if (unknownRespond.length > 0) return `handshake: "respond" holds no ${unknownRespond.map((key) => `"${key}"`).join(', ')}`
  if (given(respond.json) === given(respond.text)) return 'handshake: a handshake responds with either json or text'
  if (given(respond.json) && (!isPlainObject(respond.json) || Object.values(respond.json).some((pointer) => typeof pointer !== 'string'))) {
    return 'handshake: "json" maps each field of the answer to a JSON pointer, a string'
  }
  if (given(respond.text) && typeof respond.text !== 'string') return 'handshake: "text" is a JSON pointer, a string'
  // Handshake::check
  if (!isJsonPointer(when.pointer)) return `handshake: when.pointer ${JSON.stringify(when.pointer)} is not a JSON pointer`
  const { status } = respond
  if (!Number.isInteger(status) || status < 200 || status > 299) {
    return `handshake: status ${JSON.stringify(status ?? null)} is not a success status, 200 to 299`
  }
  if (given(respond.text)) return isJsonPointer(respond.text) ? null : `handshake: text ${JSON.stringify(respond.text)} is not a JSON pointer`
  const keys = byteOrder(Object.keys(respond.json))
  if (keys.length === 0 || keys.length > MAX_HANDSHAKE_KEYS) {
    return `handshake: a JSON answer has 1 to ${MAX_HANDSHAKE_KEYS} fields, not ${keys.length}`
  }
  for (const key of keys) {
    if (key === '') return 'handshake: a field of the JSON answer has no name'
    if (!isJsonPointer(respond.json[key])) return `handshake: json.${key} ${JSON.stringify(respond.json[key])} is not a JSON pointer`
  }
  return null
}

/** The row's copy of a checked `handshake`: as the intake.json has it, without a null `json` or `text`. */
function handshakeRow({ when, respond }) {
  return {
    when: { pointer: when.pointer, equals: when.equals },
    respond: { status: respond.status, ...(given(respond.json) ? { json: { ...respond.json } } : { text: respond.text }) },
  }
}

const text = (value) => (typeof value === 'string' ? value : '')
const sized = (value, max) => typeof value === 'string' && value.length > 0 && bytes(value) <= max
// mesher-intakes names the first unknown key in key order (a serde_json Map).
const firstUnknown = (object, keys) => {
  const [key] = unknownKeys(object, keys).sort()
  return key === undefined ? null : `holds no ${JSON.stringify(key)}`
}

/**
 * Each `{{input.<name>}}` in `value`, which a host fills in: null, or why
 * it may not (not an input the intake declares, or a secret one).
 */
function fillsProblem(value, inputs) {
  const open = '{{input.'
  for (let at = value.indexOf(open); at !== -1; at = value.indexOf(open, at + open.length)) {
    const end = value.indexOf('}}', at + open.length)
    if (end === -1) return 'opens {{input. and never closes it'
    const name = value.slice(at + open.length, end)
    const input = inputs.find((candidate) => candidate.name === name)
    if (!input) return `fills in {{input.${name}}}, not an input the intake declares`
    if (input.secret) return `fills in {{input.${name}}}, a secret, which no step shows`
  }
  return null
}

/**
 * The names in `list`: 1 to MAX_EVENTS of the intake's `events`, each once.
 * `{ names }`, or `{ problem }`.
 */
function hookEvents(list, events) {
  const items = Array.isArray(list) ? list : []
  if (items.length === 0 || items.length > MAX_EVENTS) return { problem: `lists 1 to ${MAX_EVENTS} of the intake's events` }
  const names = []
  for (const name of items) {
    if (typeof name !== 'string' || !events.includes(name)) return { problem: `names ${JSON.stringify(name)}, not one of the intake's events` }
    if (names.includes(name)) return { problem: `names ${JSON.stringify(name)} twice` }
    names.push(name)
  }
  return { names }
}

/**
 * One step of `setup`: null, or why it is refused. Adds to `sent` each
 * event its boxes send, with the first box that sends it.
 */
function stepProblem(step, inputs, events, sent) {
  if (!isPlainObject(step)) return 'must be an object'
  const unknown = firstUnknown(step, HOOK_STEP_KEYS)
  if (unknown) return unknown
  const said = text(step.text)
  if (!/\P{White_Space}/u.test(said) || bytes(said) > MAX_TEXT) return `"text" is 1 to ${MAX_TEXT} bytes`
  if (/[<[]/.test(said)) return '"text" is markdown with bold and code only: no "<" or "["'
  if (step.copy !== undefined && !sized(step.copy, MAX_TEXT)) return `"copy" is 1 to ${MAX_TEXT} bytes`
  for (const key of ['copy', 'template']) {
    const problem = typeof step[key] === 'string' ? fillsProblem(step[key], inputs) : null
    if (problem) return `${JSON.stringify(key)} ${problem}`
  }
  if (step.events !== undefined) {
    const boxes = Array.isArray(step.events) ? step.events : []
    const wrong = `"events" lists 1 to ${MAX_EVENTS} of the vendor's event names, each a name or {"name", "sends"}`
    if (boxes.length === 0 || boxes.length > MAX_EVENTS) return wrong
    const named = []
    for (const box of boxes) {
      const mapped = isPlainObject(box)
      if (mapped) {
        const unknown = firstUnknown(box, HOOK_BOX_KEYS)
        if (unknown) return `a box ${unknown}`
      }
      const name = mapped ? box.name : box
      if (!sized(name, MAX_TEXT)) return wrong
      if (named.includes(name)) return `"events" names the box ${JSON.stringify(name)} twice`
      named.push(name)
      if (!mapped) continue
      const { names, problem } = hookEvents(box.sends, events)
      if (problem) return `the box ${JSON.stringify(name)}: "sends" ${problem}`
      for (const event of names) if (!sent.has(event)) sent.set(event, name)
    }
  }
  if (step.input !== undefined && !inputs.some((input) => input.name === text(step.input))) {
    return `"input" ${JSON.stringify(text(step.input))} is not an input the intake declares`
  }
  if (step.template === undefined && step.language === undefined) return null
  if (step.template === undefined || step.language === undefined) return '"template" and "language" go together'
  if (!sized(step.template, MAX_TEMPLATE)) return `"template" is 1 to ${MAX_TEMPLATE} bytes`
  if (!/^[a-z]+$/.test(text(step.language))) return '"language" names the template\'s language, such as "json"'
  return null
}

/**
 * meshersh/mesher-intakes' `setup::check` (`crates/hook-file/src/setup.rs`):
 * null, or why `setup` is refused, given the intake's inputs (`{ name, secret }`)
 * and the names of its events.
 *
 * A box in a step's `events` is the vendor's name, or `{ name, sends }`: the
 * intake's events ticking it makes the vendor send. `sendsUnticked` names the
 * intake's events no box sends: the vendor sends them from another of its
 * settings (an alert rule, another kind of webhook), not with nothing set
 * up. Once either says
 * anything, every event of the intake is sent by a box or named there, and
 * none is both.
 */
export function setupProblem(setup, inputs, events) {
  if (!isPlainObject(setup)) return 'must be an object'
  const unknown = firstUnknown(setup, HOOK_SETUP_KEYS)
  if (unknown) return unknown
  if (!sized(setup.vendor, MAX_VENDOR)) return `"vendor" is 1 to ${MAX_VENDOR} bytes`
  const docs = text(setup.docs)
  if (!docs.startsWith('https://') || bytes(docs) > MAX_TEXT || /\p{White_Space}/u.test(docs)) {
    return '"docs" is the https URL of the vendor\'s documentation'
  }
  const steps = Array.isArray(setup.steps) ? setup.steps : []
  if (steps.length === 0 || steps.length > MAX_STEPS) return `"steps" lists 1 to ${MAX_STEPS} steps`
  const sent = new Map()
  for (const [i, step] of steps.entries()) {
    const problem = stepProblem(step, inputs, events, sent)
    if (problem) return `step ${i + 1}: ${problem}`
  }
  let unticked = []
  if (setup.sendsUnticked !== undefined) {
    const { names, problem } = hookEvents(setup.sendsUnticked, events)
    if (problem) return `"sendsUnticked" ${problem}`
    unticked = names
  }
  const both = unticked.find((event) => sent.has(event))
  if (both) return `"sendsUnticked" names ${JSON.stringify(both)}, which the box ${JSON.stringify(sent.get(both))} sends`
  if (sent.size === 0 && unticked.length === 0) return null
  const missing = events.find((event) => !sent.has(event) && !unticked.includes(event))
  if (missing) {
    return `no box sends the event ${JSON.stringify(missing)}: name it in a box's "sends", or in "sendsUnticked" if the vendor sends it with none ticked`
  }
  return null
}

/**
 * Reads one `intake.json` or `hook.json` at `path`: `{ ok, hook, warnings }`, what the
 * catalog row shows of it and where its icon is, or why it is not listed.
 */
export function parseHookFile(source, { path = INTAKE_FILE } = {}) {
  if (typeof source === 'string' && bytes(source) > HOOK_FILE_MAX_BYTES) {
    return fail(`${path} has ${bytes(source)} bytes, and a host reads at most ${HOOK_FILE_MAX_BYTES}.`)
  }
  const read = object(source, path)
  if (!read.ok) return read
  const { doc } = read
  const unknown = unknownKeys(doc, HOOK_KEYS)
  if (unknown.length > 0) return fail(`${path}: holds no ${unknown.map((key) => `"${key}"`).join(', ')}.`)
  const filed = parseClassification(doc.group, doc.category)
  if (!filed.ok) return fail(`${path}: ${filed.reason}`)
  if (typeof doc.icon !== 'string' || !ICON_FILE_RE.test(doc.icon)) {
    return fail(`${path}: "icon" is the name of a .svg or .png file next to it, such as "icon.svg".`)
  }
  const problem = hookProblem(doc)
  if (problem) return fail(`${path}: ${problem}.`)
  if (!TAG_VERSION_RE.test(doc.version)) {
    return fail(`${path}: version ${JSON.stringify(doc.version)} cannot name a release tag: letters, digits, '.', '+', '_' and '-' only.`)
  }
  // A setup that breaks a rule is left off the row, with a warning: it only
  // shows how to set the vendor up, so the intake is still listed (a host
  // reading a setup it cannot check drops it the same way).
  const why = doc.setup === undefined ? null : setupProblem(doc.setup, doc.inputs, doc.events.map((event) => event.name))
  const setup = why ? undefined : doc.setup
  const dir = path.slice(0, nameAt(path))
  return {
    ok: true,
    warnings: why ? [`${path}: setup: ${why}; listed without it.`] : [],
    hook: {
      name: doc.name,
      version: doc.version,
      description: doc.description ?? '',
      group: filed.group,
      category: filed.category,
      file: path,
      icon: `${dir}${doc.icon}`,
      // hookProblem holds every intake to a required secret input, so inputs is there.
      inputs: doc.inputs.map((input) => ({
        name: input.name,
        ...(input.label ? { label: input.label } : {}),
        ...(input.placeholder ? { placeholder: input.placeholder } : {}),
        type: input.type,
        ...(input.items ? { items: input.items } : {}),
        ...(input.secret ? { secret: true } : {}),
        ...(input.fromProvider ? { fromProvider: true } : {}),
        ...(input.required ? { required: true } : {}),
      })),
      events: doc.events.map((event) => ({ name: event.name, ...(event.description ? { description: event.description } : {}) })),
      ...(setup === undefined
        ? {}
        : {
            setup: {
              vendor: setup.vendor,
              docs: setup.docs,
              steps: setup.steps.map((step) => ({ ...step })),
              ...(setup.sendsUnticked === undefined ? {} : { sendsUnticked: setup.sendsUnticked }),
            },
          }),
      ...(doc.handshake === undefined || doc.handshake === null ? {} : { handshake: handshakeRow(doc.handshake) }),
    },
  }
}

/**
 * Whether an intake can print the icon file `bytes` of type `mime` as its
 * icon: its base64 `data:` URI must fit mesher's `MAX_ICON`. null, or why not.
 */
export function hookIconProblem(mime, bytes) {
  const length = ICON_URI_PREFIX[mime].length + 4 * Math.ceil(bytes.length / 3)
  return length > HOOK_ICON_URI_MAX
    ? `as a data: URI it has ${length} bytes, and an intake's icon may have at most ${HOOK_ICON_URI_MAX}`
    : null
}
