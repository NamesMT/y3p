import type { Approval, Bytes, Core } from '@y3p/core'
import type { Store } from '../store/save'
import type { Row } from '../store/second'
import type { Saving } from '../vault/operations'
import type { Typed } from '../vault/protocol'
import { loadCore, toUtf8 } from '@y3p/core'
import { beforeEach, expect, it } from 'vitest'
import { fullVault, withLaterPassword } from '../backup/testing'
import { copyId } from '../store/second'
import { ownerOf, rowOf } from '../store/testing'
import { edits } from '../vault/operations'
import { codeOf } from '../vault/protocol'
import { CLOCK, unlock } from '../vault/unlock'
import { keyOf } from './access'

// One device, whose password and kit another one changes: here that is a save that nobody on this device made.

let core: Core
let row: Row
let key: Uint8Array
let copies: Map<string, Bytes>
let firstKit: string
let firstFile: Bytes

function words(text: string): Typed {
  return {
    password: toUtf8(text),
  }
}
function kit(code: string): Typed {
  return {
    kit: toUtf8(code),
  }
}

beforeEach(async () => {
  core = await loadCore()
  const { vault, kit } = core.createVault({
    password: toUtf8('first words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: 'normal',
    clock: CLOCK,
  })
  firstKit = kit!.code
  copies = new Map()
  key = vault.sessionKey()
  row = rowOf({
    ...vault.seal(null),
    vaultId: vault.id(),
    deviceId: vault.device(),
    secretKey: vault.secretKey(),
    kitSaved: vault.kit()!.id,
  })
  firstFile = row.file
})

/** Like the store: what is replaced becomes an earlier copy, and those that were rewritten change. */
async function save<T>(change: (saving: Saving) => T | Promise<T>): Promise<T> {
  const found = structuredClone(row)
  const vault = unlock(core, found, { type: 'sessionKey', key })
  const changes: Saving['changes'] = {}
  const store = {
    copies: async () => [...copies].map(([id, file]) => ({ id, file })),
  } as unknown as Store
  const given = await change({ core, vault, found, store, changes })
  for (const { id, file } of changes.copies ?? []) {
    if (file)
      copies.set(id, file)
    else
      copies.delete(id)
  }
  const sealed = vault.needsSaving()
    ? vault.seal(found)
    : null
  if (sealed)
    copies.set(copyId(found), changes.replaced ?? found.file)
  row = {
    ...found,
    ...sealed,
    ...changes.row,
    save: { count: found.save.count + 1, id: `${found.save.count + 1}` },
  }
  vault.lock()
  return given
}

/** What a merge does: see `afterRound` in `sync/merge.ts`. */
function elsewhere(slot: 'password' | 'kit', to: string) {
  return save(({ vault, found, changes }) => {
    changes.row = {
      oldAccess: {
        [slot]: copyId(found),
        ...found.oldAccess,
      },
    }
    // Whatever the password is by now
    const approval: Approval = {
      ...ownerOf(vault, 'first words'),
      old: firstFile,
    }
    if (slot === 'password')
      vault.changePassword(approval, toUtf8(to), 'lowMemory')
    else
      vault.newKit(approval, 'normal')
  })
}

function opens(typed: Typed) {
  return keyOf(core, row, typed, async () => [...copies].map(([id, file]) => ({ id, file })))
    .then(found => found.key.toHex() === key.toHex(), codeOf)
}

const setPassword = (to: string, by = words('first words')) => save(saving => edits.changePassword(saving, by, toUtf8(to), 'id'))

it('opens with the old password until the new one was shown', async () => {
  await elsewhere('password', 'other words')
  expect(await opens(words('first words'))).toBe(true)
  expect(await opens(words('other words'))).toBe(true)
  expect(await opens(words('third words'))).toBe('WrongCredential')
  expect(await save(saving => edits.confirmAccess(saving, words('first words'))).catch(codeOf)).toBe('WrongCredential')
  await save(saving => edits.confirmAccess(saving, words('other words')))
  expect(row.oldAccess).toBe(undefined)
  expect(await opens(words('first words'))).toBe('WrongCredential')
})

it('opens with the old password also if the vault has no room for another device', async () => {
  const { vault } = fullVault(core, 'first words', () => {})
  key = vault.sessionKey()
  row = rowOf({
    ...vault.seal(null),
    vaultId: vault.id(),
    deviceId: vault.device(),
    secretKey: vault.secretKey(),
  })
  firstFile = row.file
  await elsewhere('password', 'other words')
  expect(await opens(words('first words'))).toBe(true)
  expect(await opens(words('third words'))).toBe('WrongCredential')
}, 60_000)

it('takes unlocking with the new password for an answer, but not if it changed again since', async () => {
  await elsewhere('password', 'other words')
  const before = row.oldAccess
  await save(saving => edits.passwordShown(saving, 'another'))
  expect(row.oldAccess).toEqual(before)
  await save(saving => edits.passwordShown(saving, row.passwordId))
  expect(row.oldAccess).toBe(undefined)
  expect(await opens(words('first words'))).toBe('WrongCredential')
  expect(await opens(words('other words'))).toBe(true)
})

it('takes no old password because the kit is still open', async () => {
  await elsewhere('kit', '')
  await setPassword('mine')
  expect(await opens(words('first words'))).toBe('WrongCredential')
  expect(await opens(words('mine'))).toBe(true)
  expect(await opens(kit(firstKit))).toBe(true)
})

it('keeps the last password that this device set, also while the kit is open', async () => {
  await elsewhere('kit', '')
  await setPassword('mine')
  await elsewhere('password', 'other words')
  expect(await opens(words('mine'))).toBe(true)
  expect(await opens(words('first words'))).toBe('WrongCredential')
  expect(await opens(kit(firstKit))).toBe(true)
})

it('opens with the old kit until the user has the new one', async () => {
  await elsewhere('kit', '')
  const made = await save(saving => edits.newKit(saving, words('first words'), 'normal'))
  // Chrome could have ended before anybody saw it.
  expect(await opens(kit(firstKit))).toBe(true)
  await save(saving => edits.confirmKit(saving, made.kit.id))
  expect(row.oldAccess).toBe(undefined)
  expect(await opens(kit(firstKit))).toBe('WrongCredential')
  expect(await opens(kit(made.kit.code))).toBe(true)
})

it('opens with the old kit until the user has one that was made here', async () => {
  const first = await save(saving => edits.newKit(saving, words('first words'), 'normal'))
  // Nobody has seen the first one. Making another keeps the one that the user has.
  expect(await opens(kit(firstKit))).toBe(true)
  const made = await save(saving => edits.newKit(saving, words('first words'), 'normal'))
  expect(await opens(kit(firstKit))).toBe(true)
  expect(await opens(kit(first.kit.code))).toBe('WrongCredential')
  expect(await save(saving => edits.eraseEntries(saving, [], true)).catch(codeOf)).toBe('ConfirmAccess')
  await save(saving => edits.confirmKit(saving, made.kit.id))
  expect(row.oldAccess).toBe(undefined)
  expect(await opens(kit(firstKit))).toBe('WrongCredential')
  expect(await opens(kit(made.kit.code))).toBe(true)
})

it('is answered as a whole by the new kit', async () => {
  await elsewhere('password', 'other words')
  const made = await save(saving => edits.newKit(saving, words('first words'), 'normal'))
  expect(await opens(words('first words'))).toBe(true)
  expect(await save(saving => edits.eraseEntries(saving, [], true)).catch(codeOf)).toBe('ConfirmAccess')
  await save(saving => edits.confirmAccess(saving, kit(made.kit.code)))
  expect(row).toMatchObject({ oldAccess: undefined, kitSaved: made.kit.id })
  expect(await opens(words('first words'))).toBe('WrongCredential')
})

it('opens with the old password if a later version changed it, and otherwise says that', async () => {
  const old = copyId(row)
  copies.set(old, row.file)
  const vault = withLaterPassword(core, row.file, key)
  row = {
    ...row,
    ...vault.seal(null),
    deviceId: vault.device(),
    oldAccess: { password: old },
  }
  expect(await opens(words('first words'))).toBe(true)
  expect(await opens(words('third words'))).toBe('NeedsNewerVersion')
  expect(await opens(kit(firstKit))).toBe(true)
  expect(await save(saving => edits.confirmAccess(saving, words('first words'))).catch(codeOf)).toBe('NeedsNewerVersion')
  expect(await save(saving => edits.newKit(saving, words('first words'), 'strict')).catch(codeOf)).toBe('NeedsNewerVersion')
  await setPassword('mine')
  expect(await opens(words('mine'))).toBe(true)
})
