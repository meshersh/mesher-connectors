// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The files a workflows repository publishes, and whether they are those
 * files.
 *
 * A workflow is a mesher component whose manifest has a `workflow` block
 * (mesher-sdk `workflow`). Its package, `workflow.json`, sits next to that
 * manifest and says what an import sets up around it: the connectors it
 * calls, the hooks and schedules that start it, an example of its settings
 * and inputs to try it with. A repository with the `mesher-workflow` topic
 * lists its packages in a `mesher-workflows.json` at its root.
 *
 * These are the rules of the design (§2, "The package"), which mesher, this
 * catalog and the CI of meshersh/mesher-workflows share: `mesher-manifest`'s
 * `package` module (`validate_index`, `validate_package`) and its
 * `workflow::settings_violations`, written out here word for word until a
 * release of mesher-manifest ships them. The manifest's `workflow` block is
 * checked as `WorkflowSpec::violations` checks it. Two of mesher's own rules
 * go further: a schedule that never fires, and a schedule input over 64 KiB,
 * are refused, since mesher refuses to create such a cron job.
 */

import { CONNECTOR_ID_RE, parseClassification } from './catalog-rules.mjs'

/** The file at a repository's root that lists its workflows. */
export const WORKFLOW_INDEX_FILE = 'mesher-workflows.json'

/** The file each workflow's package is. */
export const WORKFLOW_FILE = 'workflow.json'

/** The only index and package version there is. */
export const WORKFLOW_MANIFEST_VERSION = 1

/** The most workflows one repository lists. */
export const WORKFLOW_INDEX_MAX = 256

/** The keys an index holds, and the keys of one of its entries. */
export const WORKFLOW_INDEX_KEYS = new Set(['$schema', 'manifestVersion', 'workflows'])

/** The keys a `workflow.json` holds. */
export const WORKFLOW_KEYS = new Set([
  '$schema',
  'manifestVersion',
  'name',
  'manifest',
  'title',
  'summary',
  'readme',
  'icon',
  'group',
  'category',
  'connectors',
  'triggers',
  'schedules',
  'settingsExample',
  'examples',
])

/** The keys of a connector, of a choice and of one of its options. */
export const CONNECTOR_KEYS = new Set(['name', 'repo', 'why', 'optional'])
export const CHOICE_KEYS = new Set(['choice', 'setting', 'why', 'options'])
export const OPTION_KEYS = new Set(['name', 'repo'])

/** The keys of a trigger, a schedule and an example. */
export const TRIGGER_KEYS = new Set(['hook', 'repo', 'events', 'optional'])
export const SCHEDULE_KEYS = new Set(['title', 'schedule', 'timeZone', 'input', 'optional'])
export const EXAMPLE_KEYS = new Set(['title', 'input'])

/** The package's limits (§2). */
export const MAX_CONNECTORS = 32
export const MIN_OPTIONS = 2
export const MAX_OPTIONS = 8
export const MAX_TRIGGERS = 8
export const MAX_TRIGGER_EVENTS = 8
export const MAX_SCHEDULES = 8
export const MAX_EXAMPLES = 8
export const README_MAX_BYTES = 64 * 1024
export const EXAMPLE_MAX_BYTES = 256 * 1024

/** The most characters of a title, a summary and a `why`. */
export const MAX_TITLE_CHARS = 128
export const MAX_SUMMARY_CHARS = 512
export const MAX_WHY_CHARS = 256

/** mesher's cron limits (`crates/domain/src/cron/job.rs`). */
export const MAX_SCHEDULE_CHARS = 100
export const MAX_INPUT_BYTES = 64 * 1024

/** The most bytes of a `workflow.json`, of an example's input, and of `workflow.settings` (§1). */
export const WORKFLOW_FILE_MAX_BYTES = 256 * 1024
export const SETTINGS_SCHEMA_MAX_BYTES = 32 * 1024
export const SETTINGS_MAX_BYTES = 64 * 1024

/** `mesher-manifest`'s workflow limits (`crates/mesher-manifest/src/workflow.rs`). */
export const MAX_STEPS = 64
export const STEP_NAME_MAX_LEN = 64
export const MAX_USES = 32
export const MAX_RETRIES = 3

/** The keys of a manifest's `workflow` block, and of one of its steps. */
export const WORKFLOW_SPEC_KEYS = new Set(['start', 'input', 'steps', 'uses', 'settings'])
export const STEP_KEYS = new Set(['name', 'title', 'description', 'ok', 'err', 'retries'])

/** The connectors every host has, which a workflow uses without listing them. */
export const BUILT_IN_CONNECTORS = new Set(['cron', 'workflows', 'time', 'math', 'hash', 'strings', 'slices', 'manage'])

const REPO_RE = /^[A-Za-z0-9][A-Za-z0-9-]{0,38}\/(?!\.\.?$)[A-Za-z0-9._-]{1,100}$/
const HOOK_NAME_RE = /^[a-z][a-z0-9_-]{0,63}$/
const EVENT_NAME_RE = /^[a-z][a-z0-9._-]{0,63}$/
const CHOICE_RE = /^[a-z][a-z0-9_-]{0,63}$/
const STEP_NAME_RE = /^[a-z][a-z0-9_]*$/
/** Property names that look like a credential, which settings never hold (§1): `is_secret_name`. */
const SECRET_NAME_RE = /token|secret|password|apikey|api_key|api-key/i
/** The values a schema holds as data, not as schemas: `DATA_KEYWORDS`. */
const DATA_KEYWORDS = new Set(['const', 'enum', 'examples', 'default'])
export const PATH_MAX_LEN = 255

