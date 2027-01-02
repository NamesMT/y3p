#!/usr/bin/env node
/**
 * Writes the notices of what is in the app beside Flutter and its packages, which Flutter knows itself: our crates, and
 * the libraries for Kotlin, whose names are given as `group:name:version`. `build.gradle.kts` runs it before each build.
 */
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { licenses } from '../../../scripts/licenses.mjs'

const app = path.resolve(import.meta.dirname, '..')
const text = name => readFileSync(path.join(app, 'licenses', `${name}.txt`), 'utf8').trim()

const crates = licenses('y3p-ffi', 'aarch64-linux-android', {
  'dart-sys': text('dart-sys'),
  'flutter_rust_bridge': text('flutter_rust_bridge'),
  'uniffi': text('uniffi'),
  'uniffi_core': text('uniffi'),
  'uniffi_pipeline': text('uniffi'),
})

// All under Apache-2.0
const known = /^(?:androidx\.[\w.]+|org\.jetbrains(?:\.kotlinx?)?|com\.google\.guava|com\.getkeepsafe\.relinker|net\.java\.dev\.jna|org\.jspecify):/
const libraries = process.argv.slice(2).filter(name => !name.startsWith('io.flutter:')).sort()
const unknown = libraries.filter(name => !known.test(name))
if (unknown.length) {
  console.error(`Nobody has said what the licence is of: ${unknown.join(', ')}`)
  process.exit(1)
}

const line = '='.repeat(80)
const block = (names, notice) => `${line}\n${names.join('\n')}\n${line}\n\n${notice}\n`
const all = [
  crates,
  block(libraries.map(name => `${name} (Apache-2.0)`), text('apache-2.0')),
  block(['libffi, in JNA (MIT)'], text('libffi')),
].join('\n')
mkdirSync(path.join(app, 'assets'), { recursive: true })
writeFileSync(path.join(app, 'assets/licenses.txt'), all)
