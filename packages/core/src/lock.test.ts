import type { Core } from './core'
import type { Approval, Edit, RevealedVersion } from './types'
import type { Vault } from './vault'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { loadCore, toUtf8 } from './index'
import { CLOCK, codeOf, Device, Files, forge, hex, NOW, ownerOf } from './testing'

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

/** A device with a locked entry that has an earlier version, and the key for it. */
function withLocked() {
  const device = Device.create(core)
  const { vault } = device
  const id = vault.addEntry('password', [
    { type: 'name', value: 'Example' },
    passwordOf('old-pineapple'),
  ])
  vault.edit(id, [
    passwordOf('new-pineapple'),
  ])
  const before = device.save().saved!.file
  const lock = vault.openLock(ownerOf(vault))
  const key = lock.entry(id)
  vault.lockEntry(key)
  device.save()
  return { device, vault, id, before, lock, key }
}

/** Every version is there, and none has its value. */
const isHidden = (versions: RevealedVersion[]) => versions.length > 0 && versions.every(({ locked, value }) => locked && !value)

const valuesOf = (vault: Vault, id: Uint8Array) => vault.reveal(id, 'password').map(({ value }) => value)

describe('the key of the extra lock', () => {
  it('is only for the password or the kit', () => {
    const { device, vault, id, key } = withLocked()
    const open = (approval: Approval) => {
      const lock = vault.openLock(approval)
      expect(vault.revealLocked(lock.entry(id), 'password')).toHaveLength(2)
      lock.wipe()
    }
    const old = ownerOf(vault)
    open(old)
    expect(codeOf(() => open(ownerOf(vault, 'horse-batterz')))).toBe('WrongCredential')
    expect(codeOf(() => open({ credential: device.credential as never }))).toBe('WrongCredential')

    // The key stays the same with a new password and kit, and what opens the earlier file is enough.
    const { file } = device.saved!
    const { code } = vault.newKit(old, 'normal')
    vault.changePassword(old, toUtf8('brisk-magpie'), 'lowMemory')
    open({
      credential: {
        type: 'kit',
        code: toUtf8(code),
      },
    })
    open(ownerOf(vault, 'brisk-magpie'))
    expect(codeOf(() => open(old))).toBe('WrongCredential')
    open({ ...old, old: file })
    expect(vault.revealLocked(key, 'password')).toHaveLength(2)
  })

  it('is for a passkey, but not with what unlocks the vault', () => {
    const { vault, id } = withLocked()
    const secret = new Uint8Array(32).fill(9)
    const lockSecret = new Uint8Array(32).fill(8)
    const sealed = vault.sealForPasskey(ownerOf(vault), secret, lockSecret)
    const lock = vault.openLockWithPasskey(lockSecret, sealed.lock)
    expect(vault.revealLocked(lock.entry(id), 'password')).toHaveLength(2)
    for (const [first, second] of [
      [secret, sealed.lock],
      [secret, sealed.key],
      [lockSecret, sealed.key],
    ] as const)
      expect(codeOf(() => vault.openLockWithPasskey(first, second))).toBe('WrongCredential')
    expect(codeOf(() => vault.openLockWithPasskey(lockSecret, sealed.lock.slice(1)))).toBe('Damaged')
    expect(codeOf(() => vault.openLockWithPasskey(lockSecret.slice(1), sealed.lock))).toBe('InvalidValue')
    expect(codeOf(() => vault.openLockWithPasskey(lockSecret, sealed as never))).toBe('InvalidValue')
    expect(codeOf(() => Device.create(core).vault.openLockWithPasskey(lockSecret, sealed.lock))).toBe('WrongCredential')
  })

  it('opens the entries of a backup without its vault', () => {
    const { device, vault, id } = withLocked()
    const { file } = device.saved!
    const { credential } = ownerOf(vault)
    const { credential: sessionKey } = device
    vault.lock()
    const backup = core.openBackup({ file, credential })
    expect(codeOf(() => core.openLock({ file, credential: sessionKey }))).toBe('WrongCredential')
    expect(codeOf(() => core.openLock({
      file: file.slice(0, -1),
      credential,
    }))).toBe('Damaged')
    const lock = core.openLock({ file, credential })
    expect(backup.list()).toMatchObject([
      {
        locked: true,
        sealed: ['password'],
      },
    ])
    expect(isHidden(backup.reveal(id, 'password'))).toBe(true)
    expect(backup.revealLocked(lock.entry(id), 'password')).toMatchObject([
      { value: 'new-pineapple' },
      { value: 'old-pineapple' },
    ])
  })

  it('works until it is wiped, also after the vault was locked', () => {
    const { device, vault, id, lock, key } = withLocked()
    const other = lock.entry(vault.addEntry('password', [
      passwordOf('other'),
    ]))
    lock.wipe()
    lock.wipe()
    for (const run of [
      () => lock.entry(id),
      () => vault.compare(vault.asCopy(), { here: lock }),
      () => vault.compare(vault.asCopy(), { there: lock }),
    ])
      expect(codeOf(run)).toBe('HandleUsed')
    expect(vault.revealLocked(key, 'password')).toHaveLength(2)
    vault.lockEntry(other)

    device.save().reopen()
    expect(device.vault.revealLocked(key, 'password')).toHaveLength(2)
    key.wipe()
    key.wipe()
    const { file } = device.saved!
    const copy = device.vault.openCopy(file)
    for (const run of [
      () => key.sealDraft(new Uint8Array(1)),
      () => key.openDraft(new Uint8Array(1)),
      () => device.vault.lockEntry(key),
      () => device.vault.unlockEntry(key),
      () => device.vault.editLocked(key, [
        passwordOf('x'),
      ]),
      () => device.vault.chooseVersionLocked(key, 'password', {
        tick: 1n,
        device: new Uint8Array(8),
      }),
      () => device.vault.revealLocked(key, 'password'),
      () => device.vault.codeLocked(key),
      () => device.vault.sealCopy([key], file),
      () => copy.revealLocked(key, 'password'),
    ])
      expect(codeOf(run), String(run)).toBe('HandleUsed')
  })

  it('refuses mistakes without stopping the core', () => {
    const { device, vault, id, lock, key } = withLocked()
    for (const run of [
      () => lock.entry(id.slice(1)),
      () => lock.entry(hex(id) as never),
      () => key.sealDraft('text' as never),
      () => key.openDraft(null as never),
      () => vault.sealCopy([key], null as never),
      () => vault.editLocked(key, []),
      () => vault.revealLocked(key, 'name' as never),
      () => vault.chooseVersionLocked(key, 'password', {
        tick: 1 as never,
        device: new Uint8Array(8),
      }),
    ])
      expect(codeOf(run), String(run)).toBe('InvalidValue')

    // Of another vault, and of an entry that is not there.
    const other = Device.create(core).vault
    const foreign = other.openLock(ownerOf(other)).entry(id)
    const missing = lock.entry(new Uint8Array(16))
    const { file } = device.saved!
    const copy = vault.openCopy(file)
    for (const [wrong, code] of [
      [foreign, 'WrongPlace'],
      [missing, 'NotFound'],
    ] as const) {
      for (const run of [
        () => vault.lockEntry(wrong),
        () => vault.unlockEntry(wrong),
        () => vault.editLocked(wrong, [
          passwordOf('x'),
        ]),
        () => vault.revealLocked(wrong, 'password'),
        () => vault.codeLocked(wrong),
        () => copy.revealLocked(wrong, 'password'),
      ])
        expect(codeOf(run), String(run)).toBe(code)
    }
    expect(codeOf(() => vault.sealCopy([foreign], file))).toBe('WrongPlace')
    expect(vault.sealCopy([missing], file)).toBeNull()
    expect(vault.needsSaving()).toBe(false)
  })
})

