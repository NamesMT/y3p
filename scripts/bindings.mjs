#!/usr/bin/env node
/**
 * Writes the Dart and the Kotlin side of crates/y3p-ffi into apps/native, and the Rust that Dart needs.
 * They are in the repository: run this after a change of `dart.rs`, `kotlin.rs` or `problem.rs`.
 *
 * Needs Flutter, and `cargo install --locked flutter_rust_bridge_codegen` in the version of `Cargo.toml`.
 */
import { execFileSync } from 'node:child_process'
import path from 'node:path'
import process from 'node:process'

const root = path.resolve(import.meta.dirname, '..')
const app = path.join(root, 'apps/native')
function run(command, args, cwd, env) {
  return execFileSync(command, args, {
    cwd,
    env: {
      ...process.env,
      ...env,
    },
    stdio: 'inherit',
  })
}

run('flutter_rust_bridge_codegen', ['generate'], app)
for (const [crate, binary] of [
  ['ffi', 'kotlin'],
  ['reader', 'reader'],
]) {
  run('cargo', [
    'run',
    '--quiet',
    '--locked',
    `--package=y3p-${crate}`,
    '--features=bindings',
    `--bin=${binary}-bindings`,
    '--',
    'generate',
    `src:y3p_${crate}`,
    '--language=kotlin',
    '--no-format',
    `--out-dir=${path.join(app, 'android/app/src/main/kotlin')}`,
  ], root, {
    CARGO_TARGET_DIR: path.join(root, 'target/bindings'),
  })
}
