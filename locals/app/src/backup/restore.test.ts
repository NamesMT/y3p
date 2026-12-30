import type { Vault } from '@y3p/core'
import type { Store } from '../store/save'
import { loadCore, toUtf8 } from '@y3p/core'
import { expect, it } from 'vitest'
import { copyVault } from '../keys/copy'
import { ownerOf, rowOf } from '../store/testing'
import { shows } from '../vault/operations'
import { CLOCK } from '../vault/unlock'
import { rewriteCopies } from './copies'
import { prepareRestore, problemOf, readableCopies, recover } from './restore'
import { changesSinceExport } from './status'
import { fullVault } from './testing'
import { addAndRemove } from './testing-devices'

const NOTHING_ELSE = { earlier: null, isDamaged: false }

it.each([
  [2, 'ABCD', 'password'],
  [1, 'NEXT', 'kit'],
  [2, 'NEXT', 'both'],
  [1, 'ABCD', null],
] as const)('warns about an earlier key before the choice, case %#', (passwordSet, kitId, oldKey) => {
  const row = rowOf({ kitId: 'ABCD' })
  const copy = rowOf({
    passwordSet,
    kitId,
    save: { count: 2, id: '02' },
  })
  expect(problemOf('copyNewer', row, copy, null, NOTHING_ELSE)).toMatchObject({ oldKey })
})

it('recognises a shared password change across different saves', () => {
  const row = rowOf({ passwordSet: 2, passwordId: 'shared' })
  const copy = {
    ...row,
    save: { count: 2, id: '02' },
  }
  expect(problemOf('copyNewer', row, copy, null, NOTHING_ELSE)).toMatchObject({ oldKey: null })
  expect(problemOf('copyNewer', row, { ...copy, passwordId: 'other' }, null, NOTHING_ELSE)).toMatchObject({ oldKey: 'password' })
})

it('only offers a second copy that can add something', () => {
  const row = rowOf({
    save: { count: 2, id: '02' },
  })
  const mark = { count: 3, id: '03', exported: null }
  expect(problemOf('olderThanMark', row, rowOf({ passwordSet: 0 }), mark, NOTHING_ELSE)).toMatchObject({ copy: null, oldKey: null })
  expect(problemOf('missing', null, row, {
    ...mark,
    ...row.save,
  }, NOTHING_ELSE)).toMatchObject({
    copy: { isLast: true },
  })
})

it('says what is left of a missing vault', () => {
  const save = { count: 2, id: '02' }
  const mark = { ...save, exported: null }
  const exported = {
    at: 50,
    kitId: '7M2K',
    passwordSet: 1,
    entries: 3,
    mark: new Uint8Array(8),
  }
  expect(problemOf('missing', null, rowOf({ save, savedAt: 200, exported }), mark, NOTHING_ELSE)).toEqual({
    state: 'missing',
    copy: { savedAt: 200, isLast: true },
    exported: { at: 50, kitId: '7M2K' },
    ...NOTHING_ELSE,
  })
  const older = rowOf({ savedAt: 100 })
  expect(problemOf('missing', null, older, mark, NOTHING_ELSE)).toMatchObject({
    copy: { savedAt: 100, isLast: false },
  })
  expect(problemOf('missing', null, null, mark, { ...NOTHING_ELSE, earlier: 5 })).toEqual({
    state: 'missing',
    copy: null,
    exported: null,
    ...NOTHING_ELSE,
    earlier: 5,
  })
})

it('finds the newest earlier copy that the core can read, and says if there are others', async () => {
  const core = await loadCore()
  const { vault } = core.createVault({
    password: toUtf8('original password'),
    setting: 'lowMemory',
    kit: null,
    deviceName: 'Laptop',
    vaultName: 'Home',
    clock: CLOCK,
  })
  const { file } = vault.seal(null)
  const storeOf = (files: (Uint8Array | null)[]) => ({
    copies: async () => files.map((file, savedAt) => ({ savedAt, file })),
  }) as unknown as Store
  const found = async (files: (Uint8Array | null)[]) => {
    const { copies, isDamaged } = await readableCopies(core, storeOf(files), 1)
    return {
      dates: copies.map(({ savedAt }) => savedAt),
      isDamaged,
    }
  }
  // Chrome gives damaged bytes without an error, or none.
  expect(await found([
    file,
    file,
    file.slice(0, -1),
    new Uint8Array(100),
    null,
  ])).toEqual({
    dates: [1, 0],
    isDamaged: true,
  })
  expect(await found([file, file])).toEqual({
    dates: [1, 0],
    isDamaged: false,
  })
  expect(await found([null])).toEqual({ dates: [], isDamaged: true })
  expect((await readableCopies(core, storeOf([file]), 1)).copies[0]).toMatchObject({
    file,
    vault: vault.id().toHex(),
  })
})

it('says that a vault is not in that state any more', () => {
  const row = rowOf()
  for (const [problem, there] of [
    ['missing', row],
    ['copyNewer', row],
    ['copyNewer', null],
  ] as const)
    expect(() => problemOf(problem, there, row, null, NOTHING_ELSE)).toThrow('Changed')
})