describe('a locked entry', () => {
  it('shows everything but its secrets', () => {
    const { device, id, key } = withLocked()
    device.reopen()
    const { vault } = device
    expect(vault.list()).toMatchObject([
      {
        name: 'Example',
        locked: true,
        partlyLocked: false,
        sealed: ['password'],
      },
    ])
    expect(isHidden(vault.reveal(id, 'password'))).toBe(true)
    expect(vault.reveal(id, 'notes')).toEqual([])
    const shown = vault.revealLocked(key, 'password')
    expect(shown).toMatchObject([
      { value: 'new-pineapple', current: true, unreadable: false },
      { value: 'old-pineapple', current: false, unreadable: false },
    ])
    // Once more changes nothing.
    vault.lockEntry(key)
    expect(vault.needsSaving()).toBe(false)
    expect(vault.revealLocked(key, 'password')).toEqual(shown)
  })

  it('gives its one-time code only with the key', () => {
    const { vault } = Device.create(core)
    const id = vault.addEntry('code', [
      {
        type: 'otp',
        secret: toUtf8('12345678901234567890'),
        algorithm: 'sha1',
        digits: 8,
        period: 30,
      },
    ])
    const code = vault.code(id)
    const key = vault.openLock(ownerOf(vault)).entry(id)
    expect(vault.codeLocked(key)).toEqual(code)
    vault.lockEntry(key)
    expect(vault.list()).toMatchObject([
      {
        hasCode: true,
        sealed: ['otp'],
      },
    ])
    expect(codeOf(() => vault.code(id))).toBe('Locked')
    expect(vault.codeLocked(key)).toEqual(code)
    expect(vault.revealLocked(key, 'otp')).toMatchObject([
      {
        value: 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ',
        otp: { algorithm: 'sha1', digits: 8, period: 30 },
      },
    ])
  })

  it('takes new secrets and websites only with the key', () => {
    const { vault, id, key } = withLocked()
    const website = { type: 'addWebsite', address: 'https://example.com', subdomains: false } as const
    vault.edit(id, [
      { type: 'name', value: 'Renamed' },
    ])
    for (const edit of [
      passwordOf('newest'),
      website,
    ])
      expect(codeOf(() => vault.edit(id, [edit]))).toBe('Locked')
    vault.editLocked(key, [
      passwordOf('newest'),
      website,
    ])
    expect(vault.list()).toMatchObject([
      {
        name: 'Renamed',
        websites: [
          { address: 'https://example.com', subdomains: false },
        ],
        partlyLocked: false,
        sealed: ['password'],
      },
    ])
    expect(isHidden(vault.reveal(id, 'password'))).toBe(true)

    // A sealed version stays sealed, so picking it needs no key.
    const [, second, first] = vault.revealLocked(key, 'password')
    vault.chooseVersion(id, 'password', second!.stamp)
    expect(vault.revealLocked(key, 'password')[0]!.value).toBe('new-pineapple')
    vault.chooseVersionLocked(key, 'password', first!.stamp)
    expect(vault.revealLocked(key, 'password')[0]!.value).toBe('old-pineapple')
    expect(vault.list()[0]!.sealed).toEqual(['password'])
  })

  it('is plain again after the lock was taken off, but not its earlier versions', () => {
    const { vault, id, key } = withLocked()
    vault.unlockEntry(key)
    expect(vault.list()).toMatchObject([
      { locked: false, partlyLocked: false, sealed: [] },
    ])
    expect(codeOf(() => vault.unlockEntry(key))).toBe('NotAllowedForType')
    expect(valuesOf(vault, id)).toEqual(['new-pineapple', '', ''])
    expect(vault.revealLocked(key, 'password').map(({ value }) => value)).toEqual([
      'new-pineapple',
      'new-pineapple',
      'old-pineapple',
    ])
    vault.edit(id, [
      passwordOf('newest'),
    ])
    expect(vault.list()[0]!.sealed).toEqual([])
  })

  it('is partly locked if another device had not heard of the lock', () => {
    const storage = new Files()
    const laptop = Device.create(core)
    const { vault } = laptop
    const id = vault.addEntry('password', [
      passwordOf('old-pineapple'),
    ])
    storage.upload(laptop.save())
    const phone = storage.join(core, laptop.credential, vault.id())
    storage.sync(laptop)
    const key = vault.openLock(ownerOf(vault)).entry(id)
    vault.lockEntry(key)
    phone.vault.edit(id, [
      passwordOf('from-the-phone'),
    ])
    storage.upload(phone.save())
    storage.sync(laptop.save())
    expect(vault.list()).toMatchObject([
      {
        locked: true,
        partlyLocked: true,
        conflicts: [],
        sealed: [],
      },
    ])
    const [plain] = vault.revealLocked(key, 'password')
    expect(plain!.value).toBe('from-the-phone')
    expect(codeOf(() => vault.chooseVersion(id, 'password', plain!.stamp))).toBe('Locked')

    vault.lockEntry(key)
    expect(vault.list()).toMatchObject([
      {
        locked: true,
        partlyLocked: false,
        sealed: ['password'],
      },
    ])
    storage.sync(laptop.save())
    storage.sync(phone)
    expect(isHidden(phone.vault.reveal(id, 'password'))).toBe(true)
    // The key is the same on every device.
    expect(phone.vault.revealLocked(key, 'password').map(({ value }) => value)).toEqual([
      'from-the-phone',
      'old-pineapple',
    ])
  })

  it('shows the other versions if one does not open', () => {
    const { device, id, key } = withLocked()
    const { vault, saved } = device
    const file = forge(saved!.file, vault.sessionKey(), 1, (plain) => {
      // The first sealed value: a byte string of 104 bytes.
      const at = plain.findIndex((byte, index) => byte === 0x58 && plain[index + 1] === 104)
      expect(at).toBeGreaterThan(0)
      plain[at + 50]! ^= 1
    })
    const versions = vault.openCopy(file).revealLocked(key, 'password')
    expect(versions).toHaveLength(2)
    expect(versions.filter(({ unreadable }) => unreadable)).toMatchObject([
      { value: '' },
    ])
    expect(versions.filter(({ unreadable }) => !unreadable)).toMatchObject([
      {
        value: expect.stringContaining('pineapple'),
      },
    ])

    const copy = vault.openCopy(file)
    const lock = vault.openLock(ownerOf(vault))
    const target = Device.create(core).vault
    expect(copy.copyTo(target, null, true, false, {
      here: lock,
      there: target.openLock(ownerOf(target)),
    })).toEqual({
      entries: [],
      refused: [id],
      conflicts: [],
    })
  })
})

