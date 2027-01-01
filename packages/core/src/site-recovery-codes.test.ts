import type { Core } from './core'
import type { SiteRecoveryCode } from './types'
import { beforeAll, expect, it } from 'vitest'
import { loadCore, toUtf8 } from './index'
import { codeOf, Device, ownerOf } from './testing'

let core: Core
beforeAll(async () => {
  core = await loadCore()
})

function code(number: number, text: string, used = false): SiteRecoveryCode {
  return {
    id: new Uint8Array(16).fill(number),
    text: toUtf8(text),
    used,
  }
}

it('keep their order, and which ones were used', () => {
  const { vault } = Device.create(core)
  const id = vault.addEntry('password', [
    {
      type: 'siteRecoveryCodes',
      codes: [
        code(2, 'red é'),
        code(1, 'blue', true),
      ],
    },
  ])
  expect(vault.list()).toMatchObject([
    { hasRecoveryCodes: true, hasUnknownFields: false, conflicts: [] },
  ])
  const [first] = vault.reveal(id, 'siteRecoveryCodes')
  expect(first).toMatchObject({ value: 'red é\nblue', current: true, unreadable: false })
  expect(first!.recoveryCodes).toEqual([
    { id: code(2, '').id, text: 'red é', used: false },
    { id: code(1, '').id, text: 'blue', used: true },
  ])

  // With the extra lock, a mark needs no key. The list does.
  const lock = vault.openLock(ownerOf(vault))
  const key = lock.entry(id)
  vault.lockEntry(key)
  vault.edit(id, [
    { type: 'siteRecoveryCodeUsed', id: code(2, '').id },
  ])
  expect(vault.reveal(id, 'siteRecoveryCodes')).toMatchObject([
    { value: '', recoveryCodes: null, locked: true },
  ])
  expect(codeOf(() => vault.edit(id, [
    {
      type: 'siteRecoveryCodes',
      codes: [
        code(3, 'new'),
      ],
    },
  ]))).toBe('Locked')
  const [opened] = vault.revealLocked(key, 'siteRecoveryCodes')
  expect(opened!.recoveryCodes!.map(({ used }) => used)).toEqual([true, true])
  lock.wipe()

  vault.edit(vault.addEntry('code', []), [
    { type: 'siteRecoveryCodes', codes: [] },
  ])
  expect(vault.list().filter(({ hasRecoveryCodes }) => hasRecoveryCodes)).toHaveLength(1)
})

it('refuse what the core refuses', () => {
  const { vault } = Device.create(core)
  const write = (...codes: SiteRecoveryCode[]) => codeOf(() => vault.addEntry('password', [
    { type: 'siteRecoveryCodes', codes },
  ]))
  expect(write(code(1, ''))).toBe('InvalidValue')
  expect(write(code(1, 'a'), code(1, 'b'))).toBe('InvalidValue')
  expect(write({
    ...code(1, 'a'),
    id: new Uint8Array(15),
  })).toBe('InvalidValue')
  expect(write(code(1, 'x'.repeat(257)))).toBe('TooLarge')
  expect(codeOf(() => vault.addEntry('token', [
    {
      type: 'siteRecoveryCodes',
      codes: [
        code(1, 'a'),
      ],
    },
  ]))).toBe('NotAllowedForType')
})