it('rewrites the database and earlier files after a rollback across a password change', async () => {
  const core = await loadCore()
  const password = toUtf8('original password')
  const next = toUtf8('changed password')
  const { vault } = core.createVault({
    password,
    setting: 'lowMemory',
    kit: null,
    deviceName: 'Laptop',
    vaultName: 'Home',
    clock: CLOCK,
  })
  const row = rowOf({
    ...vault.seal(null),
    deviceId: vault.device(),
    vaultId: vault.id(),
    secretKey: vault.secretKey(),
  })
  vault.confirmSaved(row)
  vault.changePassword(ownerOf(vault, 'original password'), next, 'lowMemory')
  const taken = {
    ...row,
    ...vault.seal(row),
    passwordSet: 2,
  }
  const store = {
    copies: async () => [
      { id: 'old', file: row.file },
      { id: 'lost', file: null },
      {
        id: 'damaged',
        file: row.file.slice(0, -1),
      },
    ],
  } as unknown as Store
  const result = await recover(core, store, taken, row, { password: next })
  expect(result.deleted).toBe(2)
  expect(result.save.copies!.map(copy => copy.file !== null)).toEqual([true, false, false])
  for (const file of [result.save.replaced!, result.save.copies![0]!.file!]) {
    const restore = (password: Uint8Array) => core.restoreBackup({
      file,
      credential: { type: 'password', password, secretKey: row.secretKey },
      deviceName: 'Phone',
      clock: CLOCK,
    })
    expect(() => restore(password)).toThrow('WrongCredential')
    expect(restore(next).type).toBe('new')
  }
  expect(changesSinceExport(vault, {
    ...row,
    exported: {
      at: 1,
      kitId: null,
      passwordSet: 2,
      entries: 1,
      mark: new Uint8Array(60),
    },
  })).toBeNull()
}, 20_000)

it('names the devices whose removal no longer counts, after a restore and with the second copy', async () => {
  const core = await loadCore()
  const { vault, kit } = core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    kit: 'normal',
    deviceName: 'Laptop',
    vaultName: 'Home',
    clock: CLOCK,
  })
  addAndRemove(core, vault, null, 'Old phone')
  const row = rowOf({
    ...vault.seal(null),
    deviceId: vault.device(),
    vaultId: vault.id(),
    secretKey: vault.secretKey(),
  })
  expect(prepareRestore(core, row.file, {
    kit: toUtf8(kit!.code),
  })).toMatchObject({
    notRemoved: ['Old phone'],
  })
  const store = {
    copies: async () => [],
  } as unknown as Store
  expect(await recover(core, store, row, null, {
    password: toUtf8('invented words'),
  })).toMatchObject({
    notRemoved: ['Old phone'],
  })
})

it.each([
  'CoreStopped',
  'OutOfMemory',
  'RandomFailed',
  'Unknown',
])('aborts rewriting on %s without discarding history', async (code) => {
  const error = Object.assign(new Error(code), { code })
  const vault = {
    rewriteCopy() {
      throw error
    },
  } as unknown as Vault
  const store = {
    copies: async () => [
      {
        id: 'old',
        file: new Uint8Array([1]),
      },
    ],
  } as unknown as Store
  await expect(rewriteCopies(vault, store, 1, null)).rejects.toBe(error)
})

it('opens a backup to read if no other device has room in it, and copies it without the trash', async () => {
  const core = await loadCore()
  const { file, code } = fullVault(core, 'invented words', (vault) => {
    vault.addEntry('password', [
      { type: 'name', value: 'Bank' },
      {
        type: 'password',
        value: toUtf8('pineapple'),
      },
    ])
    vault.trash(vault.addEntry('token', [
      { type: 'name', value: 'Thrown away' },
      {
        type: 'token',
        value: new Uint8Array(60_000).fill(97),
      },
    ]))
  })
  const prepared = prepareRestore(core, file, {
    kit: toUtf8(code),
  })
  if (!('source' in prepared))
    throw new Error('It has room.')
  const { source, preview } = prepared
  expect(preview).toMatchObject({
    type: 'readOnly',
    why: 'full',
    vault: 'Home',
    savedAt: expect.any(Number),
    contents: { trash: 1 },
  })
  const bank = preview.entries.find(({ name }) => name === 'Bank')!
  expect(shows.secret(source, bank.id, 'password')).toEqual({ text: 'pineapple' })
  const [versions] = shows.versions(source, bank.id)
  expect(shows.version(source, bank.id, 'password', versions!.versions[0]!.id)).toEqual({ text: 'pineapple' })
  const options = {
    name: 'New',
    device: 'Laptop',
    password: toUtf8('the next invented words'),
  }
  const { vault, copied } = copyVault(core, null, source, { ...options, withTrash: false })
  expect(copied).toBe(preview.entries.length - 1)
  expect(vault.seal(null).file.length).toBeLessThan(file.length)
}, 60_000)
