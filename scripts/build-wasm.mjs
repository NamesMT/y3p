#!/usr/bin/env node
/**
 * Builds a crate into `pkg/` of the package that runs this: the WebAssembly module, the JavaScript
 * around it, and `licenses.txt` with the notices that everybody who passes the module on must keep.
 *
 * Needs Rust, and `binaryen` in the package.
 *
 * usage: build-wasm.mjs <crate> <name> <most bytes after gzip>
 */
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import path from 'node:path'
import process from 'node:process'
import { gzipSync } from 'node:zlib'
import { licenses } from './licenses.mjs'
import { installWasmBindgen } from './wasm-bindgen.mjs'

const [crate, name, limit] = process.argv.slice(2)
if (!(Number(limit) > 0))
  throw new Error('usage: build-wasm.mjs <crate> <name> <most bytes after gzip>')

const root = path.resolve(import.meta.dirname, '..')
const out = path.resolve('pkg')
const wasm = path.join(out, `${name}_bg.wasm`)
const cargoHome = process.env.CARGO_HOME ?? path.join(homedir(), '.cargo')

function run(command, args, stdout = 'inherit') {
  return execFileSync(command, args, {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
    stdio: ['ignore', stdout, 'inherit'],
  })
}

const messages = run('cargo', [
  'build',
  '--release',
  '--locked',
  '--target',
  'wasm32-unknown-unknown',
  '-p',
  crate,
  // The messages of panics have the paths of source files. Without this, they would say on which
  // computer the module was built. Not in Cargo.toml, which Rust 1.88 could not read then.
  '--config',
  'profile.release.trim-paths="all"',
  '--message-format',
  'json-render-diagnostics',
], 'pipe')
const { filenames: [built] } = messages.split('\n').filter(Boolean).map(line => JSON.parse(line)).find(
  ({ reason, target }) => reason === 'compiler-artifact' && target.name === crate.replaceAll('-', '_'),
)

run(installWasmBindgen(), [
  '--target',
  'web',
  // `src/instance.ts` finds the module, and starts a new instance after a crash.
  '--omit-default-module-path',
  '--experimental-reset-state-function',
  '--ts-typed-array-buffers',
  '--out-dir',
  out,
  '--out-name',
  name,
  built,
])

run(path.resolve('node_modules/.bin/wasm-opt'), ['-O3', wasm, '-o', wasm])
writeFileSync(path.join(out, 'licenses.txt'), licenses(crate))

const module = readFileSync(wasm)
// A folder like `/src` tells nothing about a computer, and the paths inside of crates have it too.
const paths = [root, cargoHome].filter(folder => folder.split(path.sep).length > 2 && module.includes(folder))
if (paths.length > 0) {
  console.error(`contains paths of this computer: ${paths.join(', ')}`)
  process.exitCode = 1
}
const compressed = gzipSync(module, { level: 9 }).length
console.log(`${name}_bg.wasm: ${module.length} bytes, ${compressed} compressed`)
if (compressed > Number(limit)) {
  console.error(`over the limit of ${limit} bytes compressed`)
  process.exitCode = 1
}
