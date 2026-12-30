import type { Core } from './core'
import type { Credential, Edit } from './types'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { loadCore, toUtf8 } from './index'
import { CLOCK, codeOf, Device, forge, NOW, ownerOf, PASSWORD } from './testing'

let core: Core
beforeAll(async () => {
  core = await loadCore()
})

beforeEach(() => {
  vi.useFakeTimers({
    toFake: ['Date'],
    now: NOW,
  })
})
afterEach(() => {
  vi.useRealTimers()
})

function passwordOf(value: string): Edit {
  return {
    type: 'password',
    value: toUtf8(value),
  }
}

/** A device with one entry, and the file that is saved then. */
function withEntry() {
  const device = Device.create(core)
  const { vault } = device
  const id = vault.addEntry('password', [
    { type: 'name', value: 'Example' },
    passwordOf('old-pineapple'),
  ])
  const { file } = device.save().saved!
  vi.setSystemTime(NOW + 5000)
  return { device, vault, id, file }
}

describe('an earlier copy on this device', () => {
  it('opens only with the new password and kit after it was written again', () => {
    const { device, vault, id } = withEntry()
    const secretKey = vault.secretKey()
    const typed = (password: string): Credential => ({
      type: 'password',
      password: toUtf8(password),
      secretKey,
    })
    const kitOf = (code: string): Credential => ({
      type: 'kit',
      code: toUtf8(code),
    })
    const oldKit = vault.newKit(ownerOf(vault), 'normal')
    const { file } = device.save().saved!
    const open = (file: Uint8Array, credential: Credential) => codeOf(() => core.restoreBackup({
      file,
      credential,
      deviceName: '',
      clock: CLOCK,
    }).vault.lock())
    expect(open(file, typed(PASSWORD))).toBeUndefined()
    expect(open(file, kitOf(oldKit.code))).toBeUndefined()

    vault.changePassword(ownerOf(vault), toUtf8('brisk-magpie'), 'lowMemory')
    const newKit = vault.newKit(ownerOf(vault, 'brisk-magpie'), 'normal')
    vault.edit(id, [
      passwordOf('new-pineapple'),
    ])
    const copy = vault.rewriteCopy(file)
    expect(open(copy, typed(PASSWORD))).toBe('WrongCredential')
    expect(open(copy, kitOf(oldKit.code))).toBe('WrongCredential')
    expect(open(copy, typed('brisk-magpie'))).toBeUndefined()
    expect(open(copy, kitOf(newKit.code))).toBeUndefined()

    expect(core.readIds(copy)).toEqual(core.readIds(file))
    const opened = vault.openCopy(copy)
    expect(vault.compare(opened)).toEqual(vault.compare(vault.openCopy(file)))
    expect(opened.reveal(id, 'password')[0]!.value).toBe('old-pineapple')
  })

  it('of another vault or a damaged one is refused', () => {
    const { vault, file } = withEntry()
    const other = Device.create(core)
    for (const call of ['rewriteCopy', 'markOf'] as const) {
      expect(codeOf(() => vault[call](other.saved!.file))).toBe('WrongPlace')
      expect(codeOf(() => vault[call](file.slice(0, -1)))).toBe('Damaged')
      expect(codeOf(() => vault[call](null as never))).toBe('InvalidValue')
    }
    // One of a later version keeps saying so.
    const newer = vault.rewriteCopy(forge(file, vault.sessionKey(), 2))
    expect(vault.openCopy(newer).needsNewerVersion()).toBe(true)
  })
})

describe('what a backup lacks', () => {
  it('is new entries and secrets, and a number for the rest', () => {
    const { vault, id, file } = withEntry()
    const second = vault.addEntry('token', [])
    const mark = vault.markOf(file)
    expect(vault.changedSince(mark)).toEqual({
      important: [second],
      others: 0,
    })

    vault.trash(second)
    expect(vault.changedSince(mark)).toEqual({ important: [], others: 0 })
    vault.edit(id, [
      { type: 'name', value: 'Renamed' },
    ])
    expect(vault.changedSince(mark)).toEqual({ important: [], others: 1 })
    vault.edit(id, [
      passwordOf('new-pineapple'),
    ])
    expect(vault.changedSince(mark)).toEqual({
      important: [id],
      others: 0,
    })
  })

  it('is not known without a mark of this version', () => {
    const { vault } = withEntry()
    expect(codeOf(() => vault.changedSince(new Uint8Array()))).toBe('InvalidValue')
    expect(codeOf(() => vault.changedSince(Uint8Array.fromHex('83028080')))).toBe('NeedsNewerVersion')
    expect(codeOf(() => vault.changedSince(null as never))).toBe('InvalidValue')
  })
})
