// Copyright 2027 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * The files a workflows repository publishes, and whether they are those
 * files.
 *
 * A workflow is a mesher component whose manifest has a `workflow` block
 * (mesher-sdk `workflow`). Its package, `workflow.json`, sits next to that
 * manifest and says what an import sets up around it: the connectors it
 * calls, the intakes and schedules that start it, an example of its settings
 * and inputs to try it with. A repository with the `mesher-workflow` topic
 * lists its packages in a `mesher-workflows.json` at its root.
 *
 * The shape of both files, and of the manifest's `workflow` block, is
 * meshersh/mesher's JSON Schemas (`schemas/` here holds copies, which
 * `scripts/sync-schemas.mjs` keeps in step). What a schema cannot say is
 * written out below, as mesher-manifest's `package` module
 * (`validate_index`, `validate_package`) and its `WorkflowSpec::violations`
 * and `settings_violations` check it: blank text, paths in bytes, names
 * listed twice, cron, time zones, the graph of steps, secrets in settings,
 * and the cross-checks between a package and its manifest. Two of mesher's
 * own rules go further: a schedule that never fires, and a schedule input
 * over 64 KiB, are refused, since mesher refuses to create such a cron job.
 *
 * Every broken rule is a violation, `{ path, rule, message }`, with the
 * code mesher-manifest's `PackageRule` gives it (`package-uses`,
 * `index-path`, …), so a workflow author reads the same words here, in
 * mesher and in their own CI. A broken rule of the linked manifest is a
 * `package-manifest` violation that quotes the manifest's own code
 * (`workflow-graph`, …).
 *
 * A trigger names its intake in `intake`, or in `hook`, the key's older name.
 * What is read here has it in `hook`, as the catalog still writes it.
 */

import { readFileSync } from 'node:fs'

import { CONNECTOR_ID_RE } from './catalog-rules.mjs'
import { repoKey } from './repo-names.mjs'

/** The file at a repository's root that lists its workflows. */
export const WORKFLOW_INDEX_FILE = 'mesher-workflows.json'

/** The file each workflow's package is. */
export const WORKFLOW_FILE = 'workflow.json'

/** The schemas this checks against: copies of meshersh/mesher's `schemas/`, by role. */
export const SCHEMA_FILES = Object.freeze({
  package: 'mesher-workflow.schema.json',
  index: 'mesher-workflows.schema.json',
  manifest: 'manifest.schema.json',
})

/** Where the copies are: `schemas/` at the repository's root. */
export const SCHEMAS_DIR = new URL('../schemas/', import.meta.url)

/** The copies, parsed. */
export const SCHEMAS = Object.freeze(
  Object.fromEntries(Object.entries(SCHEMA_FILES).map(([role, file]) => [role, JSON.parse(readFileSync(new URL(file, SCHEMAS_DIR), 'utf8'))])),
)

/** mesher-manifest's `PackageRule` codes. */
export const RULE = Object.freeze({
  shape: 'package-shape',
  path: 'package-path',
  file: 'package-file',
  manifest: 'package-manifest',
  name: 'package-name',
  text: 'package-text',
  classification: 'package-classification',
  readme: 'package-readme',
  icon: 'package-icon',
  connectors: 'package-connectors',
  connector: 'package-connector',
  repo: 'package-repo',
  choice: 'package-choice',
  choiceOptions: 'package-choice-options',
  choiceSetting: 'package-choice-setting',
  uses: 'package-uses',
  triggers: 'package-triggers',
  trigger: 'package-trigger',
  triggerEvents: 'package-trigger-events',
  schedules: 'package-schedules',
  cron: 'package-cron',
  timeZone: 'package-time-zone',
  scheduleInput: 'package-schedule-input',
  settingsExample: 'package-settings-example',
  examples: 'package-examples',
  exampleInput: 'package-example-input',
  unknownConnector: 'package-unknown-connector',
  unknownHook: 'package-unknown-hook',
  hookEvent: 'package-hook-event',
  indexShape: 'index-shape',
  indexPath: 'index-path',
  indexDuplicate: 'index-duplicate',
  indexWorkflows: 'index-workflows',
})

/** mesher-manifest's codes for the manifest rules a workflow's manifest breaks. */
export const MANIFEST_RULE = Object.freeze({
  schema: 'manifest-schema',
  workflowShape: 'workflow-shape',
  workflowGraph: 'workflow-graph',
  workflowSettings: 'workflow-settings',
})

/** The catalog's own rules, which mesher-manifest has no code for: the licence, the release, a read, a name. */
export const CATALOG_RULE = Object.freeze({
  license: 'catalog-license',
  release: 'catalog-release',
  read: 'catalog-read',
  duplicateName: 'catalog-duplicate-name',
})

/** The most bytes of a `workflow.json`, its readme and one example's input. */
export const WORKFLOW_FILE_MAX_BYTES = 256 * 1024
export const README_MAX_BYTES = 64 * 1024
export const EXAMPLE_MAX_BYTES = 256 * 1024

