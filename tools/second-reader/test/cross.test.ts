import { Buffer } from 'node:buffer'
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import process from 'node:process'
import { fileURLToPath } from 'node:url'
import { afterAll, expect, it } from 'vitest'
import { encode } from '../src/cbor.ts'
import { fromJson, joinParts, mapFromJson, readCases } from '../src/json.ts'

const folder = mkdtempSync(join(tmpdir(), 'second-reader-'))
afterAll(() => rmSync(folder, { recursive: true }))

const example = readCases('file')[0]!
const { vault_key, device_id, sequence, file_salt, nonce, contents } = example.input
const file = joinParts(example.expect.file)
const { password, secret_key } = readCases('password-slot')[0]!.input
const inputs = {
  device_id,
  sequence,
  file_salt,
  nonce,
}

function run(cases: object[]): any[] {
  writeFileSync(join(folder, 'in.json'), JSON.stringify({ cases }))
  const command = fileURLToPath(new URL('../src/cross.ts', import.meta.url))
  execFileSync(process.execPath, [
    command,
    join(folder, 'in.json'),
    join(folder, 'out.json'),
  ])
  return JSON.parse(readFileSync(join(folder, 'out.json'), 'utf8')).cases
}

it('merges the example file with itself to the same file', () => {
  const same = { file, contents }
  expect(run([
    {
      name: 'key',
      a: file,
      b: file,
      key: { vault_key },
      ...inputs,
    },
    {
      name: 'password',
      a: file,
      b: file,
      key: { password, secret_key },
      ...inputs,
    },
  ])).toEqual([
    { name: 'key', ...same },
    { name: 'password', ...same },
  ])
})

it('merges another device and writes the given notes', () => {
  const notes = mapFromJson({
    1: [],
    2: [],
    3: '7',
    4: '0',
  })
  const written = {
    ...inputs,
    device_id: 'b1b1b1b1b1b1b1b1',
    sequence: '2',
    notes: Buffer.from(encode(notes)).toString('hex'),
  }
  const [second] = run([
    {
      name: 'second',
      a: file,
      b: file,
      key: { vault_key },
      ...written,
    },
  ])
  expect(second.contents.endsWith(written.notes)).toBe(true) // The example has no collections after the notes.
  const [third] = run([
    {
      name: 'third',
      a: file,
      b: second.file,
      key: { vault_key },
      ...inputs,
    },
  ])
  expect(third).toEqual({ name: 'third', file, contents })
})

it('gives the errors of the spec', () => {
  expect(run([
    {
      name: 'key',
      a: file,
      b: file,
      key: {
        vault_key: '00'.repeat(32),
      },
      ...inputs,
    },
    {
      name: 'own id in notes',
      a: file,
      b: file,
      key: { vault_key },
      ...inputs,
      notes: Buffer.from(encode(fromJson({
        1: [],
        2: [
          [
            `h:${device_id}`,
            '1',
            `h:${'00'.repeat(8)}`,
            '0',
            [],
          ],
        ],
        3: '0',
        4: '0',
      }))).toString('hex'),
    },
    {
      name: 'cut short',
      a: file,
      b: file.slice(0, -2),
      key: { vault_key },
      ...inputs,
    },
  ])).toEqual([
    { name: 'key', error: 'Damaged' },
    { name: 'own id in notes', error: 'InvalidContents' },
    { name: 'cut short', error: 'Damaged' },
  ])
})
