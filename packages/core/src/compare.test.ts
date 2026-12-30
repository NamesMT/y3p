import type { Core } from './core'
import type { Difference, DifferentField, Edit, EntryPick } from './types'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { loadCore, toUtf8 } from './index'
import { CLOCK, codeOf, Device, forge, hex, NOW, ownerOf } from './testing'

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

/** A device with one entry, and a backup of it. */
function withBackup() {
  const device = Device.create(core)
  const id = device.vault.addEntry('password', [
    { type: 'name', value: 'Example' },
    { type: 'account', value: 'me' },
    { type: 'iconHue', value: 7 },
    { type: 'addWebsite', address: 'https://example.com', subdomains: true },
    passwordOf('old-pineapple'),
  ])
  device.save()
  device.saveState(device.vault.exportStarted(device.saved!))
  vi.setSystemTime(NOW + 5000)
  return {
    device,
    id,
    vault: device.vault,
    backup: device.saved!.file,
  }
}

/** Only some of the fields. */
function pick({ id, fields }: Difference, isPicked: (field: DifferentField['field']) => boolean): EntryPick {
  return {
    id,
    fields: fields.filter(({ field }) => isPicked(field)),
  }
}

describe('a backup alone', () => {
  it('can be read without a vault', () => {
    const { device, vault, id, backup } = withBackup()
    const { credential } = device
    const [entry] = vault.list()
    vault.lock()
    const copy = core.openBackup({ file: backup, credential })
    expect(copy.name()).toBe('Home')
    expect(copy.list()).toEqual([entry])
    expect(copy.reveal(id, 'password').map(({ value }) => value)).toEqual(['old-pineapple'])
    expect(copy.dateMs()).toBe(BigInt(NOW))
    expect(copy.needsNewerVersion()).toBe(false)
    copy.wipe()
    expect(codeOf(() => copy.list())).toBe('HandleUsed')

    const wrong = {
      type: 'sessionKey',
      key: new Uint8Array(32),
    } as const
    expect(codeOf(() => core.openBackup({ file: backup, credential: wrong }))).toBe('Damaged')
    expect(codeOf(() => core.openBackup({
      file: backup.slice(1),
      credential,
    }))).toBe('UnknownFormat')
  })
})

