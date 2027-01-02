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
const options = { cwd: app, stdio: 'inherit' }
execFileSync('flutter_rust_bridge_codegen', ['generate'], options)
execFileSync(process.execPath, ['android/scripts/bindings.mjs'], options)
