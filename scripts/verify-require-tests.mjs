import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import path from 'node:path'
import process from 'node:process'

const script = path.join(import.meta.dirname, 'require-tests.mjs')

// Stands in for `cargo test`: prints what wasm-bindgen-test-runner would, then exits.
// `log` is what cargo itself writes, to the other stream.
function run(output, status = 0, options = [], log = '') {
  const fake = `process.stderr.write(${JSON.stringify(log)}); process.stdout.write(${JSON.stringify(output)}); process.exitCode = ${status}`
  return spawnSync(process.execPath, [
    script,
    ...options,
    process.execPath,
    '-e',
    fake,
  ], { encoding: 'utf8' })
}

const passed = run('running 4 tests\ntest a ... ok\n')
assert.equal(passed.status, 0, passed.stderr)
assert.match(passed.stdout, /test a \.\.\. ok/)
assert.equal(run('running 1 test\n').status, 0)

// One empty test binary fails the run, even when another one ran tests.
for (const output of [
  'no tests to run!\n',
  'running 4 tests\nno tests to run!\n',
  'running 0 tests\n',
  'running 2 tests\nrunning 0 tests\n',
  '',
]) {
  const result = run(output)
  assert.equal(result.status, 1, JSON.stringify(output))
  assert.match(result.stderr, /no tests ran/)
}

assert.equal(run('running 4 tests\n', 101).status, 101)
assert.equal(spawnSync(process.execPath, [script, 'no-such-command-y3p']).status, 1)

// Both sides are given as `{ binary: 'test other_test=ignored' }`, all in the package `core`.
const parse = tests => tests.split(' ').map(test => test.split('='))

// Stands in for `cargo nextest list --message-format json`.
function listCommand(native) {
  const suites = Object.entries(native).map(([binary, tests]) => {
    const testcases = parse(tests).map(([name, state]) => [
      name,
      {
        'filter-match': {
          status: state ? 'mismatch' : 'matches',
        },
      },
    ])
    return [
      binary,
      {
        'package-name': 'core',
        'binary-name': binary,
        'testcases': Object.fromEntries(testcases),
      },
    ]
  })
  const list = JSON.stringify({
    'rust-suites': Object.fromEntries(suites),
  })
  return `"${process.execPath}" -e 'process.stdout.write(${JSON.stringify(list)})'`
}

function compare(native, wasm, ...options) {
  let log = ''
  let output = ''
  for (const [binary, tests] of Object.entries(wasm)) {
    const lines = parse(tests).map(([name, state = 'ok']) => `test ${name} ... ${state}\n`)
    log += `     Running tests/${binary}.rs (target/wasm32-unknown-unknown/debug/build/core/0123456789abcdef/out/${binary.replaceAll('-', '_')}-0123456789abcdef.wasm)\n`
    output += `running ${lines.length} tests\n${lines.join('')}\ntest result: ok.\n`
  }
  return run(output, 0, [
    '--native',
    listCommand(native),
    ...options,
  ], log)
}

function assertFails(result, message) {
  assert.equal(result.status, 1, `should fail with ${message}`)
  assert.match(result.stderr, message)
}

const same = compare({ 'one': 'a::x b', 'two-words': 'b' }, { 'two-words': 'b', 'one': 'b a::x' })
assert.equal(same.status, 0, same.stderr)

assertFails(compare({ one: 'a b' }, { one: 'a' }), /2 native tests, 1 on wasm\n.*only native: core\/one b/)
assertFails(compare({ one: 'a' }, { one: 'a c' }), /1 native tests, 2 on wasm\n.*only wasm: core\/one c/)
// Equal counts, but not the same tests.
assertFails(compare({ one: 'a b' }, { one: 'a c' }), /only native: core\/one b\n.*only wasm: core\/one c/)
assertFails(compare({ one: 'a b', two: 'c' }, { one: 'a', two: 'c b' }), /only native: core\/one b\n.*only wasm: core\/two b/)
assertFails(compare({ one: 'a', two: 'b' }, { one: 'a' }), /only native: core\/two b/)

// Only tests that run count.
assertFails(compare({ one: 'a b' }, { one: 'a b=ignored' }), /only native: core\/one b/)
assertFails(compare({ one: 'a b=ignored' }, { one: 'a b' }), /only wasm: core\/one b/)
assert.equal(compare({ one: 'a b=ignored' }, { one: 'a b=ignored' }).status, 0)

assert.equal(compare({ one: 'a b' }, { one: 'a' }, '--one-sided', 'core/one b').status, 0)
assertFails(compare({ one: 'a b c' }, { one: 'a' }, '--one-sided', 'core/one b'), /only native: core\/one c/)
assertFails(compare({ one: 'a b' }, { one: 'a' }, '--one-sided', 'core/two b'), /only native: core\/one b/)
assertFails(compare({ one: 'a' }, { one: 'a' }, '--one-sided', 'core/one a'), /--one-sided core\/one a is not needed/)

const one = 'running 1 test\ntest a ... ok\n'
for (const options of [
  ['--native', ''],
  ['--native', '--one-sided', 'core/one a'],
  ['--one-sided', ''],
])
  assertFails(run(one, 0, options), /needs a value/)
assertFails(spawnSync(process.execPath, [script, '--native'], { encoding: 'utf8' }), /needs a value/)
assertFails(run(one, 0, ['--one-sided', 'core/one a']), /--one-sided needs --native/)
assert.equal(run(one, 0, ['--native', 'exit 3']).status, 1)
// Without cargo's own output, nobody knows which binary the tests belong to.
assertFails(run(one, 0, [
  '--native',
  listCommand({ one: 'a' }),
]), /0 test binaries started, 1 reported/)
