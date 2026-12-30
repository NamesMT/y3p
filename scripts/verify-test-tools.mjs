#!/usr/bin/env node
/**
 * Shows that a normal build of all that is shipped has nothing of the feature `test-tools`: it is off,
 * and what it adds is not in the libraries. `y3p-vectors` is never shipped and uses it. The same search must find it in a build with the feature.
 */
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'

// The public functions in `crates/y3p-core/src/test_tools.rs`.
const source = readFileSync(new URL('../crates/y3p-core/src/test_tools.rs', import.meta.url), 'utf8')
const tools = Array.from(source.matchAll(/^pub fn (\w+)/gm), ([, name]) => name)
assert.ok(tools.length > 0, 'no functions in test_tools.rs')

/** Gives the features of the core in this build, and the tools that are in its library. */
function build(...options) {
  const output = execFileSync('cargo', [
    'build',
    '--locked',
    '--message-format',
    'json',
    ...options,
  ], {
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'inherit'],
  })
  const messages = output.split('\n').filter(Boolean).map(line => JSON.parse(line))
  const core = messages.filter(({ reason, target }) =>
    reason === 'compiler-artifact' && target.name === 'y3p_core')
  assert.equal(core.length, 1, 'the core is built once')
  const [{ features, filenames }] = core
  const library = readFileSync(filenames.find(name => name.endsWith('.rlib')))
  return {
    features,
    found: tools.filter(tool => library.includes(tool)),
  }
}

assert.deepEqual(build('-p', 'y3p-core', '--features', 'test-tools'), {
  features: ['test-tools'],
  found: tools,
})
assert.deepEqual(build('--workspace', '--exclude', 'y3p-vectors'), { features: [], found: [] })