const fail = (reason) => ({ ok: false, reason })
const isPlainObject = (value) => typeof value === 'object' && value !== null && !Array.isArray(value)
const bytes = (text) => Buffer.byteLength(text, 'utf8')
const unknownKeys = (object, keys) => Object.keys(object).filter((key) => !keys.has(key))
const quoted = (keys) => keys.map((key) => `"${key}"`).join(', ')
/** `Found::text`: not blank, and at most `max` characters. */
const isText = (value, max) => typeof value === 'string' && value.trim() !== '' && [...value].length <= max

/** Parses JSON that must be an object, or says why it is not one. */
export function jsonObject(source, path) {
  if (source === null || source === undefined) return fail(`No ${path} in this repository.`)
  let doc
  try {
    doc = JSON.parse(source)
  } catch (error) {
    return fail(`${path} is not valid JSON: ${error.message}`)
  }
  return isPlainObject(doc) ? { ok: true, doc } : fail(`${path} must be a JSON object.`)
}

/**
 * Reads a repository's `mesher-workflows.json`: `{ ok, workflows: [path, …] }`,
 * the `workflow.json` paths it lists, or why it lists none.
 */
export function parseWorkflowIndex(source) {
  const read = jsonObject(source, WORKFLOW_INDEX_FILE)
  if (!read.ok) return read
  const { doc } = read
  const bad = (why) => fail(`${WORKFLOW_INDEX_FILE}: ${why}`)
  const unknown = unknownKeys(doc, WORKFLOW_INDEX_KEYS)
  if (unknown.length > 0) return bad(`holds only "$schema", "manifestVersion" and "workflows", not ${quoted(unknown)}.`)
  if (doc.$schema !== undefined && typeof doc.$schema !== 'string') return bad('"$schema" must be a string.')
  if (doc.manifestVersion !== WORKFLOW_MANIFEST_VERSION) return bad(`"manifestVersion" must be ${WORKFLOW_MANIFEST_VERSION}.`)
  if (!Array.isArray(doc.workflows) || doc.workflows.length === 0) {
    return bad('"workflows" lists each workflow as { "package": "workflows/<name>/workflow.json" }, at least one.')
  }
  if (doc.workflows.length > WORKFLOW_INDEX_MAX) return bad(`lists ${doc.workflows.length} workflows, at most ${WORKFLOW_INDEX_MAX} are allowed.`)
  const paths = []
  for (const entry of doc.workflows) {
    if (!isPlainObject(entry) || Object.keys(entry).length !== 1 || typeof entry.package !== 'string') {
      return bad('each workflow is { "package": "<path>/workflow.json" } and nothing else.')
    }
    const path = entry.package
    const problem = pathProblem(path)
    if (problem) return bad(`${problem}.`)
    if (path !== WORKFLOW_FILE && !path.endsWith(`/${WORKFLOW_FILE}`)) return bad(`"${path}" is not a ${WORKFLOW_FILE}.`)
    if (paths.includes(path)) return bad(`"${path}" is listed twice.`)
    paths.push(path)
  }
  return { ok: true, workflows: paths }
}

/** `check_path`: null, or why `path` is not a relative path a package may name. */
export function pathProblem(path) {
  const relative =
    typeof path === 'string' &&
    path !== '' &&
    bytes(path) <= PATH_MAX_LEN &&
    !path.includes('\\') &&
    !/\p{Cc}/u.test(path) &&
    path.split('/').every((segment) => segment !== '' && segment !== '.' && segment !== '..')
  return relative
    ? null
    : `${JSON.stringify(path ?? null)} is not a relative path of at most ${PATH_MAX_LEN} bytes with no empty, "." or ".." segment and no backslash`
}

/**
 * A path a package names, relative to the package file: `{ ok, path }`, the
 * path from the repository's root, or why it is not one (`check_path`).
 */
export function packagePath(value, packageFile) {
  const problem = pathProblem(value)
  if (problem) return fail(`${problem}.`)
  const dir = packageFile.includes('/') ? packageFile.slice(0, packageFile.lastIndexOf('/') + 1) : ''
  return { ok: true, path: `${dir}${value}` }
}

/** `path` with each segment percent-encoded, for a raw URL. */
export const urlPath = (path) => path.split('/').map(encodeURIComponent).join('/')

/**
 * A JSON pointer into settings, such as `/llm/provider` (`is_json_pointer`,
 * not empty): its segments, or null.
 */
export function pointerSegments(pointer) {
  if (typeof pointer !== 'string' || !pointer.startsWith('/') || /~(?![01])/.test(pointer)) return null
  return pointer
    .slice(1)
    .split('/')
    .map((segment) => segment.replaceAll('~1', '/').replaceAll('~0', '~'))
}

/** The value at `segments` in `value`, or undefined. */
export function valueAt(value, segments) {
  let at = value
  for (const segment of segments) {
    if (!isPlainObject(at) || !Object.hasOwn(at, segment)) return undefined
    at = at[segment]
  }
  return at
}

// ---------------------------------------------------------------------------
// Cron, as mesher reads a schedule (`crates/domain/src/cron/schedule.rs`).

const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec']
const WEEKDAYS = ['sun', 'mon', 'tue', 'wed', 'thu', 'fri', 'sat']
const FIELDS = [
  { label: 'minute', min: 0, max: 59, names: [], from: 0 },
  { label: 'hour', min: 0, max: 23, names: [], from: 0 },
  { label: 'day of month', min: 1, max: 31, names: [], from: 0 },
  { label: 'month', min: 1, max: 12, names: MONTHS, from: 1 },
  { label: 'day of week', min: 0, max: 7, names: WEEKDAYS, from: 0 },
]
const MACROS = new Map([
  ['@hourly', '0 * * * *'],
  ['@daily', '0 0 * * *'],
  ['@midnight', '0 0 * * *'],
  ['@weekly', '0 0 * * 0'],
  ['@monthly', '0 0 1 * *'],
  ['@yearly', '0 0 1 1 *'],
  ['@annually', '0 0 1 1 *'],
])
/** The most days each month can have. */
const MONTH_DAYS = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]

