import type { Vault } from '@y3p/core'
import type { Saving } from './operations'
import { loadCore, toUtf8 } from '@y3p/core'
import { afterEach, expect, it, vi } from 'vitest'
import { rowOf } from '../store/testing'
import { edits, shows, viewOf } from './operations'
import { codeOf, wipe } from './protocol'

afterEach(() => void vi.useRealTimers())

async function newVault(): Promise<Vault> {
  const core = await loadCore()
  return core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: null,
    clock: { storageMs: null, jumpedMs: 0n },
  }).vault
}

it('counts what has been in the trash for 30 days', async () => {
  const vault = await newVault()
  const [old, late] = ['old', 'late'].map(value => vault.addEntry('password', [
    { type: 'name', value },
  ]))
  vi.useFakeTimers({
    toFake: ['Date'],
  })
  vault.trash(old!)
  vi.setSystemTime(Date.now() + 86_400_000)
  vault.trash(late!)
  expect(viewOf(vault, rowOf()).trashDue).toBe(0)
  vi.setSystemTime(Date.now() + 29.5 * 86_400_000)
  const { trashDue, entries } = viewOf(vault, rowOf())
  expect(trashDue).toBe(1)
  expect(entries.every(({ inTrashSince }) => inTrashSince! < Date.now())).toBe(true)
})

it('gives no secret in the list, also not for a code without one', async () => {
  const vault = await newVault()
  vault.addEntry('password', [
    { type: 'name', value: 'Shop' },
    {
      type: 'password',
      value: toUtf8('invented-password'),
    },
    {
      type: 'notes',
      value: toUtf8('invented-notes'),
    },
  ])
  vault.addEntry('code', [
    { type: 'name', value: 'Empty' },
  ])
  const view = viewOf(vault, rowOf())
  expect(view.entries.map(({ name, period }) => [name, period])).toEqual(expect.arrayContaining([
    ['Shop', null],
    ['Empty', null],
  ]))
  expect(JSON.stringify(view)).not.toMatch(/invented/)
})

it('ends a code exactly with its period', async () => {
  const vault = await newVault()
  const id = vault.addEntry('code', [
    {
      type: 'otp',
      secret: new Uint8Array(20).fill(7),
      algorithm: 'sha1',
      digits: 6,
      period: 30,
    },
  ]).toHex()
  vi.useFakeTimers({
    toFake: ['Date'],
  })
  vi.setSystemTime(1_800_000_000_999)
  const { code, until } = shows.code(vault, id) as { code: string, until: number }
  expect(until).toBe(1_800_000_030_000)
  vi.setSystemTime(until - 1)
  expect(shows.code(vault, id)).toEqual({ code, until })
  vi.setSystemTime(until)
  expect(shows.code(vault, id)).not.toEqual({ code, until })
})

it('adds a website, and keeps the choice about subdomains if it is there already', async () => {
  const vault = await newVault()
  const id = vault.addEntry('code', [
    { type: 'addWebsite', address: 'https://shop.example', subdomains: true },
  ]).toHex()
  edits.addWebsite({ vault } as Saving, id, 'https://shop.example')
  edits.addWebsite({ vault } as Saving, id, 'https://other.example')
  expect(vault.list()[0]!.websites).toEqual(expect.arrayContaining([
    { address: 'https://shop.example', subdomains: true },
    { address: 'https://other.example', subdomains: false },
  ]))
  expect(vault.list()[0]!.websites).toHaveLength(2)
})

it('rewrites the replaced file and counts unreadable copies after a new password', async () => {
  const vault = await newVault()
  const copies = ['a', 'b'].map(id => ({
    id,
    savedAt: 1,
    before: null,
    file: null,
  }))
  const changes: Saving['changes'] = {}
  const saving = {
    vault,
    found: rowOf({
      ...vault.seal(null),
      secretKey: vault.secretKey(),
      passwordSet: 4,
    }),
    store: {
      copies: async () => copies,
    },
    changes,
  } as unknown as Saving
  expect(await edits.changePassword(saving, {
    password: toUtf8('invented words'),
  }, toUtf8('another password'), 'change')).toBe(2)
  expect(changes).toEqual({
    row: { passwordSet: 5, passwordId: 'change' },
    copies: [
      { id: 'a', file: null },
      { id: 'b', file: null },
    ],
    replaced: expect.any(Uint8Array),
    bothCopies: true,
  })
})

it('knows the code of our errors only', () => {
  expect(codeOf(new DOMException('Invented', 'AbortError'))).toBe('Unknown')
  expect(codeOf(null)).toBe('Unknown')
})

it('wipes all bytes in a value, and passes over what was given away', () => {
  const given = toUtf8('given')
  structuredClone(given, {
    transfer: [given.buffer],
  })
  const value = {
    form: {
      edits: [
        {
          value: toUtf8('secret'),
        },
      ],
    },
    given,
  }
  wipe(value)
  expect(value.form.edits[0]!.value).toEqual(new Uint8Array(6))
})
