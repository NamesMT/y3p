#!/usr/bin/env node
/**
 * Runs a test command and fails if any test binary in it ran nothing.
 *
 * On wasm32 a plain `#[test]` is silently skipped, and the runner reports "no tests to run" with a
 * successful exit code. A binary where only some tests are skipped looks normal, so `--native` gives
 * a command that lists the native tests (nextest's JSON). Then both sides must run the same tests:
 * ignored ones do not count.
 *
 * usage: require-tests.mjs [--native <command>] [--one-sided <test>]... <command> [args]
 *
 * `--one-sided` names a test that is meant to run on one side only, as `package/binary test::name`.
 */
import { execSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import process from 'node:process'
import { stripVTControlCharacters } from 'node:util'

function fail(...lines) {
  console.error(`[require-tests] ${lines.join('\n  ')}`)
  process.exit(1)
}

const args = process.argv.slice(2)
const oneSided = []
let native
while (args[0]?.startsWith('--')) {
  const [option, value] = args.splice(0, 2)
  if (option !== '--native' && option !== '--one-sided')
    fail(`unknown option ${option}`)
  if (!value || value.startsWith('--'))
    fail(`${option} needs a value`)
  if (option === '--native')
    native = value
  else
    oneSided.push(value)
}
if (oneSided.length > 0 && !native)
  fail('--one-sided needs --native')

/** Runs the command and passes its output on while it runs. */
async function run([command, ...rest]) {
  const child = spawn(command, rest, {
    stdio: ['inherit', 'pipe', 'pipe'],
  })
  const output = { stdout: '', stderr: '' }
  for (const stream of ['stdout', 'stderr']) {
    child[stream].setEncoding('utf8').on('data', (text) => {
      output[stream] += text
      process[stream].write(text)
    })
  }
  const [status] = await once(child, 'close')
  return {
    status: status ?? 1,
    stdout: stripVTControlCharacters(output.stdout),
    stderr: stripVTControlCharacters(output.stderr),
  }
}

function listNative() {
  const list = JSON.parse(execSync(native, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 }))
  return Object.values(list['rust-suites']).flatMap(suite =>
    Object.entries(suite.testcases)
      .filter(([, test]) => test['filter-match'].status === 'matches')
      .map(([name]) => `${suite['package-name']}/${suite['binary-name'].replaceAll('-', '_')} ${name}`))
}

/** Cargo names each binary on stderr, and the binary reports its tests on stdout, in the same order. */
function listWasm({ stdout, stderr }) {
  const binaries = Array.from(
    stderr.matchAll(/^ *Running .*\/build\/([^/]+)\/[^/]+\/out\/([^/]+)-[0-9a-f]+\.wasm\)$/gm),
    ([, crate, binary]) => `${crate}/${binary}`,
  )
  const reports = stdout.split(/^running \d+ tests?$/m).slice(1)
  if (binaries.length !== reports.length)
    fail(`${binaries.length} test binaries started, ${reports.length} reported`)
  return reports.flatMap((report, index) =>
    Array.from(report.matchAll(/^test (\S+) .*\.\.\. ok$/gm), ([, name]) => `${binaries[index]} ${name}`))
}

/** The tests in `from` that are not in `other`. */
function missing(from, other) {
  const rest = [...other]
  return from.filter((name) => {
    const at = rest.indexOf(name)
    if (at !== -1)
      rest.splice(at, 1)
    return at === -1
  })
}

const result = await run(args).catch(error => fail(error.message))
if (result.status !== 0)
  process.exit(result.status)

if (/no tests to run|^running 0 tests/m.test(result.stdout) || !/^running \d+ tests?$/m.test(result.stdout))
  fail('no tests ran in at least one test binary')

if (native) {
  const nativeTests = listNative()
  const wasmTests = listWasm(result)
  const onlyNative = missing(nativeTests, wasmTests)
  const onlyWasm = missing(wasmTests, nativeTests)

  const problems = [
    ...missing(onlyNative, oneSided).map(test => `only native: ${test}`),
    ...missing(onlyWasm, oneSided).map(test => `only wasm: ${test}`),
    ...missing(oneSided, [
      ...onlyNative,
      ...onlyWasm,
    ]).map(test => `--one-sided ${test} is not needed`),
  ]
  if (problems.length > 0)
    fail(`${nativeTests.length} native tests, ${wasmTests.length} on wasm`, ...problems)
}