/** The most bytes of a path in a package or an index (`check_path`). */
export const PATH_MAX_LEN = 255

/** mesher's cron limits (`crates/domain/src/cron/job.rs`). */
export const MAX_SCHEDULE_CHARS = 100
export const MAX_INPUT_BYTES = 64 * 1024

/** The most bytes of `workflow.settings`, and of the settings themselves (§1). */
export const SETTINGS_SCHEMA_MAX_BYTES = 32 * 1024
export const SETTINGS_MAX_BYTES = 64 * 1024

/** The most characters of a step's name (`STEP_NAME_MAX_LEN`). */
export const STEP_NAME_MAX_LEN = 64

/** The connectors every host has, which a workflow uses without listing them. */
export const BUILT_IN_CONNECTORS = new Set(['cron', 'workflows', 'time', 'math', 'hash', 'strings', 'slices', 'manage'])

const REPO_RE = /^[A-Za-z0-9][A-Za-z0-9-]{0,38}\/(?!\.\.?$)[A-Za-z0-9._-]{1,100}$/
const STEP_NAME_RE = /^[a-z][a-z0-9_]*$/
/** Property names that look like a credential, which settings never hold (§1): `is_secret_name`. */
const SECRET_NAME_RE = /token|secret|password|apikey|api_key|api-key/i
/** The values a schema holds as data, not as schemas: `DATA_KEYWORDS`. */
const DATA_KEYWORDS = new Set(['const', 'enum', 'examples', 'default'])

const isPlainObject = (value) => typeof value === 'object' && value !== null && !Array.isArray(value)
const bytes = (text) => Buffer.byteLength(text, 'utf8')
const escape = (key) => String(key).replaceAll('~', '~0').replaceAll('/', '~1')

// ---------------------------------------------------------------------------
// Violations.

/**
 * One broken rule: `path`, a JSON pointer into the file checked (`''` its
 * root, null when the rule is about no place in it), `rule`, its code, and
 * `message`, what is wrong.
 */
export const violation = (path, rule, message) => ({ path, rule, message })

/** A violation as mesher-manifest prints one: `<pointer>: <message> [<rule>]`. */
export const describeViolation = ({ path, rule, message }) => `${path === null ? '' : `${path || '/'}: `}${message} [${rule}]`

/** Violations, one after the other. */
export const describeViolations = (violations) => violations.map(describeViolation).join('; ')

/** The codes of `violations`, each once, in the order they first come. */
export const rulesOf = (violations) => [...new Set(violations.map((found) => found.rule))]

const refused = (violations) => ({ ok: false, violations })

/** `violations` with each one only once: two keywords can fail the same way at the same place. */
const once = (violations) => {
  const seen = new Set()
  return violations.filter((found) => {
    const key = describeViolation(found)
    return !seen.has(key) && seen.add(key)
  })
}

// ---------------------------------------------------------------------------
// Paths and pointers.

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

