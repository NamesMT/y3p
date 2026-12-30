import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

const read = (name: string) => readFileSync(new URL(`../pkg/${name}`, import.meta.url))

it('asks JavaScript only for objects, arrays and errors', () => {
  const module = new WebAssembly.Module(read('import_bg.wasm'))
  const names = WebAssembly.Module.imports(module).map(({ name, kind }) => {
    expect(kind).toBe('function')
    // Without the hash, or the number of a conversion.
    return name.replace(/_[0-9a-f]{16}$/, '')
  })
  // No clock, no random numbers, no network, no storage. A new name here needs a reason.
  expect([
    ...new Set(names),
  ].sort()).toEqual([
    '__wbg___wbindgen_throw',
    '__wbg_length',
    '__wbg_new',
    '__wbg_new_from_slice',
    '__wbg_prototypesetcall',
    '__wbg_push',
    '__wbg_set',
    '__wbg_subarray',
    '__wbindgen_generic',
    '__wbindgen_init_externref_table',
  ])
})

it('comes with the notices of what is in it', () => {
  const notices = read('licenses.txt').toString()
  for (const crate of [
    'rxing',
    'serde_json',
    'argon2',
    'aes-gcm',
    'wasm-bindgen',
    // In the standard library, which Cargo does not list.
    'dlmalloc',
    'hashbrown',
    'libm',
  ])
    expect(notices).toMatch(new RegExp(`^${crate} \\d.*\\(.*\\)$`, 'm'))
  expect(notices).toContain('Apache License')
  expect(notices).toContain('Copyright 2016 Nu-book Inc.')
  // Not a choice, but on top of one: of unicode-ident, and of regex-syntax in a folder of its sources.
  expect(notices).toContain('UNICODE LICENSE V3')
  expect(notices).toContain('UNICODE, INC. LICENSE AGREEMENT')
  expect(notices).toContain('Copyright (c) The Rust Project Developers (see https://thanks.rust-lang.org)')
  // Only for tests, and only while building.
  expect(notices).not.toMatch(/^(?:qrcodegen-no-heap|syn|y3p-import) /m)
})