describe('another copy of the vault', () => {
  it('is compared field by field, without secrets', () => {
    const { vault, id, backup } = withBackup()
    // The key of the vault opens it, whatever the password is now.
    vault.changePassword(ownerOf(vault), toUtf8('brisk-magpie'), 'lowMemory')
    const old = vault.reveal(id, 'password')[0]!.stamp
    vault.edit(id, [
      { type: 'name', value: 'Renamed' },
      { type: 'account', value: null },
      { type: 'iconHue', value: null },
      { type: 'removeWebsite', address: 'https://example.com' },
      {
        type: 'notes',
        value: toUtf8('only here'),
      },
      passwordOf('new-pineapple'),
    ])
    const summary = vault.list()[0]!
    const copy = vault.openCopy(backup)
    expect(copy.dateMs()).toBe(BigInt(NOW))
    expect(copy.needsNewerVersion()).toBe(false)
    const found = vault.compare(copy)
    const field = (field: DifferentField['field']) => ({
      field,
      inHistory: null,
      version: null,
    })
    expect(found).toEqual([
      {
        id,
        there: {
          ...summary,
          name: 'Example',
          account: 'me',
          iconHue: 7,
          websites: [
            { address: 'https://example.com', subdomains: true },
          ],
          lastChange: {
            atMs: BigInt(NOW),
            device: vault.device(),
          },
          size: expect.any(Number),
        },
        here: 'live',
        fields: [
          field({ type: 'name' }),
          field({ type: 'account' }),
          field({ type: 'iconHue' }),
          {
            field: { type: 'secret', field: 'password' },
            inHistory: old,
            version: old,
          },
          field({ type: 'website', address: 'https://example.com' }),
        ],
        canTake: true,
      },
    ])
    const all = JSON.stringify(found, (_, value) => typeof value === 'bigint'
      ? String(value)
      : value)
    expect(all).not.toContain('pineapple')
    expect(copy.reveal(id, 'password')).toMatchObject([
      { value: 'old-pineapple', stamp: old, current: true },
    ])
    expect(copy.reveal(id, 'notes')).toEqual([])
    expect(codeOf(() => copy.reveal(new Uint8Array(16), 'notes'))).toBe('NotFound')
  })

  it('gives back what the user picks', () => {
    const { device, vault, id, backup } = withBackup()
    vault.edit(id, [
      { type: 'name', value: 'Renamed' },
      { type: 'account', value: 'other' },
      { type: 'removeWebsite', address: 'https://example.com' },
      passwordOf('new-pineapple'),
    ])
    device.save()
    const copy = vault.openCopy(backup)
    const [found] = vault.compare(copy)
    vault.bringBack(copy, [
      pick(found!, field => field.type === 'website' || field.type === 'secret'),
    ])
    expect(vault.list()).toMatchObject([
      {
        name: 'Renamed',
        account: 'other',
        websites: [
          { address: 'https://example.com', subdomains: true },
        ],
      },
    ])
    expect(vault.reveal(id, 'password').map(({ value }) => value)).toEqual([
      'old-pineapple',
      'new-pineapple',
      'old-pineapple',
    ])

    // Then the rest, as it is listed or as a whole.
    const rest = vault.compare(copy)
    expect(rest[0]!.fields.map(({ field }) => field.type)).toEqual(['name', 'account'])
    vault.bringBack(copy, [
      pick(rest[0]!, field => field.type === 'name'),
    ])
    vault.bringBack(copy, [
      { id, fields: null },
    ])
    expect(vault.compare(copy)).toEqual([])
    expect(vault.list()).toMatchObject([
      { name: 'Example', account: 'me' },
    ])
    expect(codeOf(() => vault.bringBack(copy, rest))).toBe('NotFound')

    device.save().reopen()
    expect(device.vault.compare(device.vault.openCopy(backup))).toEqual([])
  })

  it('gives back entries that are in the trash, erased or missing', () => {
    const { device, vault, id, backup } = withBackup()
    const copy = vault.openCopy(backup)
    const whole = [
      { id, fields: null },
    ]
    vault.trash(id)
    expect(vault.compare(copy)).toMatchObject([
      {
        here: 'inTrash',
        fields: [],
        canTake: true,
      },
    ])
    vault.bringBack(copy, [
      { id, fields: [] },
    ])
    expect(vault.compare(copy)).toEqual([])
    vault.trash(id)
    vault.bringBack(copy, whole)
    expect(vault.compare(copy)).toEqual([])

    vault.trash(id)
    vault.erase(id)
    expect(vault.compare(copy)).toMatchObject([
      {
        id,
        here: 'erased',
        fields: [],
      },
    ])
    vault.bringBack(copy, whole)
    expect(vault.compare(copy)).toEqual([])
    vault.edit(id, [
      { type: 'account', value: 'other' },
    ])
    expect(vault.compare(copy)).toMatchObject([
      {
        id,
        here: 'live',
      },
    ])

    // The other way round: the earlier copy knows less.
    const saved = device.save().saved!.file
    const empty = Device.create(core)
    expect(codeOf(() => empty.vault.openCopy(saved))).toBe('WrongPlace')
    const added = vault.addEntry('token', [
      {
        type: 'token',
        value: toUtf8('abc'),
      },
    ])
    const late = vault.openCopy(device.save().saved!.file)
    const earlier = core.restoreBackup({
      file: backup,
      credential: device.credential,
      deviceName: 'Phone',
      clock: CLOCK,
    }).vault
    const missing = earlier.compare(earlier.openCopy(device.saved!.file))
    expect(missing.find(found => hex(found.id) === hex(added))).toMatchObject({
      here: 'missing',
    })
    expect(late.reveal(added, 'token')).toMatchObject([
      { value: 'abc' },
    ])
  })

  it('gives back a secret that only the trash of the copy has', () => {
    const { device, vault, id, backup } = withBackup()
    vault.edit(id, [
      { type: 'name', value: 'Renamed' },
      passwordOf('new-pineapple'),
    ])
    vault.trash(id)
    const copy = vault.openCopy(device.save().saved!.file)
    const earlier = core.restoreBackup({
      file: backup,
      credential: device.credential,
      deviceName: 'Phone',
      clock: CLOCK,
    }).vault
    const late = earlier.openCopy(device.saved!.file)
    expect(vault.compare(copy)).toEqual([])
    expect(earlier.compare(late)).toMatchObject([
      {
        id,
        there: {
          name: 'Renamed',
          inTrash: expect.any(BigInt),
        },
        here: 'live',
        fields: [
          {
            field: { type: 'secret', field: 'password' },
            inHistory: null,
          },
        ],
        canTake: true,
      },
    ])
    earlier.bringBack(late, [
      { id, fields: null },
    ])
    expect(earlier.compare(late)).toEqual([])
    expect(earlier.list()).toMatchObject([
      { name: 'Example', inTrash: null },
    ])
    expect(earlier.reveal(id, 'password').map(({ value }) => value)).toEqual([
      'new-pineapple',
      'old-pineapple',
    ])
  })

  it('is only shown if a later version wrote it', () => {
    const { vault, id, backup } = withBackup()
    const copy = vault.openCopy(forge(backup, vault.sessionKey(), 2))
    vault.edit(id, [
      passwordOf('new-pineapple'),
    ])
    expect(copy.needsNewerVersion()).toBe(true)
    const found = vault.compare(copy)
    expect(found).toMatchObject([
      { id, canTake: false },
    ])
    expect(codeOf(() => vault.bringBack(copy, found))).toBe('NotAllowedForType')
  })

  it('refuses picks that do not fit', () => {
    const { vault, id, backup } = withBackup()
    vault.edit(id, [
      { type: 'name', value: 'Renamed' },
      passwordOf('new-pineapple'),
    ])
    const copy = vault.openCopy(backup)
    const version = vault.compare(copy)[0]!.fields[1]!.version!
    const fields = (...fields: unknown[]) => () => vault.bringBack(copy, [
      { id, fields: fields as DifferentField[] },
    ])
    const secret = { type: 'secret', field: 'password' }
    const name = {
      field: { type: 'name' },
      version: null,
    }
    for (const refused of [
      () => vault.bringBack(copy, []),
      fields(),
      fields(name, name),
      fields({ ...name, version }),
      fields({
        field: { type: 'other' },
        version: null,
      }),
      fields({ field: secret, version: null }),
      fields({
        field: { type: 'secret', field: 'other' },
        version,
      }),
      fields({
        field: secret,
        version: { ...version, tick: 5 },
      }),
      fields({
        field: { type: 'website', address: '\uD800' },
        version: null,
      }),
      () => vault.openCopy('file' as never),
    ])
      expect(codeOf(refused), String(refused)).toBe('InvalidValue')
    expect(codeOf(fields(name, {
      field: secret,
      version: { ...version, tick: 5n },
    }))).toBe('NotFound')
    expect(vault.list()[0]!.name).toBe('Renamed')
  })
})