/** `path`, relative to the package file `packageFile`, from the repository's root. */
export function packagePath(path, packageFile) {
  const dir = packageFile.includes('/') ? packageFile.slice(0, packageFile.lastIndexOf('/') + 1) : ''
  return `${dir}${path}`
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

/** The value at `segments` in `value`, through objects and arrays, or undefined. */
export function valueAt(value, segments) {
  let at = value
  for (const segment of segments) {
    const found = Array.isArray(at) ? /^(0|[1-9]\d*)$/.test(segment) && Number(segment) < at.length : isPlainObject(at) && Object.hasOwn(at, segment)
    if (!found) return undefined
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
    if (step < 1 || extra !== undefined) throw new Error(`${field.label}: ${JSON.stringify(stepText)} is not a step`)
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
// JSON Schema: the part mesher's schemas, and a workflow's `input` and
// `settings`, use.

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
  // Which tool lists a setting's values: mesher-manifest checks it.
  'x-options',
])
/** Where a schema holds schemas: in a map, in a list, or as the value itself. */
const SCHEMA_MAPS = new Set(['properties', 'patternProperties', '$defs', 'definitions'])
const SCHEMA_LISTS = new Set(['allOf', 'anyOf', 'oneOf', 'prefixItems'])
const SCHEMA_VALUES = new Set(['items', 'additionalProperties', 'propertyNames', 'contains', 'not', 'if', 'then', 'else'])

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
 * Every keyword anywhere in `schema` that `schemaErrors` does not check: a
 * schema it is to enforce, such as mesher's, must use none.
 */
export function uncheckedKeywords(schema) {
  const found = new Set()
  const walk = (node) => {
    if (!isPlainObject(node)) return
    for (const [key, value] of Object.entries(node)) {
      if (!CHECKED.has(key) && !ANNOTATIONS.has(key)) found.add(key)
      if (SCHEMA_MAPS.has(key) && isPlainObject(value)) Object.values(value).forEach(walk)
      if (SCHEMA_LISTS.has(key) && Array.isArray(value)) value.forEach(walk)
      if (SCHEMA_VALUES.has(key)) walk(value)
    }
  }
  walk(schema)
  return [...found]
}

/**
 * Checks `value` against `schema` (draft 2020-12, the keywords above):
 * `{ errors, unchecked }`. `errors` are the first few ways it fails, each
 * `{ path, keyword, message }` with `path` a JSON pointer into `value`;
 * `unchecked` the keywords it uses that this does not check. A remote
 * `$ref`, or a keyword not checked, is listed in `unchecked`, not taken as a
 * failure. Where no branch of an `anyOf` or a `oneOf` holds, the errors are
 * those of the branch that came closest.
 */
export function schemaErrors(schema, value) {
  const errors = []
  const unchecked = new Set()
  const walk = (node, data, path, depth) => {
    if (errors.length >= 8) return
    if (node === true || node === undefined) return
    const failed = (keyword, message) => errors.push({ path, keyword, message })
    if (node === false) return failed('false', 'no value is allowed here')
    if (!isPlainObject(node) || depth > 32) {
      unchecked.add(depth > 32 ? '(depth)' : '(not a schema)')
      return
    }
    for (const key of Object.keys(node)) if (!CHECKED.has(key) && !ANNOTATIONS.has(key)) unchecked.add(key)
    if (typeof node.$ref === 'string') {
      const target = resolveRef(schema, node.$ref)
      if (target === undefined) unchecked.add(`$ref ${node.$ref}`)
      else walk(target, data, path, depth + 1)
    }
    if (node.type !== undefined) {
      const types = Array.isArray(node.type) ? node.type : [node.type]
      if (!types.some((type) => hasType(data, type))) return failed('type', `must be ${types.join(' or ')}, not ${typeOf(data)}`)
    }
    if (Array.isArray(node.enum) && !node.enum.some((option) => equal(option, data))) failed('enum', `must be one of ${JSON.stringify(node.enum)}`)
    if ('const' in node && !equal(node.const, data)) failed('const', `must be ${JSON.stringify(node.const)}`)
    for (const part of Array.isArray(node.allOf) ? node.allOf : []) walk(part, data, path, depth + 1)
    for (const key of ['anyOf', 'oneOf']) {
      if (!Array.isArray(node[key])) continue
      const results = node[key].map((part) => branch(schema, part, data))
      for (const result of results) result.unchecked.forEach((keyword) => unchecked.add(keyword))
      const passing = results.filter((result) => result.errors.length === 0).length
      if (passing === 0) {
        const closest = results.reduce((best, result) => (result.errors.length < best.errors.length ? result : best))
        for (const error of closest.errors) errors.push({ ...error, path: `${path}${error.path}` })
      }
      if (key === 'oneOf' && passing > 1) failed('oneOf', `matches ${passing} of "oneOf", not exactly one`)
    }
    if (node.not !== undefined && matches(schema, node.not, data)) failed('not', 'matches "not"')
    if (node.if !== undefined) {
      const next = matches(schema, node.if, data) ? node.then : node.else
      walk(next, data, path, depth + 1)
    }
    if (typeof data === 'string') {
      const length = [...data].length
      if (typeof node.minLength === 'number' && length < node.minLength) failed('minLength', `must have at least ${node.minLength} characters`)
      if (typeof node.maxLength === 'number' && length > node.maxLength) failed('maxLength', `must have at most ${node.maxLength} characters`)
      if (typeof node.pattern === 'string' && !safeRegExp(node.pattern)?.test(data)) failed('pattern', `${JSON.stringify(data)} does not match ${JSON.stringify(node.pattern)}`)
    }
    if (typeof data === 'number') {
      if (typeof node.minimum === 'number' && data < node.minimum) failed('minimum', `must be at least ${node.minimum}`)
      if (typeof node.maximum === 'number' && data > node.maximum) failed('maximum', `must be at most ${node.maximum}`)
      if (typeof node.exclusiveMinimum === 'number' && data <= node.exclusiveMinimum) failed('exclusiveMinimum', `must be over ${node.exclusiveMinimum}`)
      if (typeof node.exclusiveMaximum === 'number' && data >= node.exclusiveMaximum) failed('exclusiveMaximum', `must be under ${node.exclusiveMaximum}`)
      if (typeof node.multipleOf === 'number' && node.multipleOf > 0 && !Number.isInteger(data / node.multipleOf)) failed('multipleOf', `must be a multiple of ${node.multipleOf}`)
    }
    if (Array.isArray(data)) {
      if (typeof node.minItems === 'number' && data.length < node.minItems) failed('minItems', `must have at least ${node.minItems} items`)
      if (typeof node.maxItems === 'number' && data.length > node.maxItems) failed('maxItems', `must have at most ${node.maxItems} items, not ${data.length}`)
      if (node.uniqueItems === true && new Set(data.map((item) => JSON.stringify(canonical(item)))).size !== data.length) failed('uniqueItems', 'must not repeat an item')
      const prefix = Array.isArray(node.prefixItems) ? node.prefixItems : []
      prefix.forEach((part, i) => i < data.length && walk(part, data[i], `${path}/${i}`, depth + 1))
      if (node.items !== undefined) data.slice(prefix.length).forEach((item, i) => walk(node.items, item, `${path}/${i + prefix.length}`, depth + 1))
      if (node.contains !== undefined && !data.some((item) => matches(schema, node.contains, item))) {
        failed('contains', 'has no item that matches "contains"')
      }
    }
    if (isPlainObject(data)) {
      const keys = Object.keys(data)
      if (typeof node.minProperties === 'number' && keys.length < node.minProperties) failed('minProperties', `must have at least ${node.minProperties} properties`)
      if (typeof node.maxProperties === 'number' && keys.length > node.maxProperties) failed('maxProperties', `must have at most ${node.maxProperties} properties`)
      for (const key of Array.isArray(node.required) ? node.required : []) {
        if (!Object.hasOwn(data, key)) failed('required', `${JSON.stringify(key)} is required`)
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
          if (node.additionalProperties === false) errors.push({ path: where, keyword: 'additionalProperties', message: 'is not allowed here' })
          else walk(node.additionalProperties, data[key], where, depth + 1)
        }
      }
    }
  }
  walk(schema, value, '', 0)
  return { errors, unchecked: [...unchecked] }
}