/** One number of `field`, by digits or name; throws why not. */
function fieldNumber(field, text) {
  const named = field.names.indexOf(text.toLowerCase())
  if (named !== -1) return field.from + named
  const n = /^\d+$/.test(text) ? Number(text) : Number.NaN
  if (!(n >= field.min && n <= field.max)) throw new Error(`${field.label}: ${JSON.stringify(text)} is not a number from ${field.min} to ${field.max}`)
  return n
}

/** The numbers one field lists; throws why not. */
function fieldValues(field, text) {
  const values = new Set()
  for (const item of text.split(',')) {
    const [range, stepText, extra] = item.split('/')
    const step = stepText === undefined ? 1 : /^\d+$/.test(stepText) ? Number(stepText) : 0
    if (step < 1 || extra !== undefined) throw new Error(`${field.label}: ${JSON.stringify(stepText ?? item)} is not a step`)
    let from
    let to
    if (range === '*') {
      ;[from, to] = [field.min, field.max]
    } else if (range.includes('-')) {
      const [a, b] = range.split('-', 2)
      ;[from, to] = [fieldNumber(field, a), fieldNumber(field, b)]
    } else {
      from = fieldNumber(field, range)
      to = stepText === undefined ? from : field.max
    }
    if (from > to) throw new Error(`${field.label}: ${JSON.stringify(range)} runs backwards`)
    for (let n = from; n <= to; n += step) values.add(n)
  }
  return values
}

/**
 * null, or why mesher refuses `expression` as a schedule: five fields or a
 * macro, each field in range, and a day of the month that some month has.
 */
export function cronProblem(expression) {
  if (typeof expression !== 'string' || expression.trim() === '' || expression.length > MAX_SCHEDULE_CHARS) {
    return `a schedule is a cron expression of 1 to ${MAX_SCHEDULE_CHARS} characters`
  }
  const trimmed = expression.trim()
  if (trimmed.startsWith('@') && !MACROS.has(trimmed)) return `${trimmed}: not a known macro`
  const fields = (MACROS.get(trimmed) ?? trimmed).split(/\s+/)
  if (fields.length !== 5) return 'expected five fields: minute hour day-of-month month day-of-week'
  let values
  try {
    values = fields.map((text, i) => fieldValues(FIELDS[i], text))
  } catch (error) {
    return error.message
  }
  const [, , days, months, weekdays] = values
  const daysStar = fields[2].startsWith('*')
  const weekdaysStar = fields[4].startsWith('*')
  // Vixie cron: with neither day field `*`, either matching is enough.
  const either = !daysStar && !weekdaysStar && weekdays.size > 0
  const fits = [...months].some((month) => [...days].some((day) => day <= MONTH_DAYS[month - 1]))
  return either || fits ? null : 'it never fires'
}

/** Whether `zone` is an IANA time zone, such as `Europe/Istanbul` or `UTC`. */
export function isTimeZone(zone) {
  if (typeof zone !== 'string' || zone === '' || zone.length > 64) return false
  try {
    new Intl.DateTimeFormat('en', { timeZone: zone })
    return true
  } catch {
    return false
  }
}

// ---------------------------------------------------------------------------
// JSON Schema: the part a workflow's `input` and `settings` use.

/** The keywords `schemaErrors` checks. */
const CHECKED = new Set([
  'type', 'enum', 'const', 'properties', 'required', 'additionalProperties', 'patternProperties', 'propertyNames',
  'minProperties', 'maxProperties', 'items', 'prefixItems', 'minItems', 'maxItems', 'uniqueItems', 'contains',
  'minLength', 'maxLength', 'pattern', 'minimum', 'maximum', 'exclusiveMinimum', 'exclusiveMaximum', 'multipleOf',
  'anyOf', 'oneOf', 'allOf', 'not', 'if', 'then', 'else', '$ref',
])
/** The keywords that say something about a schema but do not constrain a value. */
const ANNOTATIONS = new Set([
  '$schema', '$id', '$comment', '$defs', 'definitions', 'title', 'description', 'default', 'examples', 'format',
  'readOnly', 'writeOnly', 'deprecated', 'contentMediaType', 'contentEncoding', 'x-order',
])

const typeOf = (value) => (value === null ? 'null' : Array.isArray(value) ? 'array' : typeof value)
const hasType = (value, type) => (type === 'integer' ? Number.isInteger(value) : typeOf(value) === type)
const equal = (a, b) => JSON.stringify(canonical(a)) === JSON.stringify(canonical(b))
const canonical = (value) =>
  isPlainObject(value)
    ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, canonical(value[key])]))
    : Array.isArray(value)
      ? value.map(canonical)
      : value

/** The schema a local `$ref` (`#`, `#/$defs/x`) points at, or undefined. */
function resolveRef(root, ref) {
  if (ref === '#') return root
  const segments = pointerSegments(ref.startsWith('#') ? ref.slice(1) : '')
  return segments ? valueAt(root, segments) : undefined
}

/**
 * Checks `value` against `schema` (draft 2020-12, the keywords above):
 * `{ errors, unchecked }`, the first few ways it fails, as `<pointer>: why`,
 * and the keywords it uses that this does not check. A remote `$ref`, or a
 * keyword not checked, is listed in `unchecked`, not taken as a failure.
 */
