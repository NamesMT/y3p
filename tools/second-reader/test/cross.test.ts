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

function cross(input: object) {
  writeFileSync(join(folder, 'in.json'), JSON.stringify(input))
  const command = fileURLToPath(new URL('../src/cross.ts', import.meta.url))
  execFileSync(process.execPath, [
    command,
    join(folder, 'in.json'),
    join(folder, 'out.json'),
  ], { stdio: 'pipe' })
  return JSON.parse(readFileSync(join(folder, 'out.json'), 'utf8'))
}

function run(cases: object[]): any[] {
  return cross({ cases }).cases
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

it('locks and unlocks the example entry across saved steps', () => {
  const id = 'f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff'
  const { lock_key } = readCases('password-slot')[0]!.input
  const input = {
    vault: { device_id, file: 'example' },
    do: { lock: id },
    lock_key,
    seal: 'ab'.repeat(56),
  }
  const nonces = [
    '01'.repeat(24),
    '02'.repeat(24),
  ]
  const files = { example: file }
  const { steps } = cross({
    files,
    steps: [
      { area: 'edit', input },
      {
        area: 'edit',
        input: { ...input, nonces, spare_nonces: true },
      },
      {
        area: 'lock',
        input: {
          ...input,
          nonces: nonces.slice(0, 1),
        },
      },
    ],
  })
  expect(steps[0]).toEqual({ error: 'RandomFailed' })
  expect(steps[1]).toEqual(steps[2])
  const record = steps[1].shared[3][0][1][3]
  expect(record[16][2]).toBe('1')
  expect(record[6][2][0][1]).toMatch(/^h:(01){24}/)
  const vault = { device_id, file: 'locked' }
  const { steps: [comparison, after] } = cross({
    files: { ...files, locked: steps[1].saved.file },
    steps: [
      {
        area: 'compare',
        input: {
          vault,
          copy: input.vault,
          lock_key,
          nonces,
          spare_nonces: true,
        },
      },
      {
        area: 'edit',
        input: {
          vault,
          do: { unlock: id },
          lock_key,
        },
      },
    ],
  })
  expect(comparison.differences).toEqual([])
  const unlocked = after.shared[3][0][1][3]
  expect(unlocked[16][2]).toBe('0')
  expect(unlocked[6][2][0]).toEqual(record[6][2][0])
  expect(unlocked[6][2][1][1]).toEqual([
    'h:3132333435363738393031323334353637383930',
    '1',
    '6',
    '30',
  ])
  expect(() => cross({
    files,
    steps: [
      {
        area: 'edit',
        input: { ...input, nonces },
      },
    ],
  })).toThrow('Unused nonces')
})