/**
 * `data` checked against `part`, a sub-schema of `root`, on its own: with
 * the root's `$defs` and `definitions` for its `$ref`s.
 */
function branch(root, part, data) {
  const defs = Object.fromEntries(['$defs', 'definitions'].filter((key) => isPlainObject(root[key])).map((key) => [key, root[key]]))
  return schemaErrors(isPlainObject(part) ? { ...defs, ...part } : { ...defs, allOf: [part] }, data)
}

/** Whether `data` holds to `part`, a sub-schema of `root`. */
const matches = (root, part, data) => branch(root, part, data).errors.length === 0

/** `pattern` as a Unicode RegExp, or null when JavaScript cannot read it. */
function safeRegExp(pattern) {
  try {
    return new RegExp(pattern, 'u')
  } catch {
    return null
  }
}

/** An error of `schemaErrors` as a line: `<pointer>: <message>`. */
export const describeSchemaError = ({ path, message }) => `${path || '/'}: ${message}`

// ---------------------------------------------------------------------------
// The manifest's `workflow` block.

/**
 * `settings_violations`: what in the `workflow.settings` schema `schema`
 * could hold a secret, as `[pointer, message]` pairs. It is at most 32 KiB
 * as JSON, and holds no secret anywhere but in the values it holds as data
 * (`const`, `enum`, `examples`, `default`): no `writeOnly: true`, no
 * `format: "password"`, and no property named like a token, a secret, a
 * password or an API key. Credentials belong to connectors.
 */
export function settingsViolations(schema) {
  const found = []
  const size = bytes(JSON.stringify(schema))
  if (size > SETTINGS_SCHEMA_MAX_BYTES) found.push(['', `the settings schema takes ${size} bytes as JSON, over the limit of ${SETTINGS_SCHEMA_MAX_BYTES}`])
  const secrets = (value, at) => {
    if (Array.isArray(value)) return value.forEach((item, i) => secrets(item, `${at}/${i}`))
    if (!isPlainObject(value)) return
    if (value.writeOnly === true) found.push([`${at}/writeOnly`, "settings are not secret: a write-only value belongs to a connector's credentials"])
    if (value.format === 'password') found.push([`${at}/format`, "settings are not secret: a password belongs to a connector's credentials"])
    for (const [key, child] of Object.entries(value)) {
      if (DATA_KEYWORDS.has(key)) continue
      const path = `${at}/${escape(key)}`
      if ((key === 'properties' || key === 'patternProperties') && isPlainObject(child)) {
        for (const name of Object.keys(child).filter((candidate) => SECRET_NAME_RE.test(candidate))) {
          found.push([`${path}/${escape(name)}`, `${JSON.stringify(name)} looks like a credential (token, secret, password or API key): settings are not secret, so it belongs to a connector`])
        }
      }
      secrets(child, path)
    }
  }
  secrets(schema, '')
  return found
}

/**
 * `WorkflowSpec::violations`, the part the schema cannot say, as
 * `[pointer, message]` pairs: step names, each once; `uses`, each once; the
 * start and every `ok`/`err` target declared; and every step reachable from
 * the start.
 */