export function schemaErrors(schema, value) {
  const errors = []
  const unchecked = new Set()
  const at = (path) => path || '/'
  const walk = (node, data, path, depth) => {
    if (errors.length >= 8) return
    if (node === true || node === undefined) return
    if (node === false) {
      errors.push(`${at(path)}: no value is allowed here`)
      return
    }
    if (!isPlainObject(node) || depth > 32) {
      unchecked.add(depth > 32 ? '(depth)' : '(not a schema)')
      return
    }
    const failed = (why) => errors.push(`${at(path)}: ${why}`)
    for (const key of Object.keys(node)) if (!CHECKED.has(key) && !ANNOTATIONS.has(key)) unchecked.add(key)
    if (typeof node.$ref === 'string') {
      const target = resolveRef(schema, node.$ref)
      if (target === undefined) unchecked.add(`$ref ${node.$ref}`)
      else walk(target, data, path, depth + 1)
    }
    if (node.type !== undefined) {
      const types = Array.isArray(node.type) ? node.type : [node.type]
      if (!types.some((type) => hasType(data, type))) return failed(`must be ${types.join(' or ')}, not ${typeOf(data)}`)
    }
    if (Array.isArray(node.enum) && !node.enum.some((option) => equal(option, data))) failed(`must be one of ${JSON.stringify(node.enum)}`)
    if ('const' in node && !equal(node.const, data)) failed(`must be ${JSON.stringify(node.const)}`)
    for (const key of ['allOf', 'anyOf', 'oneOf']) {
      if (!Array.isArray(node[key])) continue
      if (key === 'allOf') {
        for (const part of node[key]) walk(part, data, path, depth + 1)
        continue
      }
      const passing = node[key].filter((part) => matches(schema, part, data)).length
      if (key === 'anyOf' && passing === 0) failed('matches none of "anyOf"')
      if (key === 'oneOf' && passing !== 1) failed(`matches ${passing} of "oneOf", not exactly one`)
    }
    if (node.not !== undefined && matches(schema, node.not, data)) failed('matches "not"')
    if (node.if !== undefined) {
      const branch = matches(schema, node.if, data) ? node.then : node.else
      walk(branch, data, path, depth + 1)
    }
    if (typeof data === 'string') {
      const length = [...data].length
      if (typeof node.minLength === 'number' && length < node.minLength) failed(`must have at least ${node.minLength} characters`)
      if (typeof node.maxLength === 'number' && length > node.maxLength) failed(`must have at most ${node.maxLength} characters`)
      if (typeof node.pattern === 'string' && !safeRegExp(node.pattern)?.test(data)) failed(`must match ${JSON.stringify(node.pattern)}`)
    }
    if (typeof data === 'number') {
      if (typeof node.minimum === 'number' && data < node.minimum) failed(`must be at least ${node.minimum}`)
      if (typeof node.maximum === 'number' && data > node.maximum) failed(`must be at most ${node.maximum}`)
      if (typeof node.exclusiveMinimum === 'number' && data <= node.exclusiveMinimum) failed(`must be over ${node.exclusiveMinimum}`)
      if (typeof node.exclusiveMaximum === 'number' && data >= node.exclusiveMaximum) failed(`must be under ${node.exclusiveMaximum}`)
      if (typeof node.multipleOf === 'number' && node.multipleOf > 0 && !Number.isInteger(data / node.multipleOf)) failed(`must be a multiple of ${node.multipleOf}`)
    }
    if (Array.isArray(data)) {
      if (typeof node.minItems === 'number' && data.length < node.minItems) failed(`must have at least ${node.minItems} items`)
      if (typeof node.maxItems === 'number' && data.length > node.maxItems) failed(`must have at most ${node.maxItems} items`)
      if (node.uniqueItems === true && new Set(data.map((item) => JSON.stringify(canonical(item)))).size !== data.length) failed('must not repeat an item')
      const prefix = Array.isArray(node.prefixItems) ? node.prefixItems : []
      prefix.forEach((part, i) => i < data.length && walk(part, data[i], `${path}/${i}`, depth + 1))
      if (node.items !== undefined) data.slice(prefix.length).forEach((item, i) => walk(node.items, item, `${path}/${i + prefix.length}`, depth + 1))
      if (node.contains !== undefined && !data.some((item) => matches(schema, node.contains, item))) {
        failed('has no item that matches "contains"')
      }
    }
    if (isPlainObject(data)) {
      const keys = Object.keys(data)
      if (typeof node.minProperties === 'number' && keys.length < node.minProperties) failed(`must have at least ${node.minProperties} properties`)
      if (typeof node.maxProperties === 'number' && keys.length > node.maxProperties) failed(`must have at most ${node.maxProperties} properties`)
      for (const key of Array.isArray(node.required) ? node.required : []) {
        if (!Object.hasOwn(data, key)) errors.push(`${path}/${escape(key)} is required`)
      }
      const properties = isPlainObject(node.properties) ? node.properties : {}
      const patterns = isPlainObject(node.patternProperties) ? Object.entries(node.patternProperties) : []
      for (const key of keys) {
        const where = `${path}/${escape(key)}`
        if (node.propertyNames !== undefined) walk(node.propertyNames, key, where, depth + 1)
        const matched = patterns.filter(([pattern]) => safeRegExp(pattern)?.test(key))
        for (const [, part] of matched) walk(part, data[key], where, depth + 1)
        if (Object.hasOwn(properties, key)) walk(properties[key], data[key], where, depth + 1)
        else if (matched.length === 0 && node.additionalProperties !== undefined) {
          if (node.additionalProperties === false) errors.push(`${where} is not allowed`)
          else walk(node.additionalProperties, data[key], where, depth + 1)
        }
      }
    }
  }
  walk(schema, value, '', 0)
  return { errors, unchecked: [...unchecked] }
}

