// Copyright 2026 Contextual, Inc. https://mesher.sh
// This notice may not be modified or removed.
// SPDX-License-Identifier: Apache-2.0

/**
 * A workflow package, its manifest and the catalogs it resolves against,
 * which the workflows catalog tests share. The IDs are placeholders.
 */

export const SVG = '<svg xmlns="http://www.w3.org/2000/svg"/>'
const SVG_DATA = `data:image/svg+xml;base64,${Buffer.from(SVG).toString('base64')}`

/** A valid `workflow.json`, with `overrides`. */
export const packageDoc = (overrides = {}) => ({
  $schema: 'https://mesher.sh/schemas/mesher-workflow/v1.json',
  manifestVersion: 1,
  name: 'pr-ci-loop',
  manifest: 'manifest.json',
  title: 'CI failure → back to the agent',
  summary: 'When CI fails on a pull request, read the logs and hand a real failure back to the agent.',
  readme: 'README.md',
  icon: 'icon.svg',
  group: 'software',
  category: 'developer-tools',
  connectors: [
    { name: 'github-actions', repo: 'meshersh/mesher-connectors', why: 'Reads the logs of the failed jobs' },
    { name: 'agentrq', repo: 'agentrq/agentrq', why: 'Follows up on the task' },
    {
      choice: 'llm',
      setting: '/llm/provider',
      why: 'Explains the failure',
      options: [
        { name: 'anthropic', repo: 'meshersh/mesher-connectors' },
        { name: 'openai', repo: 'meshersh/mesher-connectors' },
      ],
    },
  ],
  triggers: [{ hook: 'github', repo: 'meshersh/mesher-hooks', events: ['ci.failed'] }],
  schedules: [{ title: 'Every weekday', schedule: '0 9 * * mon-fri', timeZone: 'Europe/Istanbul', input: { repo: 'acme/api' } }],
  settingsExample: { llm: { provider: 'anthropic' }, repos: { 'acme/api': { workspaceId: '0kGogHmaqvZ' } } },
  examples: [{ title: 'A failed Actions run', input: 'examples/ci-failed.json' }],
  ...overrides,
})

/** The `workflow` block of a valid manifest, with `overrides`. */
export const specDoc = (overrides = {}) => ({
  start: 'read_logs',
  input: { type: 'object', properties: { repo: { type: 'string' } }, required: ['repo'] },
  steps: [
    { name: 'read_logs', ok: ['explain'], err: ['explain'], retries: 2 },
    { name: 'explain', title: 'Explain', description: 'Says why it failed.' },
  ],
  uses: ['github-actions', 'agentrq', 'anthropic', 'openai', 'time'],
  settings: {
    type: 'object',
    properties: {
      llm: { type: 'object', properties: { provider: { enum: ['anthropic', 'openai'] } }, required: ['provider'] },
      repos: { type: 'object', additionalProperties: { type: 'object', properties: { workspaceId: { type: 'string', minLength: 11, maxLength: 11 } } } },
    },
    required: ['llm'],
  },
  ...overrides,
})

/** A valid workflow manifest, with `overrides` and `spec` as its workflow block. */
export const manifestDoc = (overrides = {}, spec = specDoc()) => ({
  manifestVersion: 1,
  name: 'pr-ci-loop',
  group: 'software',
  category: 'developer-tools',
  title: 'PR CI loop',
  version: '0.1.0',
  mcpVersion: '2026-07-28',
  description: 'Hands CI failures back to the agent.',
  instructions: 'Start a run with the repository.',
  icons: [{ src: SVG_DATA, mimeType: 'image/svg+xml' }],
  workflow: spec,
  ...overrides,
})

/** A connector catalog listing the connectors the package names. */
export const connectorCatalog = () => ({
  repositories: [
    {
      full_name: 'meshersh/mesher-connectors',
      connectors: [{ name: 'anthropic' }, { name: 'openai' }],
      remotes: [{ name: 'github' }, { name: 'github-actions' }],
    },
    { full_name: 'agentrq/agentrq', remote: { name: 'agentrq', url: 'https://mcp.agentrq.com/mcp' } },
  ],
})

/** A hooks catalog listing the github hook. */
export const hooksCatalog = () => ({
  repositories: [
    {
      full_name: 'meshersh/mesher-hooks',
      hooks: [
        { name: 'github', events: [{ name: 'ci.failed' }, { name: 'pr.opened' }] },
        { name: 'buildkite', events: [{ name: 'build.failed' }] },
      ],
    },
  ],
})