export function graphViolations(spec) {
  const found = []
  const names = new Set()
  spec.steps.forEach((step, i) => {
    if (step.name.length > STEP_NAME_MAX_LEN || !STEP_NAME_RE.test(step.name)) {
      found.push([`/steps/${i}/name`, `${JSON.stringify(step.name)} is not a step name: lowercase letters, digits and underscores, starting with a letter, at most ${STEP_NAME_MAX_LEN}`])
    }
    if (names.has(step.name)) found.push([`/steps/${i}/name`, `two steps are called ${step.name}`])
    names.add(step.name)
  })
  const used = new Set()
  for (const [i, name] of (spec.uses ?? []).entries()) {
    if (!CONNECTOR_ID_RE.test(name)) found.push([`/uses/${i}`, `${JSON.stringify(name)} is not a connector id`])
    if (used.has(name)) found.push([`/uses/${i}`, `${name} is named twice`])
    used.add(name)
  }
  if (!names.has(spec.start)) found.push(['/start', `the start step ${JSON.stringify(spec.start)} is not declared`])
  spec.steps.forEach((step, i) => {
    for (const key of ['ok', 'err']) {
      for (const [n, target] of (step[key] ?? []).entries()) {
        if (!names.has(target)) found.push([`/steps/${i}/${key}/${n}`, `${step.name} leads to ${target}, which is not declared`])
      }
    }
  })
  if (names.has(spec.start)) {
    const byName = new Map(spec.steps.map((step) => [step.name, step]))
    const reached = new Set([spec.start])
    const open = [spec.start]
    while (open.length > 0) {
      const step = byName.get(open.pop())
      for (const next of [...(step?.ok ?? []), ...(step?.err ?? [])]) {
        if (!reached.has(next)) {
          reached.add(next)
          open.push(next)
        }
      }
    }
    spec.steps.forEach((step, i) => {
      if (!reached.has(step.name)) found.push([`/steps/${i}`, `${step.name} can never run: no path leads to it from the start`])
    })
  }
  return found
}

/** Whether a manifest uses `value`, a key a workflow does without: present, and not an empty list. */
const uses = (value) => value !== undefined && !(Array.isArray(value) && value.length === 0)

/**
 * The manifest rules a workflow's manifest `manifest` (parsed, with a
 * `workflow` block) breaks, as violations with the manifest's own codes:
 * nothing only a connector has (`workflow-shape`), a `workflow` block of
 * the schema's shape (`manifest-schema`), settings with no secret
 * (`workflow-settings`) and a sound graph (`workflow-graph`).
 */
export function workflowManifestViolations(manifest, { schema = SCHEMAS.manifest } = {}) {
  const found = []
  const keys = [
    ['tools', 'tools of its own (the host adds startRun, getRun, listRuns, cancelRun and sendEvent)'],
    ['auth', 'auth'],
    ['inputs', 'inputs'],
    ['remote', 'a remote server'],
  ]
  for (const [key, what] of keys) {
    if (uses(manifest[key])) found.push(violation(`/${key}`, MANIFEST_RULE.workflowShape, `a workflow has no ${what}`))
  }
  for (const key of ['http', 'fs', 'commands']) {
    if (uses(manifest.permissions?.[key])) {
      found.push(violation(`/permissions/${key}`, MANIFEST_RULE.workflowShape, 'a workflow only handles results: it has no network, files or machine tools'))
    }
  }
  const spec = manifest.workflow
  const shape = schemaErrors({ $defs: schema.$defs, $ref: '#/$defs/workflow' }, spec).errors
  found.push(...shape.map((error) => violation(`/workflow${error.path}`, MANIFEST_RULE.schema, error.message)))
  if (isPlainObject(spec?.settings)) {
    for (const [at, message] of settingsViolations(spec.settings)) found.push(violation(`/workflow/settings${at}`, MANIFEST_RULE.workflowSettings, message))
  }
  if (shape.length === 0) {
    for (const [at, message] of graphViolations(spec)) found.push(violation(`/workflow${at}`, MANIFEST_RULE.workflowGraph, message))
  }
  return found
}

// ---------------------------------------------------------------------------
// The index and the package: their schemas, and the codes of what breaks them.

/** The keywords whose failure means the file is not of its shape at all. */
const SHAPE_KEYWORDS = new Set(['type', 'required', 'additionalProperties', 'oneOf', 'false'])

/** By JSON pointer, the code of a package's schema error that is not about its shape. */
const PACKAGE_RULE_AT = [
  [/^\/name$/, RULE.name],
  [/^\/(manifest|readme)$/, RULE.path],
  [/^\/icon$/, RULE.icon],
  [/^\/(title|summary)$/, RULE.text],
  [/^\/(group|category)$/, RULE.classification],
  [/^\/connectors$/, RULE.connectors],
  [/^\/connectors\/\d+\/why$/, RULE.text],
  [/^\/connectors\/\d+\/(options\/\d+\/)?name$/, RULE.connector],
  [/^\/connectors\/\d+\/(options\/\d+\/)?repo$/, RULE.repo],
  [/^\/connectors\/\d+\/choice$/, RULE.choice],
  [/^\/connectors\/\d+\/setting$/, RULE.choiceSetting],
  [/^\/connectors\/\d+\/options$/, RULE.choiceOptions],
  [/^\/triggers$/, RULE.triggers],
  [/^\/triggers\/\d+\/hook$/, RULE.trigger],
  [/^\/triggers\/\d+\/repo$/, RULE.repo],
  [/^\/triggers\/\d+\/events(\/\d+)?$/, RULE.triggerEvents],
  [/^\/schedules$/, RULE.schedules],
  [/^\/schedules\/\d+\/title$/, RULE.text],
  [/^\/schedules\/\d+\/schedule$/, RULE.cron],
  [/^\/schedules\/\d+\/timeZone$/, RULE.timeZone],
  [/^\/examples$/, RULE.examples],
  [/^\/examples\/\d+\/title$/, RULE.text],
  [/^\/examples\/\d+\/input$/, RULE.path],
]