/**
 * Whether `data` holds to `part`, a sub-schema of `root`: checked on its own,
 * with the root's `$defs` and `definitions` for its `$ref`s.
 */
function matches(root, part, data) {
  const defs = Object.fromEntries(['$defs', 'definitions'].filter((key) => isPlainObject(root[key])).map((key) => [key, root[key]]))
  return schemaErrors(isPlainObject(part) ? { ...defs, ...part } : { ...defs, allOf: [part] }, data).errors.length === 0
}
const escape = (key) => key.replaceAll('~', '~0').replaceAll('/', '~1')

/** `pattern` as a Unicode RegExp, or null when JavaScript cannot read it. */
function safeRegExp(pattern) {
  try {
    return new RegExp(pattern, 'u')
  } catch {
    return null
  }
}

/**
 * null, or why `workflow.settings` is refused (§1, `settings_violations`): a
 * JSON Schema of at most 32 KiB that holds no secret, anywhere in it but in
 * the values it holds as data (`const`, `enum`, `examples`, `default`): no
 * `writeOnly: true`, no `format: "password"`, and no property named like a
 * token, a secret, a password or an API key. Credentials belong to
 * connectors.
 */
export function settingsSchemaProblem(schema) {
  if (!isPlainObject(schema) && typeof schema !== 'boolean') return 'settings must be a JSON Schema'
  const size = bytes(JSON.stringify(schema))
  if (size > SETTINGS_SCHEMA_MAX_BYTES) return `the settings schema takes ${size} bytes as JSON, over the limit of ${SETTINGS_SCHEMA_MAX_BYTES}`
  return secretProblem(schema, '')
}

/** The first place in `value`, part of a settings schema at `at`, that could hold a secret, or null. */
function secretProblem(value, at) {
  const where = `settings${at}`
  if (Array.isArray(value)) {
    for (const [i, item] of value.entries()) {
      const problem = secretProblem(item, `${at}/${i}`)
      if (problem) return problem
    }
    return null
  }
  if (!isPlainObject(value)) return null
  if (value.writeOnly === true) return `${where}/writeOnly: settings are not secret: a write-only value belongs to a connector's credentials`
  if (value.format === 'password') return `${where}/format: settings are not secret: a password belongs to a connector's credentials`
  for (const [key, child] of Object.entries(value)) {
    if (DATA_KEYWORDS.has(key)) continue
    const path = `${at}/${escape(key)}`
    if ((key === 'properties' || key === 'patternProperties') && isPlainObject(child)) {
      const name = Object.keys(child).find((candidate) => SECRET_NAME_RE.test(candidate))
      if (name !== undefined) {
        return `settings${path}/${escape(name)}: "${name}" looks like a credential (token, secret, password or API key): settings are not secret, so it belongs to a connector`
      }
    }
    const problem = secretProblem(child, path)
    if (problem) return problem
  }
  return null
}

/** Whether `schema` declares a property at `segments`, through `properties`. */
export function declaresSetting(schema, segments) {
  let at = schema
  for (const segment of segments) {
    if (!isPlainObject(at?.properties) || !Object.hasOwn(at.properties, segment)) return false
    at = at.properties[segment]
  }
  return true
}

// ---------------------------------------------------------------------------
// The manifest's `workflow` block.

/**
 * null, or why the `workflow` block of a manifest is refused:
 * `WorkflowSpec`'s fields (it denies unknown ones), `violations()`, and the
 * `settings` rules of §1.
 */
export function workflowSpecProblem(spec) {
  if (!isPlainObject(spec)) return 'the manifest has no "workflow" block, so it is not a workflow'
  const unknown = unknownKeys(spec, WORKFLOW_SPEC_KEYS)
  if (unknown.length > 0) return `"workflow" holds no ${quoted(unknown)}`
  if (typeof spec.start !== 'string') return '"workflow.start" names the first step'
  if (spec.input !== undefined && !isPlainObject(spec.input) && typeof spec.input !== 'boolean') return '"workflow.input" is a JSON Schema'
  const steps = Array.isArray(spec.steps) ? spec.steps : []
  if (steps.length === 0 || steps.length > MAX_STEPS) return `a workflow has 1 to ${MAX_STEPS} steps`
  const names = new Set()
  for (const [i, step] of steps.entries()) {
    if (!isPlainObject(step)) return `workflow.steps/${i} must be an object`
    const extra = unknownKeys(step, STEP_KEYS)
    if (extra.length > 0) return `workflow.steps/${i} holds no ${quoted(extra)}`
    const { name } = step
    if (typeof name !== 'string' || name.length > STEP_NAME_MAX_LEN || !STEP_NAME_RE.test(name)) {
      return `workflow.steps/${i}: ${JSON.stringify(name ?? null)} is not a step name: lowercase letters, digits and underscores, starting with a letter, at most ${STEP_NAME_MAX_LEN}`
    }
    if (names.has(name)) return `two steps are called ${name}`
    names.add(name)
    const retries = step.retries ?? 0
    if (!Number.isInteger(retries) || retries < 0 || retries > MAX_RETRIES) return `${name} makes a failed call again ${JSON.stringify(retries)} times; at most ${MAX_RETRIES}`
    for (const key of ['ok', 'err']) {
      if (step[key] !== undefined && !(Array.isArray(step[key]) && step[key].every((target) => typeof target === 'string'))) return `${name}: "${key}" lists step names`
    }
  }
  for (const step of steps) {
    for (const target of [...(step.ok ?? []), ...(step.err ?? [])]) {
      if (!names.has(target)) return `${step.name} leads to ${target}, which is not declared`
    }
  }
  if (!names.has(spec.start)) return `the start step ${JSON.stringify(spec.start)} is not declared`
  const uses = spec.uses ?? []
  if (!Array.isArray(uses)) return '"workflow.uses" lists connector names'
  if (uses.length > MAX_USES) return `a workflow names at most ${MAX_USES} connectors it uses, not ${uses.length}`
  const used = new Set()
  for (const name of uses) {
    if (typeof name !== 'string' || !CONNECTOR_ID_RE.test(name)) return `"workflow.uses": ${JSON.stringify(name)} is not a connector name`
    if (used.has(name)) return `"workflow.uses": ${name} is named twice`
    used.add(name)
  }
  return spec.settings === undefined ? null : settingsSchemaProblem(spec.settings)
}

