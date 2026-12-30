import type { Core } from './core'
import type { Edit } from './types'
import type { Vault } from './vault'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { loadCore, toUtf8 } from './index'
import { CLOCK, codeOf, Device, Files, forge, hex, NOW } from './testing'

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

/** A device with an entry that has an earlier version, and one in the trash. */
function withEntries() {
  const device = Device.create(core)
  const { vault } = device
  const id = vault.addEntry('password', [
    { type: 'name', value: 'Example' },
    { type: 'addWebsite', address: 'https://example.com', subdomains: true },
    passwordOf('old-pineapple'),
  ])
  vault.edit(id, [
    passwordOf('new-pineapple'),
  ])
  const old = vault.addEntry('token', [
    { type: 'name', value: 'Old' },
  ])
  vault.trash(old)
  device.save()
  vi.setSystemTime(NOW + 5000)
  return { device, vault, id, old }
}

const valuesOf = (vault: Vault, id: Uint8Array) => vault.reveal(id, 'password').map(({ value }) => value)

describe('copying to another vault', () => {
  it('gives new entries, which are there after saving', () => {
    const { device, vault, id, old } = withEntries()
    const target = Device.create(core)
    const { entries, refused, conflicts } = vault.copyTo(target.vault, null, true, false)
    expect([refused, conflicts]).toEqual([[], []])
    expect(entries).toHaveLength(2)
    const newOf = (id: Uint8Array) => entries.find(({ from }) => hex(from) === hex(id))!.to
    expect(newOf(id)).not.toEqual(id)
    expect([
      vault.needsSaving(),
      target.vault.needsSaving(),
    ]).toEqual([false, true])

    // Moving: first the target is saved, then the source changes.
    target.save()
    vault.trash(id)
    device.save()
    target.reopen()
    expect(valuesOf(target.vault, newOf(id))).toEqual(['new-pineapple', 'old-pineapple'])
    const list = target.vault.list()
    expect(list).toHaveLength(2)
    expect(list.find(({ name }) => name === 'Example')).toMatchObject({
      id: newOf(id),
      websites: [
        { address: 'https://example.com', subdomains: true },
      ],
      inTrash: null,
      lastChange: {
        atMs: BigInt(NOW + 5000),
        device: target.vault.device(),
      },
    })
    expect(list.find(({ name }) => name === 'Old')).toMatchObject({
      id: newOf(old),
      inTrash: BigInt(NOW),
    })
  })

  it('takes the picked entries, and the trash only if it is wanted', () => {
    const { vault, id, old } = withEntries()
    const target = Device.create(core).vault
    expect(vault.copyTo(target, [id], false, false).entries).toEqual([
      { from: id, to: target.list()[0]!.id },
    ])
    expect(vault.copyTo(target, null, false, false).entries).toHaveLength(1)
    expect(codeOf(() => vault.copyTo(target, [id, old], false, false))).toBe('NotAllowedForType')
    expect(target.list()).toHaveLength(2)
    expect(vault.copyTo(target, [old, id], true, false).entries.map(({ from }) => from)).toEqual([old, id])
  })

  it('ends a conflict, and names the entry', () => {
    const { device: laptop, vault, id } = withEntries()
    const storage = new Files()
    storage.upload(laptop)
    const phone = storage.join(core, laptop.credential, vault.id())
    vault.edit(id, [
      passwordOf('one'),
    ])
    vi.setSystemTime(NOW + 6000)
    phone.vault.edit(id, [
      passwordOf('two'),
    ])
    storage.upload(phone.save())
    storage.sync(laptop.save())
    expect(vault.list().find(entry => hex(entry.id) === hex(id))!.conflicts).toEqual(['password'])

    const target = Device.create(core).vault
    const { entries, conflicts } = vault.copyTo(target, [id], false, false)
    expect(conflicts).toEqual([id])
    expect(target.list()[0]!.conflicts).toEqual([])
    expect(valuesOf(target, entries[0]!.to)).toEqual([
      'two',
      'one',
      'new-pineapple',
      'old-pineapple',
    ])
  })

  it('keeps the ids in a vault with new keys, which can be compared with the old one', () => {
    const { vault, id } = withEntries()
    const target = Device.create(core).vault
    const { entries } = vault.copyTo(target, null, true, true)
    expect(entries.every(({ from, to }) => hex(from) === hex(to))).toBe(true)
    expect(codeOf(() => vault.copyTo(target, null, true, true))).toBe('InvalidValue')

    vault.edit(id, [
      passwordOf('late-pineapple'),
    ])
    const copy = vault.asCopy()
    const found = target.compare(copy)
    expect(found.map(({ id }) => id)).toEqual([id])
    target.bringBack(copy, [
      { id, fields: null },
    ])
    expect(valuesOf(target, id)[0]).toBe('late-pineapple')
    expect(target.compare(copy)).toEqual([])
    vault.lock()
    expect(codeOf(() => target.compare(copy))).toBe('HandleUsed')
  })

  it('turns a backup into a separate vault beside the open one', () => {
    const { device, vault, id } = withEntries()
    device.saveState(vault.exportStarted(device.saved!))
    const restore = (file: Uint8Array) => core.restoreBackup({
      file,
      credential: device.credential,
      deviceName: '',
      clock: CLOCK,
    }).vault
    const { file } = device.saved!
    const backup = core.openBackup({ file, credential: device.credential })
    expect(codeOf(() => backup.copyTo(vault, null, true, false))).toBe('InvalidValue')
    const target = Device.create(core).vault
    const { entries } = backup.copyTo(target, [id], false, false)
    expect(valuesOf(target, entries[0]!.to)).toEqual(['new-pineapple', 'old-pineapple'])
    expect(codeOf(() => backup.copyTo(target, undefined as never, false, false))).toBe('InvalidValue')
    expect(codeOf(() => backup.copyTo(target, null, undefined as never, false))).toBe('InvalidValue')
    backup.wipe()
    expect(codeOf(() => backup.copyTo(target, null, true, false))).toBe('HandleUsed')

    // One that this version cannot read in full.
    const newer = restore(forge(file, vault.sessionKey(), 2))
    expect(newer.isReadOnly()).toBe(true)
    const copy = core.openBackup({
      file: forge(file, vault.sessionKey(), 2),
      credential: device.credential,
    })
    expect(copy.needsNewerVersion()).toBe(true)
    expect(vault.hasUnknownOutsideEntries()).toBe(false)
    expect(vault.asCopy().hasUnknownOutsideEntries()).toBe(false)
    expect(newer.hasUnknownOutsideEntries()).toBe(true)
    expect(copy.hasUnknownOutsideEntries()).toBe(true)
    for (const source of [newer, copy]) {
      expect(source.copyTo(target, [id], false, false)).toEqual({
        entries: [],
        refused: [id],
        conflicts: [],
      })
    }
    expect(codeOf(() => vault.copyTo(newer, null, true, false))).toBe('ReadOnly')
    expect(target.list()).toHaveLength(1)
  })

  it('refuses mistakes without stopping the core', () => {
    const { vault, id } = withEntries()
    const target = Device.create(core).vault
    const wrong: (() => unknown)[] = [
      () => vault.copyTo(vault, null, true, false),
      () => vault.copyTo(target, [], true, false),
      () => vault.copyTo(target, [id, id], true, false),
      () => vault.copyTo(target, [
        id.slice(1),
      ], true, false),
      () => vault.copyTo(target, [id], undefined as never, false),
      // Only `null` means all.
      () => vault.copyTo(target, undefined as never, true, false),
    ]
    for (const run of wrong)
      expect(codeOf(run), String(run)).toBe('InvalidValue')
    expect(codeOf(() => vault.copyTo(target, [
      new Uint8Array(16),
    ], true, false))).toBe('NotFound')
    expect(target.list()).toEqual([])
    target.lock()
    expect(codeOf(() => vault.copyTo(target, null, true, false))).toBe('HandleUsed')
    expect(vault.list()).toHaveLength(2)
  })
})