/**
 * A schema error of a package as a violation, with the code
 * `validate_package` gives it: a path (the icon's included) that is not
 * relative says so in `check_path`'s words, and an icon path that is says
 * it is neither an SVG nor a PNG.
 */
function packageViolation(error, doc) {
  const { path, keyword, message } = error
  if (path.startsWith('/settingsExample')) return violation(path, RULE.settingsExample, message)
  const rule = SHAPE_KEYWORDS.has(keyword) ? RULE.shape : (PACKAGE_RULE_AT.find(([at]) => at.test(path))?.[1] ?? RULE.shape)
  if (rule === RULE.path || rule === RULE.icon) {
    // The schema's path pattern refuses what `check_path` refuses, so only
    // an icon's path can pass it and fail the pattern: by its extension.
    const value = valueAt(doc, pointerSegments(path))
    const notRelative = pathProblem(value)
    return violation(path, notRelative ? RULE.path : RULE.icon, notRelative ?? `${JSON.stringify(value)} is neither an .svg nor a .png`)
  }
  return violation(path, rule, message)
}

/**
 * `doc` with each trigger's intake in `hook`, the key the schema copied from
 * mesher has always had: `{ doc, violations, keyAt }`. A trigger with both
 * keys is a violation, as in mesher-manifest. `keyAt` puts a violation about
 * a trigger's name back at the key the package uses.
 */
function readTriggers(doc) {
  if (!Array.isArray(doc?.triggers)) return { doc, violations: [], keyAt: (found) => found }
  const violations = []
  const renamed = new Set()
  const triggers = doc.triggers.map((trigger, i) => {
    if (!isPlainObject(trigger) || !Object.hasOwn(trigger, 'intake')) return trigger
    const { intake, ...rest } = trigger
    if (Object.hasOwn(trigger, 'hook')) {
      violations.push(violation(`/triggers/${i}`, RULE.shape, 'a trigger names its intake in `intake` or in `hook`, not in both'))
      return rest
    }
    renamed.add(`/triggers/${i}/hook`)
    return { hook: intake, ...rest }
  })
  const keyAt = (found) => (renamed.has(found.path) ? { ...found, path: found.path.replace(/hook$/, 'intake') } : found)
  return { doc: { ...doc, triggers }, violations, keyAt }
}

/** A schema error of an index as a violation, with the code `validate_index` gives it. */
function indexViolation(error, doc) {
  const { path, keyword, message } = error
  if (path === '/workflows' && keyword === 'uniqueItems') return violation(path, RULE.indexDuplicate, 'lists a package twice')
  if (path === '/workflows' && !SHAPE_KEYWORDS.has(keyword)) return violation(path, RULE.indexWorkflows, `an index lists 1 to 256 workflows, not ${doc.workflows.length}`)
  if (/^\/workflows\/\d+\/package$/.test(path) && !SHAPE_KEYWORDS.has(keyword)) {
    const value = valueAt(doc, pointerSegments(path))
    return violation(path, RULE.indexPath, pathProblem(value) ?? `${JSON.stringify(value)} is not a ${WORKFLOW_FILE}`)
  }
  return violation(path, RULE.indexShape, message)
}

/**
 * `source` parsed as JSON: `{ ok, doc }`, or a violation of `rule` that
 * says there is no such file or it is not JSON.
 */
function parseJson(source, file, { missing, invalid }) {
  if (source === null || source === undefined) return refused([violation(null, missing, `there is no ${file}`)])
  try {
    return { ok: true, doc: JSON.parse(source) }
  } catch (error) {
    return refused([violation(null, invalid, `${file} is not JSON: ${error.message}`)])
  }
}

/**
 * Reads a repository's `mesher-workflows.json`: `{ ok, workflows: [path, …] }`,
 * the `workflow.json` paths it lists, or `{ ok: false, violations }`.
 */
export function parseWorkflowIndex(source, { schema = SCHEMAS.index } = {}) {
  const read = parseJson(source, WORKFLOW_INDEX_FILE, { missing: RULE.indexShape, invalid: RULE.indexShape })
  if (!read.ok) return read
  const { doc } = read
  const shape = once(schemaErrors(schema, doc).errors.map((error) => indexViolation(error, doc)))
  if (shape.length > 0) return refused(shape)
  const paths = doc.workflows.map((entry) => entry.package)
  const beyond = paths.flatMap((path, i) => {
    const problem = pathProblem(path)
    return problem ? [violation(`/workflows/${i}/package`, RULE.indexPath, problem)] : []
  })
  return beyond.length > 0 ? refused(beyond) : { ok: true, workflows: paths }
}