// ---------------------------------------------------------------------------
// The package.

/** One entry of `connectors`, parsed, or `{ problem }`. */
function connectorEntry(entry, i) {
  const at = `connectors/${i}`
  if (!isPlainObject(entry)) return { problem: `${at} must be an object` }
  const choice = 'choice' in entry
  const extra = unknownKeys(entry, choice ? CHOICE_KEYS : CONNECTOR_KEYS)
  if (extra.length > 0) return { problem: `${at}: a ${choice ? 'choice' : 'connector'} holds no ${quoted(extra)}` }
  if (!isText(entry.why, MAX_WHY_CHARS)) return { problem: `${at}: "why" says, in 1 to ${MAX_WHY_CHARS} characters, what the workflow uses it for` }
  if (!choice) {
    const problem = memberProblem(entry, at)
    if (problem) return { problem }
    if (entry.optional !== undefined && typeof entry.optional !== 'boolean') return { problem: `${at}: "optional" is true or false` }
    return { connector: { name: entry.name, repo: entry.repo, why: entry.why, ...(entry.optional ? { optional: true } : {}) } }
  }
  if (typeof entry.choice !== 'string' || !CHOICE_RE.test(entry.choice)) {
    return { problem: `${at}: "choice" ${JSON.stringify(entry.choice ?? null)} is a name: lowercase letters, digits, '_' and '-', starting with a letter` }
  }
  const segments = pointerSegments(entry.setting)
  if (!segments) return { problem: `${at}: "setting" is the JSON pointer in settings the choice is kept at, such as "/llm/provider"` }
  const options = Array.isArray(entry.options) ? entry.options : []
  if (options.length < MIN_OPTIONS || options.length > MAX_OPTIONS) return { problem: `${at}: "options" lists ${MIN_OPTIONS} to ${MAX_OPTIONS} connectors to pick from` }
  const picked = []
  for (const [n, option] of options.entries()) {
    const where = `${at}/options/${n}`
    if (!isPlainObject(option)) return { problem: `${where} must be an object` }
    const unknown = unknownKeys(option, OPTION_KEYS)
    if (unknown.length > 0) return { problem: `${where}: an option holds only "name" and "repo", not ${quoted(unknown)}` }
    const problem = memberProblem(option, where)
    if (problem) return { problem }
    picked.push({ name: option.name, repo: option.repo })
  }
  return { choice: { choice: entry.choice, setting: entry.setting, segments, why: entry.why, options: picked } }
}

/** null, or why a connector's `name` and `repo` are not one. */
function memberProblem(entry, at) {
  if (typeof entry.name !== 'string' || !CONNECTOR_ID_RE.test(entry.name)) return `${at}: ${JSON.stringify(entry.name ?? null)} is not a connector name`
  if (typeof entry.repo !== 'string' || !REPO_RE.test(entry.repo)) return `${at}: "repo" is the GitHub repository that publishes ${entry.name}, as "owner/name"`
  return null
}

/**
 * The package's `connectors`: `{ entries, connectors, choices }`, every
 * entry in the order written and the two kinds apart, or `{ problem }`.
 */
function parseConnectors(raw) {
  const list = raw ?? []
  if (!Array.isArray(list)) return { problem: '"connectors" must be an array' }
  if (list.length > MAX_CONNECTORS) return { problem: `lists ${list.length} connectors, at most ${MAX_CONNECTORS}` }
  const entries = []
  const connectors = []
  const choices = []
  const names = new Set()
  for (const [i, entry] of list.entries()) {
    const parsed = connectorEntry(entry, i)
    if (parsed.problem) return parsed
    if (parsed.choice) {
      if (choices.some((other) => other.choice === parsed.choice.choice)) return { problem: `connectors/${i}: the choice "${parsed.choice.choice}" is declared twice` }
      if (choices.some((other) => other.setting === parsed.choice.setting)) return { problem: `connectors/${i}: another choice is kept at ${parsed.choice.setting}` }
      choices.push(parsed.choice)
    } else {
      connectors.push(parsed.connector)
    }
    entries.push(parsed.choice ?? parsed.connector)
    for (const member of parsed.choice ? parsed.choice.options : [parsed.connector]) {
      if (names.has(member.name)) return { problem: `connectors/${i}: ${member.name} is listed twice` }
      names.add(member.name)
    }
  }
  return { entries, connectors, choices }
}

