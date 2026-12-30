import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'

it('comes with the notices of what is in it', () => {
  const notices = readFileSync(new URL('../pkg/licenses.txt', import.meta.url), 'utf8')
  // The last one is in the standard library, which Cargo does not list.
  for (const crate of [
    'argon2',
    'qrcodegen-no-heap',
    'wasm-bindgen',
    'dlmalloc',
  ])
    expect(notices).toMatch(new RegExp(`^${crate} \\d.*\\(.*\\)$`, 'm'))
  expect(notices).toContain('Copyright (c) The Rust Project Developers (see https://thanks.rust-lang.org)')
  expect(notices).toContain('UNICODE LICENSE V3')
  // This one has its licence only in its source.
  expect(notices).toContain('Copyright (c) Project Nayuki. (MIT License)')
})