/**
 * What `validate_package` checks of a package that the schema cannot: text
 * that is not blank, paths in bytes and with no control character,
 * repository names, connectors, choices, settings and triggers each listed
 * once, cron and time zones, and the size of a schedule's input and of the
 * settings example. A renamed repository's two names are one repository here
 * (`scripts/repo-names.mjs`), which mesher-manifest does not know.
 */
function beyondSchema(doc) {
  const found = []
  const push = (path, rule, message) => found.push(violation(path, rule, message))
  const text = (path, value) => value.trim() === '' && push(path, RULE.text, 'is blank')
  const path = (at, value) => {
    const problem = pathProblem(value)
    if (problem) push(at, RULE.path, problem)
  }
  const repo = (at, value) => REPO_RE.test(value) || push(at, RULE.repo, `${JSON.stringify(value)} is not a repository, owner/name`)
  text('/title', doc.title)
  text('/summary', doc.summary)
  for (const key of ['manifest', 'readme', 'icon']) path(`/${key}`, doc[key])

  const names = new Set()
  const choices = new Set()
  const settings = new Set()
  for (const [i, entry] of (doc.connectors ?? []).entries()) {
    const at = `/connectors/${i}`
    text(`${at}/why`, entry.why)
    const members = 'choice' in entry ? entry.options.map((option, n) => [`${at}/options/${n}`, option]) : [[at, entry]]
    if ('choice' in entry) {
      if (choices.has(entry.choice)) push(`${at}/choice`, RULE.choice, `two choices are called ${entry.choice}`)
      if (settings.has(entry.setting)) push(`${at}/setting`, RULE.choiceSetting, `two choices set ${entry.setting}`)
      choices.add(entry.choice)
      settings.add(entry.setting)
    }
    for (const [where, member] of members) {
      if (names.has(member.name)) push(`${where}/name`, RULE.connector, `${member.name} is listed twice`)
      names.add(member.name)
      repo(`${where}/repo`, member.repo)
    }
  }

  const hooks = new Set()
  for (const [i, trigger] of (doc.triggers ?? []).entries()) {
    const key = `${repoKey(trigger.repo)} ${trigger.hook}`
    if (hooks.has(key)) push(`/triggers/${i}/hook`, RULE.trigger, `${trigger.hook} of ${trigger.repo} is a trigger twice: list its events once`)
    hooks.add(key)
    repo(`/triggers/${i}/repo`, trigger.repo)
  }

  for (const [i, schedule] of (doc.schedules ?? []).entries()) {
    const at = `/schedules/${i}`
    text(`${at}/title`, schedule.title)
    const cron = cronProblem(schedule.schedule)
    if (cron) push(`${at}/schedule`, RULE.cron, cron)
    if (schedule.timeZone !== undefined && !isTimeZone(schedule.timeZone)) push(`${at}/timeZone`, RULE.timeZone, `${JSON.stringify(schedule.timeZone)} is not an IANA time zone, such as UTC`)
    if (schedule.input !== undefined && bytes(JSON.stringify(schedule.input)) > MAX_INPUT_BYTES) push(`${at}/input`, RULE.scheduleInput, `is over ${MAX_INPUT_BYTES} bytes, which mesher's cron refuses`)
  }
  if (doc.settingsExample !== undefined && bytes(JSON.stringify(doc.settingsExample)) > SETTINGS_MAX_BYTES) {
    push('/settingsExample', RULE.settingsExample, `is over ${SETTINGS_MAX_BYTES} bytes, more than settings may hold`)
  }
  for (const [i, example] of (doc.examples ?? []).entries()) {
    text(`/examples/${i}/title`, example.title)
    path(`/examples/${i}/input`, example.input)
  }
  return found
}

/**
 * Reads one `workflow.json` at `path`: `{ ok, workflow }`, its fields with
 * every path it names resolved from the repository's root, or
 * `{ ok: false, violations }`. What it names (the manifest, the readme, the
 * icon, the example inputs) is read and checked by the caller, at the
 * release tag.
 */