/** The package's `triggers`, or `{ problem }`. */
function parseTriggers(raw) {
  const list = raw ?? []
  if (!Array.isArray(list)) return { problem: '"triggers" must be an array' }
  if (list.length > MAX_TRIGGERS) return { problem: `lists ${list.length} triggers, at most ${MAX_TRIGGERS}` }
  const triggers = []
  for (const [i, entry] of list.entries()) {
    const at = `triggers/${i}`
    if (!isPlainObject(entry)) return { problem: `${at} must be an object` }
    const extra = unknownKeys(entry, TRIGGER_KEYS)
    if (extra.length > 0) return { problem: `${at}: a trigger holds no ${quoted(extra)}` }
    if (typeof entry.hook !== 'string' || !HOOK_NAME_RE.test(entry.hook)) return { problem: `${at}: ${JSON.stringify(entry.hook ?? null)} is not a hook name` }
    if (typeof entry.repo !== 'string' || !REPO_RE.test(entry.repo)) return { problem: `${at}: "repo" is the GitHub repository that publishes the hook ${entry.hook}, as "owner/name"` }
    const events = Array.isArray(entry.events) ? entry.events : []
    if (events.length === 0 || events.length > MAX_TRIGGER_EVENTS) return { problem: `${at}: "events" lists 1 to ${MAX_TRIGGER_EVENTS} of the hook's events` }
    for (const event of events) {
      if (typeof event !== 'string' || !EVENT_NAME_RE.test(event)) return { problem: `${at}: ${JSON.stringify(event)} is not an event name` }
    }
    if (new Set(events).size !== events.length) return { problem: `${at}: "events" names an event twice` }
    if (entry.optional !== undefined && typeof entry.optional !== 'boolean') return { problem: `${at}: "optional" is true or false` }
    if (triggers.some((other) => other.hook === entry.hook && other.repo.toLowerCase() === entry.repo.toLowerCase())) {
      return { problem: `${at}: the hook ${entry.hook} of ${entry.repo} is listed twice` }
    }
    triggers.push({ hook: entry.hook, repo: entry.repo, events: [...events], ...(entry.optional ? { optional: true } : {}) })
  }
  return { triggers }
}

/** The package's `schedules`, or `{ problem }`. */
function parseSchedules(raw) {
  const list = raw ?? []
  if (!Array.isArray(list)) return { problem: '"schedules" must be an array' }
  if (list.length > MAX_SCHEDULES) return { problem: `lists ${list.length} schedules, at most ${MAX_SCHEDULES}` }
  const schedules = []
  for (const [i, entry] of list.entries()) {
    const at = `schedules/${i}`
    if (!isPlainObject(entry)) return { problem: `${at} must be an object` }
    const extra = unknownKeys(entry, SCHEDULE_KEYS)
    if (extra.length > 0) return { problem: `${at}: a schedule holds no ${quoted(extra)}` }
    if (!isText(entry.title, MAX_TITLE_CHARS)) return { problem: `${at}: "title" is 1 to ${MAX_TITLE_CHARS} characters` }
    const cron = cronProblem(entry.schedule)
    if (cron) return { problem: `${at}: "schedule": ${cron}` }
    if (entry.timeZone !== undefined && !isTimeZone(entry.timeZone)) return { problem: `${at}: ${JSON.stringify(entry.timeZone)} is not a time zone, such as UTC` }
    if (entry.input !== undefined && bytes(JSON.stringify(entry.input)) > MAX_INPUT_BYTES) return { problem: `${at}: "input" is over ${MAX_INPUT_BYTES} bytes` }
    if (entry.optional !== undefined && typeof entry.optional !== 'boolean') return { problem: `${at}: "optional" is true or false` }
    schedules.push({
      title: entry.title,
      schedule: entry.schedule.trim(),
      ...(entry.timeZone === undefined ? {} : { timeZone: entry.timeZone }),
      ...(entry.input === undefined ? {} : { input: entry.input }),
      ...(entry.optional ? { optional: true } : {}),
    })
  }
  return { schedules }
}

/** The package's `examples`, each input's path from the root, or `{ problem }`. */
function parseExamples(raw, path) {
  const list = raw ?? []
  if (!Array.isArray(list)) return { problem: '"examples" must be an array' }
  if (list.length > MAX_EXAMPLES) return { problem: `lists ${list.length} examples, at most ${MAX_EXAMPLES}` }
  const examples = []
  for (const [i, entry] of list.entries()) {
    const at = `examples/${i}`
    if (!isPlainObject(entry)) return { problem: `${at} must be an object` }
    const extra = unknownKeys(entry, EXAMPLE_KEYS)
    if (extra.length > 0) return { problem: `${at}: an example holds only "title" and "input", not ${quoted(extra)}` }
    if (!isText(entry.title, MAX_TITLE_CHARS)) return { problem: `${at}: "title" is 1 to ${MAX_TITLE_CHARS} characters` }
    const input = packagePath(entry.input, path)
    if (!input.ok) return { problem: `${at}: "input": ${input.reason}` }
    examples.push({ title: entry.title, input: input.path })
  }
  return { examples }
}

/**
 * Reads one `workflow.json` at `path`: `{ ok, workflow }`, its fields with
 * every path it names resolved from the repository's root, or why it is
 * refused. What it names (the manifest, the readme, the icon, the example
 * inputs) is read and checked by the caller, at the release tag.
 */
