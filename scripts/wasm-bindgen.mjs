#!/usr/bin/env node
/**
 * Installs `wasm-bindgen` and its test runner into `target/tools`, in the version of the library that is
 * in `Cargo.lock`. Both must have the same. It takes about a minute, and does nothing if they are there.
 *
 * `.cargo/config.toml` has the path of the test runner.
 */
import { execFileSync } from 'node:child_process'
import path from 'node:path'

const root = path.resolve(import.meta.dirname, '..')
const tools = path.join(root, 'target/tools')

/** The path of `wasm-bindgen`. */
export function installWasmBindgen() {
  const tool = path.join(tools, 'bin/wasm-bindgen')
  const version = execFileSync('cargo', ['pkgid', '--locked', 'wasm-bindgen'], { cwd: root, encoding: 'utf8' }).trim().split('@').at(-1)
  let installed
  try {
    installed = execFileSync(tool, ['--version'], { encoding: 'utf8', stdio: 'pipe' }).split(' ')[1].trim()
  }
  catch {}
  if (installed !== version) {
    console.warn(`[wasm-bindgen] installing version ${version}, which takes a minute and happens once`)
    execFileSync('cargo', [
      'install',
      `wasm-bindgen-cli@${version}`,
      '--locked',
      '--debug',
      '--quiet',
      '--force',
      `--root=${tools}`,
    ], { cwd: root, stdio: 'inherit' })
  }
  return tool
}

if (import.meta.main)
  installWasmBindgen()