export function parseWorkflowFile(source, { path = WORKFLOW_FILE, schema = SCHEMAS.package } = {}) {
  if (typeof source === 'string' && bytes(source) > WORKFLOW_FILE_MAX_BYTES) {
    return refused([violation(null, RULE.shape, `${path} has ${bytes(source)} bytes, at most ${WORKFLOW_FILE_MAX_BYTES}`)])
  }
  const read = parseJson(source, path, { missing: RULE.file, invalid: RULE.shape })
  if (!read.ok) return read
  const { doc, violations, keyAt } = readTriggers(read.doc)
  const shape = once([...violations, ...schemaErrors(schema, doc).errors.map((error) => keyAt(packageViolation(error, doc)))])
  if (shape.length > 0) return refused(shape)
  const beyond = beyondSchema(doc).map(keyAt)
  if (beyond.length > 0) return refused(beyond)

  const entries = (doc.connectors ?? []).map((entry, index) =>
    'choice' in entry
      ? {
          index,
          choice: entry.choice,
          setting: entry.setting,
          segments: pointerSegments(entry.setting),
          why: entry.why,
          options: entry.options.map((option) => ({ name: option.name, repo: option.repo })),
        }
      : { index, name: entry.name, repo: entry.repo, why: entry.why, ...(entry.optional ? { optional: true } : {}) },
  )
  return {
    ok: true,
    workflow: {
      name: doc.name,
      file: path,
      manifest: packagePath(doc.manifest, path),
      title: doc.title,
      summary: doc.summary,
      readme: packagePath(doc.readme, path),
      icon: packagePath(doc.icon, path),
      iconType: /\.png$/i.test(doc.icon) ? 'image/png' : 'image/svg+xml',
      group: doc.group,
      category: doc.category,
      entries,
      connectors: entries.filter((entry) => !('choice' in entry)),
      choices: entries.filter((entry) => 'choice' in entry),
      triggers: (doc.triggers ?? []).map((trigger) => ({ hook: trigger.hook, repo: trigger.repo, events: [...trigger.events], ...(trigger.optional ? { optional: true } : {}) })),
      schedules: (doc.schedules ?? []).map((schedule) => ({
        title: schedule.title,
        schedule: schedule.schedule.trim(),
        ...(schedule.timeZone === undefined ? {} : { timeZone: schedule.timeZone }),
        ...(schedule.input === undefined ? {} : { input: schedule.input }),
        ...(schedule.optional ? { optional: true } : {}),
      })),
      ...(doc.settingsExample === undefined ? {} : { settingsExample: doc.settingsExample }),
      examples: (doc.examples ?? []).map((example) => ({ title: example.title, input: packagePath(example.input, path) })),
    },
  }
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

/**
 * The checks that need the package and its manifest's `workflow` block
 * together: every connector the workflow says it uses is listed (directly
 * or as an option) or built in; `settingsExample` holds to the settings
 * schema and picks an option of each choice it sets; each schedule's input
 * holds to the input schema. `{ violations, warnings }`: a schema keyword
 * this cannot check, or a choice kept at a setting the settings schema does
 * not declare, is a warning, not a violation.
 */
export function packageAgainstSpec(workflow, spec) {
  const violations = []
  const warnings = []
  const listed = new Set([...workflow.connectors.map((c) => c.name), ...workflow.choices.flatMap((c) => c.options.map((o) => o.name))])
  for (const [i, name] of (spec.uses ?? []).entries()) {
    if (!listed.has(name) && !BUILT_IN_CONNECTORS.has(name)) {
      violations.push(
        violation(
          '/connectors',
          RULE.uses,
          `the manifest's workflow.uses/${i} is ${name}, which is neither listed here (directly or as an option) nor built in (${[...BUILT_IN_CONNECTORS].join(', ')})`,
        ),
      )
    }
  }
  const settings = spec.settings
  for (const choice of workflow.choices) {
    if (settings === undefined || !declaresSetting(settings, choice.segments)) {
      warnings.push(`${workflow.file}: the choice "${choice.choice}" is kept at ${choice.setting}, which "workflow.settings" does not declare.`)
    }
  }
  const fits = (at, rule, what, schema, value) => {
    const { errors, unchecked } = schemaErrors(schema, value)
    if (unchecked.length > 0) warnings.push(`${workflow.file}: ${what} was checked without ${unchecked.join(', ')}, which the catalog does not check.`)
    for (const error of errors) violations.push(violation(`${at}${error.path}`, rule, error.message))
  }
  if (workflow.settingsExample !== undefined) {
    if (settings === undefined) {
      violations.push(violation('/settingsExample', RULE.settingsExample, 'the manifest declares no workflow.settings for it to fit'))
    } else {
      fits('/settingsExample', RULE.settingsExample, '"settingsExample"', settings, workflow.settingsExample)
    }
    for (const choice of workflow.choices) {
      const picked = valueAt(workflow.settingsExample, choice.segments)
      const names = choice.options.map((option) => option.name)
      if (picked !== undefined && !names.includes(picked)) {
        violations.push(
          violation(
            `/connectors/${choice.index}/setting`,
            RULE.choiceSetting,
            `the settings example has ${JSON.stringify(picked)} at ${choice.setting}, not one of the options (${names.join(', ')})`,
          ),
        )
      }
    }
  }
  for (const [i, schedule] of workflow.schedules.entries()) {
    if (schedule.input !== undefined && spec.input !== undefined) {
      fits(`/schedules/${i}/input`, RULE.scheduleInput, `schedules/${i} "input"`, spec.input, schedule.input)
    }
  }
  return { violations, warnings }
}