export function parseWorkflowFile(source, { path = WORKFLOW_FILE } = {}) {
  if (typeof source === 'string' && bytes(source) > WORKFLOW_FILE_MAX_BYTES) {
    return fail(`${path} has ${bytes(source)} bytes, at most ${WORKFLOW_FILE_MAX_BYTES}.`)
  }
  const read = jsonObject(source, path)
  if (!read.ok) return read
  const { doc } = read
  const bad = (why) => fail(`${path}: ${why}.`)
  const unknown = unknownKeys(doc, WORKFLOW_KEYS)
  if (unknown.length > 0) return bad(`a workflow.json holds no ${quoted(unknown)}`)
  if (doc.$schema !== undefined && typeof doc.$schema !== 'string') return bad('"$schema" must be a string')
  if (doc.manifestVersion !== WORKFLOW_MANIFEST_VERSION) return bad(`"manifestVersion" must be ${WORKFLOW_MANIFEST_VERSION}`)
  if (typeof doc.name !== 'string' || !CONNECTOR_ID_RE.test(doc.name)) {
    return bad(`${JSON.stringify(doc.name ?? null)} is not a workflow name: a lowercase letter, then up to 62 lowercase letters, digits or '-'`)
  }
  const manifest = packagePath(doc.manifest, path)
  if (!manifest.ok) return bad(`"manifest": ${manifest.reason.replace(/\.$/, '')}`)
  if (!isText(doc.title, MAX_TITLE_CHARS)) return bad(`"title" is 1 to ${MAX_TITLE_CHARS} characters`)
  if (!isText(doc.summary, MAX_SUMMARY_CHARS)) return bad(`"summary" says what the workflow does, in 1 to ${MAX_SUMMARY_CHARS} characters`)
  const readme = packagePath(doc.readme, path)
  if (!readme.ok) return bad(`"readme": ${readme.reason.replace(/\.$/, '')}`)
  const icon = packagePath(doc.icon, path)
  if (!icon.ok) return bad(`"icon": ${icon.reason.replace(/\.$/, '')}`)
  if (!/\.(svg|png)$/i.test(doc.icon)) return bad(`"icon": ${JSON.stringify(doc.icon)} is neither an .svg nor a .png`)
  const filed = parseClassification(doc.group, doc.category)
  if (!filed.ok) return bad(filed.reason.replace(/\.$/, ''))
  const connectors = parseConnectors(doc.connectors)
  if (connectors.problem) return bad(connectors.problem)
  const triggers = parseTriggers(doc.triggers)
  if (triggers.problem) return bad(triggers.problem)
  const schedules = parseSchedules(doc.schedules)
  if (schedules.problem) return bad(schedules.problem)
  if (doc.settingsExample !== undefined) {
    if (!isPlainObject(doc.settingsExample)) return bad('"settingsExample" is an object, the settings of an example install')
    if (bytes(JSON.stringify(doc.settingsExample)) > SETTINGS_MAX_BYTES) return bad(`"settingsExample" is over ${SETTINGS_MAX_BYTES} bytes`)
  }
  const examples = parseExamples(doc.examples, path)
  if (examples.problem) return bad(examples.problem)
  return {
    ok: true,
    workflow: {
      name: doc.name,
      file: path,
      manifest: manifest.path,
      title: doc.title,
      summary: doc.summary,
      readme: readme.path,
      icon: icon.path,
      iconType: /\.png$/i.test(doc.icon) ? 'image/png' : 'image/svg+xml',
      group: filed.group,
      category: filed.category,
      entries: connectors.entries,
      connectors: connectors.connectors,
      choices: connectors.choices,
      triggers: triggers.triggers,
      schedules: schedules.schedules,
      ...(doc.settingsExample === undefined ? {} : { settingsExample: doc.settingsExample }),
      examples: examples.examples,
    },
  }
}

/**
 * The checks that need the package and its manifest's `workflow` block
 * together: every connector the workflow says it uses is listed (directly
 * or as an option) or built in; `settingsExample` holds to the settings
 * schema and picks an option of each choice; each schedule's input holds to
 * the input schema. `{ problem }` or `{ warnings }`: a schema keyword this
 * cannot check, or a choice kept at a setting the settings schema does not
 * declare, is a warning, not a reason.
 */
export function packageAgainstSpec(workflow, spec) {
  const warnings = []
  const listed = new Set([...workflow.connectors.map((c) => c.name), ...workflow.choices.flatMap((c) => c.options.map((o) => o.name))])
  const missing = (spec.uses ?? []).filter((name) => !listed.has(name) && !BUILT_IN_CONNECTORS.has(name))
  if (missing.length > 0) return { problem: `the workflow uses ${missing.join(', ')}, which "connectors" does not list` }
  const settings = spec.settings
  for (const choice of workflow.choices) {
    if (settings === undefined || !declaresSetting(settings, choice.segments)) {
      warnings.push(`${workflow.file}: the choice "${choice.choice}" is kept at ${choice.setting}, which "workflow.settings" does not declare.`)
    }
  }
  const check = (what, schema, value) => {
    if (schema === undefined) return null
    const { errors, unchecked } = schemaErrors(schema, value)
    if (unchecked.length > 0) warnings.push(`${workflow.file}: ${what} was checked without ${unchecked.join(', ')}, which the catalog does not check.`)
    return errors.length > 0 ? `${what} does not hold to its schema: ${errors.join('; ')}` : null
  }
  if (workflow.settingsExample !== undefined) {
    if (settings === undefined) return { problem: '"settingsExample" is given, but the manifest declares no "workflow.settings"' }
    const problem = check('"settingsExample"', settings, workflow.settingsExample)
    if (problem) return { problem }
    for (const choice of workflow.choices) {
      const picked = valueAt(workflow.settingsExample, choice.segments)
      if (picked !== undefined && !choice.options.some((option) => option.name === picked)) {
        return { problem: `"settingsExample" has ${JSON.stringify(picked)} at ${choice.setting}, not one of the options (${choice.options.map((option) => option.name).join(', ')})` }
      }
    }
  }
  for (const [i, schedule] of workflow.schedules.entries()) {
    const problem = schedule.input === undefined ? null : check(`schedules/${i} "input"`, spec.input, schedule.input)
    if (problem) return { problem }
  }
  return { warnings }
}