describe('what a device keeps of a locked entry', () => {
  it('has the lock in earlier copies too', () => {
    const { vault, id, before, key } = withLocked()
    expect(vault.openCopy(before).reveal(id, 'password')).toHaveLength(2)
    const sealed = vault.sealCopy([key], before)!
    expect(core.readIds(sealed)).toEqual(core.readIds(before))
    const copy = vault.openCopy(sealed)
    expect(isHidden(copy.reveal(id, 'password'))).toBe(true)
    expect(copy.revealLocked(key, 'password').map(({ value }) => value)).toEqual([
      'new-pineapple',
      'old-pineapple',
    ])
    expect(vault.sealCopy([key], sealed)).toBeNull()

    const other = Device.create(core)
    expect(codeOf(() => vault.sealCopy([key], other.saved!.file))).toBe('WrongPlace')
    expect(codeOf(() => vault.sealCopy([key], before.slice(0, -1)))).toBe('Damaged')
    expect(codeOf(() => vault.sealCopy([key], forge(before, vault.sessionKey(), 2)))).toBe('NeedsNewerVersion')
  })

  it('has it in a copy for several entries at once', () => {
    const { device, vault, id, lock, key } = withLocked()
    const other = vault.addEntry('password', [
      passwordOf('third-pineapple'),
    ])
    const plain = device.save().saved!.file
    const second = lock.entry(other)
    const copy = vault.openCopy(vault.sealCopy([key, second], plain)!)
    expect(isHidden(copy.reveal(other, 'password'))).toBe(true)
    expect(copy.revealLocked(second, 'password').map(({ value }) => value)).toEqual(['third-pineapple'])
    expect(isHidden(copy.reveal(id, 'password'))).toBe(true)
    expect(vault.sealCopy([], plain)).toBeNull()
    second.wipe()
    expect(codeOf(() => vault.sealCopy([key, second], plain))).toBe('HandleUsed')
  })

  it('has it in drafts', () => {
    const { vault, lock, key } = withLocked()
    const plain = toUtf8('{"password":"half-typed"}')
    const sealed = key.sealDraft(plain)
    expect(key.sealDraft(plain)).not.toEqual(sealed)
    expect(key.openDraft(sealed)).toEqual(plain)
    const other = lock.entry(vault.addEntry('password', []))
    expect(codeOf(() => other.openDraft(sealed))).toBe('Damaged')
    expect(codeOf(() => key.openDraft(sealed.slice(1)))).toBe('Damaged')
    expect(codeOf(() => key.openDraft(new Uint8Array()))).toBe('Damaged')
  })
})

