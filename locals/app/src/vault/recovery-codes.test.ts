import type { FormChanges } from '@local/ui'
import type { Core, Vault } from '@y3p/core'
import type { Store } from '../store/save'
import type { Saving } from './operations'
import { loadCore, toUtf8 } from '@y3p/core'
import { beforeAll, beforeEach, expect, it } from 'vitest'
import { ownerOf, rowOf } from '../store/testing'
import { drafts, saveForm } from './forms'
import { giveKeys, Keys } from './locks'
import { codeOf } from './protocol'
import { markRecoveryCode } from './recovery-codes'

// All codes are invented.

let core: Core
let vault: Vault
beforeAll(async () => {
  core = await loadCore()
})
beforeEach(() => {
  vault = core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: null,
    clock: { storageMs: null, jumpedMs: 0n },
  }).vault
})

const store = {
  drafts: async () => [
    { id: 'a' },
  ],
  putDraft: async () => {},
  dropDraft: async () => {},
  copies: async () => [],
} as unknown as Store
function saving(found = rowOf()): Saving {
  return {
    core,
    vault,
    found,
    store,
    changes: {},
  }
}
async function save(entry: string | null, changes: FormChanges, found = rowOf()) {
  const { start } = entry
    ? await drafts.startForm({
        vault,
        number: 1,
        erasure: undefined,
        store,
      }, entry)
    : { start: null }
  const work = saving(found)
  const answer = await saveForm(work, {
    draft: 'a',
    entry,
    kind: 'password',
    start,
    changes,
  })
  if (answer.type !== 'saved')
    throw new Error(answer.type)
  return { id: answer.id, changes: work.changes }
}
const add = async (recoveryCodes: string) => (await save(null, { name: 'Shop', secret: 'first', recoveryCodes })).id
function codes(id: string) {
  return vault.reveal(Uint8Array.fromHex(id), 'siteRecoveryCodes').find(({ current }) => current)?.recoveryCodes?.map(({ id, text, used }) => ({
    id: id.toHex(),
    text,
    used,
  }))
}
const marks = (id: string) => codes(id)?.map(({ text, used }) => [text, used])

it('are one per line in a form, without what is there twice', async () => {
  const id = await add(' a1 b2 \r\n\n c3\na1 b2\n')
  expect(marks(id)).toEqual([
    ['a1 b2', false],
    ['c3', false],
  ])
  expect(vault.list()[0]).toMatchObject({ hasRecoveryCodes: true })
  await save(id, { recoveryCodes: '\n ' })
  expect(codes(id)).toEqual([])
  expect(vault.list()[0]).toMatchObject({ hasRecoveryCodes: false })
})

it('keep their marks as long as their text stays', async () => {
  const id = await add('a1\nb2\nc3')
  const before = codes(id)!
  await markRecoveryCode(saving(), id, before[0]!.id, true)
  await markRecoveryCode(saving(), id, before[1]!.id, true)
  await save(id, { recoveryCodes: 'c3\nb2\na1x' })
  expect(marks(id)).toEqual([
    ['c3', false],
    ['b2', true],
    ['a1x', false],
  ])
  expect(codes(id)![1]!.id).toBe(before[1]!.id)
})

it('can lose a mark again', async () => {
  const id = await add('a1\nb2')
  const [first, second] = codes(id)!
  await markRecoveryCode(saving(), id, first!.id, true)
  await markRecoveryCode(saving(), id, second!.id, true)
  await markRecoveryCode(saving(), id, first!.id, false)
  expect(marks(id)).toEqual([
    ['a1', false],
    ['b2', true],
  ])
  await save(id, { recoveryCodes: '' })
  expect(await codeOfAsync(() => markRecoveryCode(saving(), id, second!.id, false))).toBe('Changed')
})

it('with the extra lock, need the key for everything but a mark', async () => {
  const id = await add('a1\nb2')
  const [first] = codes(id)!
  const keys = new Keys()
  giveKeys(vault, keys)
  const open = () => keys.holdEntry(id, vault.openLock(ownerOf(vault)))
  open()
  vault.lockEntry(keys.entry(id)!)
  keys.wipe()
  await markRecoveryCode(saving(), id, first!.id, true)
  expect(await codeOfAsync(() => markRecoveryCode(saving(), id, first!.id, false))).toBe('Locked')
  open()
  await markRecoveryCode(saving(), id, first!.id, false)
  keys.wipe()
  expect(vault.list()[0]).toMatchObject({
    hasRecoveryCodes: true,
    partlyLocked: false,
    sealed: ['password', 'siteRecoveryCodes'],
  })
})

it('are new too before an entry of a vault with new keys is done', async () => {
  const id = await add('a1')
  const found = rowOf({
    fresh: {
      from: 2,
      storage: null,
      mark: new Uint8Array(),
      ids: [id],
      done: [],
      refused: 0,
      hasUnknown: false,
    },
  })
  const done = async (changes: FormChanges) => (await save(id, changes, found)).changes.row?.fresh?.done ?? []
  expect(await done({ secret: 'second' })).toEqual([])
  expect(await done({ secret: 'third', recoveryCodes: 'b2' })).toEqual([id])
})

async function codeOfAsync(run: () => unknown): Promise<string | undefined> {
  try {
    await run()
  }
  catch (error) {
    return codeOf(error)
  }
}