describe('locks for two vaults', () => {
  it('compares and brings back locked entries', () => {
    const { device, vault, id, lock, key, before } = withLocked()
    const copy = vault.openCopy(device.saved!.file)
    for (const locks of [
      undefined,
      {},
      { here: lock },
      { there: lock },
      { here: null, there: null },
    ])
      expect(codeOf(() => vault.compare(copy, locks))).toBe('Locked')
    const both = { here: lock, there: lock }
    expect(vault.compare(copy, both)).toEqual([])
    // That an entry is locked is no difference.
    expect(vault.compare(vault.openCopy(before), { here: lock })).toEqual([])

    vault.editLocked(key, [
      passwordOf('newest'),
    ])
    const found = vault.compare(copy, both)
    expect(found).toMatchObject([
      {
        id,
        fields: [
          {
            field: { type: 'secret', field: 'password' },
          },
        ],
        canTake: true,
      },
    ])
    expect(codeOf(() => vault.bringBack(copy, found))).toBe('Locked')
    vault.bringBack(copy, found, both)
    expect(vault.compare(copy, both)).toEqual([])
    expect(isHidden(vault.reveal(id, 'password'))).toBe(true)
    expect(vault.revealLocked(key, 'password')[0]!.value).toBe('new-pineapple')

    const other = Device.create(core).vault
    const foreign = other.openLock(ownerOf(other))
    expect(codeOf(() => vault.compare(copy, { here: lock, there: foreign }))).toBe('WrongPlace')
    expect(codeOf(() => vault.bringBack(copy, found, { here: foreign, there: lock }))).toBe('WrongPlace')
  })

  it('locks what comes back if it is locked in the copy', () => {
    const { device, id, lock, before } = withLocked()
    const early = core.restoreBackup({
      file: before,
      credential: device.credential,
      deviceName: 'Phone',
      clock: CLOCK,
    }).vault
    early.trash(id)
    early.erase(id)
    const copy = early.openCopy(device.saved!.file)
    const picks = [
      { id, fields: null },
    ]
    expect(codeOf(() => early.bringBack(copy, picks, { there: lock }))).toBe('Locked')
    expect(early.list()).toEqual([])
    early.bringBack(copy, picks, { here: lock, there: lock })
    expect(early.list()).toMatchObject([
      {
        id,
        locked: true,
        partlyLocked: false,
        sealed: ['password'],
      },
    ])
  })

  it('copies locked entries with the keys of both', () => {
    const { device, vault, id, lock, key } = withLocked()
    const target = Device.create(core).vault
    const there = target.openLock(ownerOf(target))
    const copy = vault.openCopy(device.saved!.file)
    for (const source of [vault, copy]) {
      for (const [locks, code] of [
        [undefined, 'Locked'],
        [
          { here: lock },
          'Locked',
        ],
        [
          { there },
          'Locked',
        ],
        // The wrong way round.
        [
          { here: there, there: lock },
          'WrongPlace',
        ],
      ] as const)
        expect(codeOf(() => source.copyTo(target, [id], false, false, locks))).toBe(code)
      const { entries, refused } = source.copyTo(target, [id], false, false, { here: lock, there })
      expect(refused).toEqual([])
      const { to } = entries[0]!
      expect(target.list().find(entry => hex(entry.id) === hex(to))).toMatchObject({
        locked: true,
        partlyLocked: false,
        sealed: ['password'],
      })
      expect(isHidden(target.reveal(to, 'password'))).toBe(true)
      expect(target.revealLocked(there.entry(to), 'password').map(({ value }) => value)).toEqual([
        'new-pineapple',
        'old-pineapple',
      ])
      expect(codeOf(() => target.revealLocked(key, 'password'))).toBe('WrongPlace')
    }
    expect(target.list()).toHaveLength(2)
  })
})
