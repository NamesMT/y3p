import type { Core } from './core'
import type { Approval, Edit, Saved, Storage } from './types'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { loadCore, toUtf8, Y3pError } from './index'
import { CLOCK, codeOf, DAY, Device, Files, forge, hex, NOW, ownerOf, PASSWORD, SERVER } from './testing'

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
  vi.restoreAllMocks()
})

const text = toUtf8
const nameOf = (value: string): Edit => ({ type: 'name', value })

/** The place of a vault, and what is saved for it. */
function placeOf({ vault, saved }: Device) {
  return {
    saved: saved!,
    vaultId: vault.id(),
    deviceId: vault.device(),
    clock: CLOCK,
  }
}

describe('vault', () => {
  it('is created, saved and unlocked with each credential', () => {
    const { vault, kit } = core.createVault({
      password: text(PASSWORD),
      setting: 'standard',
      vaultName: 'Home',
      deviceName: 'Laptop',
      kit: 'normal',
      clock: CLOCK,
    })
    expect(vault.needsSaving()).toBe(true)
    const id = vault.addEntry('password', [
      nameOf('Example'),
    ])
    const saved = vault.seal(null)
    expect(vault.needsSaving()).toBe(true)
    vault.confirmSaved(saved)
    expect(vault.needsSaving()).toBe(false)

    expect(vault.name()).toBe('Home')
    expect(vault.kit()).toEqual({
      id: kit!.id,
      kind: 'normal',
      createdMs: BigInt(NOW),
    })
    expect(core.readKit(text(kit!.code.toLowerCase()))).toBe('normal')
    expect(saved.state).toEqual({
      file: expect.any(Uint8Array),
      mark: 'none',
      removed: false,
      lastFinished: null,
    })

    const place = {
      saved: structuredClone(saved),
      vaultId: vault.id(),
      deviceId: vault.device(),
      clock: CLOCK,
    }
    const secretKey = vault.secretKey()
    const key = vault.sessionKey()
    vault.lock()
    expect(secretKey).toHaveLength(16)
    expect(key).toHaveLength(32)
    for (const credential of [
      {
        type: 'password',
        password: text(PASSWORD),
        secretKey,
      },
      {
        type: 'kit',
        code: text(kit!.code),
      },
      { type: 'sessionKey', key },
    ] as const) {
      const opened = core.unlock({ ...place, credential })
      expect(opened.list().map(entry => hex(entry.id))).toEqual([
        hex(id),
      ])
      expect(opened.secretKey()).toEqual(secretKey)
      expect(opened.isReadOnly()).toBe(false)
      opened.lock()
    }
    const wrong = {
      type: 'password',
      password: text('horse-batterz'),
      secretKey,
    } as const
    expect(codeOf(() => core.unlock({ ...place, credential: wrong }))).toBe('WrongCredential')
  })

  it('opens in a new instance with the session key', async () => {
    const device = Device.create(core)
    const { credential } = device
    vi.resetModules()
    const other = await (await import('./index')).loadCore()
    const opened = other.unlock({
      ...placeOf(device),
      credential,
    })
    expect(opened.name()).toBe('Home')
    // Another module, another instance: they share nothing.
    device.vault.renameVault('Work')
    expect(opened.name()).toBe('Home')
  })

  it('changes names, password and kit', () => {
    const device = Device.create(core)
    const { vault } = device
    vault.renameVault('Work ☂')
    vault.renameDevice('Tablet')
    vault.changePassword(ownerOf(vault), text('new password'), 'lowMemory')
    expect(vault.kit()).toBeNull()
    const kit = vault.newKit(ownerOf(vault, 'new password'), 'strict')
    device.save()

    expect(vault.name()).toBe('Work ☂')
    expect(vault.devices()).toEqual([
      {
        id: vault.device(),
        name: 'Tablet',
        addedMs: BigInt(NOW),
        removed: false,
        this: true,
      },
    ])
    expect(core.readKit(text(kit.code))).toBe('strict')
    const unlock = (password: Uint8Array | null) =>
      core.unlock({
        ...placeOf(device),
        credential: {
          type: 'kit',
          code: text(kit.code),
          password,
        },
      })
    expect(unlock(text('new password')).kit()).toMatchObject({ id: kit.id, kind: 'strict' })
    expect(codeOf(() => unlock(text(PASSWORD)))).toBe('WrongCredential')
    expect(codeOf(() => unlock(null))).toBe('InvalidValue')
  })

  it('notices what another tab saved', () => {
    const device = Device.create(core)
    const stale = new Device(core, core.unlock({
      ...placeOf(device),
      credential: device.credential,
    }))
    stale.saved = device.saved
    device.vault.renameVault('Work')
    device.save()
    stale.vault.renameVault('Other')
    stale.saved = device.saved
    expect(codeOf(() => stale.save())).toBe('SavedVaultChanged')
    stale.reopen()
    expect(stale.vault.name()).toBe('Work')
    expect(codeOf(() => stale.vault.seal(null))).toBe('SavedVaultChanged')
  })

  it('is kept if it is too large to upload', () => {
    const device = Device.create(core)
    const notes = new Uint8Array(64 * 1024).fill(0x78)
    for (let count = 0; count < 65; count++) {
      device.vault.addEntry('password', [
        { type: 'notes', value: notes },
      ])
    }
    device.save()
    expect(device.saved!.file.length).toBeGreaterThan(4 * 1024 * 1024)
    expect(device.vault.needsUpload()).toEqual({ type: 'tooLarge' })
    device.reopen()
    expect(device.vault.list()).toHaveLength(65)
  })

  it('checks the clock', () => {
    const { vault } = Device.create(core)
    const storageMs = BigInt(NOW)
    expect(vault.clock()).toBe('fine')
    expect(vault.checkClock({ storageMs: storageMs + BigInt(DAY) + 1n, jumpedMs: 0n })).toBe('wrong')
    expect(vault.clock()).toBe('wrong')
    expect(vault.checkClock({ storageMs, jumpedMs: BigInt(DAY) + 1n })).toBe('wrong')
    expect(vault.checkClock({ storageMs, jumpedMs: 0n })).toBe('fine')
  })

  it('seals local secrets for one device and purpose', () => {
    const { vault } = Device.create(core)
    const device = vault.device()
    const purposes = ['storage', 'draft'] as const
    for (const purpose of purposes) {
      const sealed = vault.sealLocal(device, purpose, text('login'))
      expect(vault.openLocal(device, purpose, sealed)).toEqual(text('login'))
      expect(codeOf(() => vault.openLocal(new Uint8Array(8), purpose, sealed))).toBe('Damaged')
      const other = purposes.find(other => other !== purpose)!
      expect(codeOf(() => vault.openLocal(device, other, sealed))).toBe('Damaged')
      expect(codeOf(() => vault.openLocal(device, 'login' as never, sealed))).toBe('InvalidValue')
    }
    expect(codeOf(() => vault.sealLocal(device, undefined as never, text('login')))).toBe('InvalidValue')
  })

  it('is read-only if a later version wrote it', () => {
    const device = Device.create(core)
    const { credential } = device
    const file = forge(device.saved!.file, device.vault.sessionKey(), 2)
    const place = placeOf(device)
    const vault = core.unlock({
      ...place,
      saved: { ...place.saved, file },
      credential,
    })
    expect(vault.isReadOnly()).toBe(true)
    expect(vault.name()).toBe('Home')
    expect(vault.needsSaving()).toBe(false)
    expect(codeOf(() => vault.renameVault('Work'))).toBe('ReadOnly')
    expect(core.exported({ ...place.saved, file })).toMatchObject({ mark: 'started' })

    const restored = core.restoreBackup({
      file,
      credential,
      deviceName: 'Phone',
      clock: CLOCK,
    })
    expect(restored).toEqual({
      type: 'readOnly',
      vault: expect.anything(),
    })
    expect(restored.vault.isReadOnly()).toBe(true)
  })
})

describe('files, kits and setup keys', () => {
  it('reads the ids of a file without opening it', () => {
    const { saved, vault } = Device.create(core).save()
    const ids = {
      vault: vault.id(),
      device: vault.device(),
      sequence: 2n,
    }
    expect(core.readIds(saved!.file)).toEqual(ids)
    expect(codeOf(() => core.readIds(text('something else')))).toBe('UnknownFormat')
    expect(codeOf(() => core.readIds(saved!.file.slice(0, -1)))).toBe('Damaged')
  })

  it('draws a kit code', () => {
    // The example of codes.md, section 3.
    const { size, dark } = core.drawKit(text('2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW'))
    expect([size, dark.length]).toEqual([25, 625])
    expect(Array.from(dark.subarray(0, 50)).join('')).toBe('1111111001101101101111111' + '1000001000010100001000001')
    expect(core.drawKit(text('2goo8 2oc2o alg7l o4gm2 rclm7 ozrrw'))).toEqual({ size, dark })
    expect(codeOf(() => core.drawKit(text('2G008')))).toBe('TypingMistake')
    expect(codeOf(() => core.drawKit('2G008' as never))).toBe('InvalidValue')
  })

  it('reads a setup key', () => {
    expect(hex(core.readSetupKey(text('jbsw y3dp-ehpk 3pxp')))).toBe('48656c6c6f21deadbeef')
    expect(hex(core.readSetupKey(text('JBSWY3DPEHPK3PXP====')))).toBe('48656c6c6f21deadbeef')
    expect(codeOf(() => core.readSetupKey(text('JBSW1')))).toBe('TypingMistake')
    expect(codeOf(() => core.readSetupKey(text('')))).toBe('InvalidValue')
    expect(codeOf(() => core.readSetupKey('JBSWY3DP' as never))).toBe('InvalidValue')
  })
})

describe('entries', () => {
  it('keep every kind of value', () => {
    const { vault } = Device.create(core)
    const code = vault.addEntry('code', [
      nameOf('Example'),
      { type: 'account', value: 'me@example.com' },
      { type: 'icon', value: '🗝' },
      { type: 'iconHue', value: 359 },
      {
        type: 'otp',
        secret: text('12345678901234567890'),
        algorithm: 'sha1',
        digits: 8,
        period: 30,
      },
      { type: 'addWebsite', address: 'example.com', subdomains: true },
      { type: 'addWebsite', address: 'login.example', subdomains: false },
    ])
    const summary = {
      id: code,
      kind: 'code',
      name: 'Example',
      account: 'me@example.com',
      icon: '🗝',
      iconHue: 359,
      tokenExpiry: null,
      websites: [
        { address: 'example.com', subdomains: true },
        { address: 'login.example', subdomains: false },
      ],
      inTrash: null,
      conflicts: [],
      hasUnknownFields: false,
      hasCode: true,
      hasPassword: false,
      hasRecoveryCodes: false,
      lastChange: {
        atMs: BigInt(NOW),
        device: vault.device(),
      },
      size: expect.any(Number),
      locked: false,
      partlyLocked: false,
      sealed: [],
      sitePasskey: null,
    }
    expect(vault.list()).toEqual([summary])
    vi.setSystemTime(NOW + 5000)
    vault.edit(code, [
      { type: 'removeWebsite', address: 'example.com' },
      { type: 'account', value: null },
      { type: 'icon', value: null },
      { type: 'iconHue', value: null },
    ])
    const websites = summary.websites.slice(1)
    expect(vault.list()).toEqual([
      {
        ...summary,
        account: null,
        icon: null,
        iconHue: null,
        websites,
        lastChange: {
          ...summary.lastChange,
          atMs: BigInt(NOW + 5000),
        },
      },
    ])

    // RFC 6238, appendix B.
    vi.setSystemTime(1_111_111_109_000)
    expect(vault.code(code)).toEqual({ code: '07081804', validSeconds: 1, period: 30 })
    expect(vault.reveal(code, 'otp')).toEqual([
      {
        stamp: {
          tick: expect.any(BigInt),
          device: vault.device(),
        },
        value: 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ',
        otp: { algorithm: 'sha1', digits: 8, period: 30 },
        sitePasskey: null,
        recoveryCodes: null,
        current: true,
        conflicting: false,
        unreadable: false,
        locked: false,
      },
    ])

    const token = vault.addEntry('token', [
      {
        type: 'token',
        value: text('t0ken'),
      },
      { type: 'tokenExpiry', value: 20_819n },
      {
        type: 'notes',
        value: text('for é'),
      },
    ])
    expect(vault.list().find(({ kind }) => kind === 'token')).toMatchObject({ id: token, tokenExpiry: 20_819n, name: '' })
    expect(vault.reveal(token, 'token')).toMatchObject([
      { value: 't0ken', otp: null },
    ])
    expect(vault.reveal(token, 'notes')).toMatchObject([
      { value: 'for é' },
    ])
    expect(codeOf(() => vault.code(token))).toBe('NotAllowedForType')
  })

  it('take several edits as one, or none of them', () => {
    const { vault } = Device.create(core)
    const id = vault.addEntry('password', [])
    expect(vault.list()[0]).toMatchObject({ lastChange: null, size: 7 })
    vault.edit(id, [
      { type: 'addWebsite', address: 'two.example', subdomains: false },
      { type: 'addWebsite', address: 'one.example', subdomains: true },
      nameOf('Example'),
    ])
    const before = vault.list()
    expect(before[0]).toMatchObject({
      name: 'Example',
      websites: [
        { address: 'one.example', subdomains: true },
        { address: 'two.example', subdomains: false },
      ],
    })
    expect(before[0]!.size).toBeGreaterThan(50)
    expect(codeOf(() => vault.edit(id, []))).toBe('InvalidValue')
    expect(codeOf(() => vault.edit(id, [
      nameOf('One'),
      nameOf('Two'),
    ]))).toBe('InvalidValue')
    expect(codeOf(() => vault.edit(id, [
      {
        type: 'password',
        value: text('new'),
      },
      nameOf('x'.repeat(1025)),
    ]))).toBe('TooLarge')
    expect(vault.list()).toEqual(before)
    expect(vault.reveal(id, 'password')).toEqual([])
  })

  it('keep older versions until they are cleared', () => {
    const { vault } = Device.create(core)
    const id = vault.addEntry('password', [
      {
        type: 'password',
        value: text('first'),
      },
    ])
    vault.edit(id, [
      {
        type: 'password',
        value: text('second'),
      },
    ])
    const values = () => vault.reveal(id, 'password').map(({ value }) => value)
    expect(values()).toEqual(['second', 'first'])
    vault.chooseVersion(id, 'password', vault.reveal(id, 'password')[1]!.stamp)
    expect(values()).toEqual(['first', 'second', 'first'])
    vault.clearHistory(id, 'password')
    expect(values()).toEqual(['first'])
  })

  it('go through the trash', () => {
    const { vault } = Device.create(core)
    const [one, two, three] = ['1', '2', '3'].map(name => vault.addEntry('password', [
      nameOf(name),
      {
        type: 'password',
        value: text('secret'),
      },
    ])) as
      [Uint8Array, Uint8Array, Uint8Array]
    for (const id of [one, two, three])
      vault.trash(id)
    expect(vault.list().map(entry => entry.inTrash)).toEqual([
      BigInt(NOW),
      BigInt(NOW),
      BigInt(NOW),
    ])
    expect(vault.reveal(one, 'password')).toMatchObject([
      { value: 'secret' },
    ])
    expect(codeOf(() => vault.edit(one, [
      nameOf('x'),
    ]))).toBe('NotFound')
    vault.restore(one)
    vault.erase(two)
    expect(vault.list()).toHaveLength(2)
    expect(codeOf(() => vault.erase(one))).toBe('NotAllowedForType')
    expect(codeOf(() => vault.restore(two))).toBe('NotFound')

    vi.setSystemTime(NOW + 400 * DAY)
    expect(vault.list().filter(({ inTrash }) => inTrash !== null)).toMatchObject([
      {
        id: three,
        inTrash: BigInt(NOW),
      },
    ])
  })

  it('are listed without their secrets', () => {
    const { vault } = Device.create(core)
    vault.addEntry('password', [
      {
        type: 'password',
        value: text('crimson-secret'),
      },
      {
        type: 'notes',
        value: text('turquoise-secret'),
      },
    ])
    vault.addEntry('token', [
      {
        type: 'token',
        value: text('violet-secret'),
      },
    ])
    const secret = {
      type: 'otp',
      secret: text('emerald-secret'),
      algorithm: 'sha256',
      digits: 6,
      period: 60,
    } as const
    vault.addEntry('code', [secret])
    const list = JSON.stringify(vault.list(), (_, value) => typeof value === 'bigint'
      ? `${value}`
      : value)
    expect(list).toContain('"password"')
    // The secret of a code in base32, as `reveal` gives it.
    for (const word of ['secret', 'MVWWK4TBNRSC2'])
      expect(list).not.toContain(word)
  })
})

describe('sync', () => {
  /** Two devices that know each other. */
  function pair() {
    const storage = new Files()
    const laptop = Device.create(core)
    storage.upload(laptop)
    const phone = storage.join(core, laptop.credential, laptop.vault.id())
    storage.sync(laptop)
    return { storage, laptop, phone }
  }

  // Whoever finds an open vault has its key, and must not get further with that.
  it('does the sensitive things only for the password or the kit', () => {
    const storage = new Files()
    const laptop = Device.create(core)
    storage.upload(laptop)
    const { vault } = laptop
    const file = storage.of(vault)!
    const all = [
      approval => vault.approve(approval),
      approval => vault.sealForPasskey(approval, new Uint8Array(32), new Uint8Array(32).fill(1)),
      approval => vault.openLock(approval),
      approval => vault.changePassword(approval, text('new password'), 'lowMemory'),
      approval => vault.newKit(approval, 'normal'),
      approval => vault.pairing(approval, file, SERVER),
      approval => vault.writeStorageUpdate(approval, SERVER),
    ] satisfies ((approval: Approval) => unknown)[]
    const key = {
      type: 'sessionKey',
      key: vault.sessionKey(),
    } as never
    for (const run of all) {
      expect(codeOf(() => run({ credential: key }))).toBe('WrongCredential')
      expect(codeOf(() => run({ credential: key, old: file }))).toBe('WrongCredential')
      expect(codeOf(() => run(ownerOf(vault, 'horse-batterz')))).toBe('WrongCredential')
    }
    expect(vault.needsSaving()).toBe(false)

    const old = ownerOf(vault)
    vault.changePassword(old, text('new password'), 'lowMemory')
    expect(codeOf(() => vault.approve(old))).toBe('WrongCredential')
    vault.approve({ ...old, old: file })
    const { code } = vault.newKit(ownerOf(vault, 'new password'), 'normal')
    vault.approve({
      credential: {
        type: 'kit',
        code: text(code),
      },
    })
  })

  it('opens a vault with a passkey', () => {
    const { vault } = Device.create(core)
    const secret = new Uint8Array(32).fill(9)
    const lockSecret = new Uint8Array(32).fill(8)
    const { key: sealed, lock } = vault.sealForPasskey(ownerOf(vault), secret, lockSecret)
    const vaultId = vault.id()
    expect(core.openWithPasskey({ vaultId, secret, sealed })).toEqual(vault.sessionKey())
    for (const [first, second] of [
      [
        new Uint8Array(32),
        sealed,
      ],
      [lockSecret, sealed],
      // What opens locked entries never unlocks the vault.
      [secret, lock],
      [lockSecret, lock],
    ] as const) {
      expect(codeOf(() => core.openWithPasskey({
        vaultId,
        secret: first,
        sealed: second,
      }))).toBe('WrongCredential')
    }
    expect(codeOf(() => core.openWithPasskey({
      vaultId,
      secret,
      sealed: sealed.slice(1),
    }))).toBe('Damaged')
    for (const [first, second] of [
      [
        secret.slice(1),
        lockSecret,
      ],
      [
        secret,
        lockSecret.slice(1),
      ],
      [secret, undefined as never],
      // The client asked the passkey for the same input twice.
      [
        secret,
        secret.slice(),
      ],
    ] as const)
      expect(codeOf(() => vault.sealForPasskey(ownerOf(vault), first, second))).toBe('InvalidValue')
  })

  it('pairs a new device', () => {
    const storage = new Files()
    const laptop = Device.create(core)
    expect(laptop.vault.needsUpload()).toEqual({ type: 'now' })
    expect(codeOf(() => laptop.vault.pairing(ownerOf(laptop.vault), laptop.saved!.file, SERVER))).toBe('InvalidValue')
    storage.upload(laptop)
    expect(laptop.vault.needsUpload()).toEqual({ type: 'no' })
    expect(laptop.saved!.state).toMatchObject({
      mark: 'finished',
      lastFinished: {
        atMs: BigInt(NOW),
        repeats: 0,
      },
    })
    laptop.reopen()

    const s3: Storage = {
      type: 's3',
      address: 'https://s3.example',
      region: 'eu',
      bucket: 'vaults',
      folder: '',
      keyId: 'key id',
      secret: 'bucket secret',
      pathStyle: true,
    }
    const { code, password } = laptop.vault.pairing(ownerOf(laptop.vault), storage.of(laptop.vault)!, s3)
    expect(code).toMatch(/^y3p-pair:/)
    expect(codeOf(() => core.readPairing(text(code), text('00000-00000')))).toBe('WrongCredential')
    const pairing = core.readPairing(text(code), text(password.toLowerCase()))
    expect(pairing.vault()).toEqual(laptop.vault.id())
    expect(pairing.storage()).toEqual(s3)

    const deviceId = new Uint8Array(8).fill(5)
    const join = (word: string, vaultId = pairing.vault(), id = deviceId) => core.join({
      vaultId,
      deviceId: id,
      files: storage.all(),
      listed: storage.listed(),
      credential: {
        type: 'password',
        password: text(word),
        secretKey: pairing,
      },
      deviceName: 'Phone',
      pairing,
      clock: CLOCK,
    })
    expect(codeOf(() => join('wrong password'))).toBe('WrongCredential')
    expect(codeOf(() => join(PASSWORD, new Uint8Array(16)))).toBe('WrongPlace')
    expect(codeOf(() => join(PASSWORD, undefined, laptop.vault.device()))).toBe('InvalidValue')
    expect(codeOf(() => join(PASSWORD, undefined, new Uint8Array(7)))).toBe('InvalidValue')
    const { vault, secretKey, reports, notRemoved } = join(PASSWORD)
    expect(vault.device()).toEqual(deviceId)
    expect(notRemoved).toEqual([])
    // It is used up now, and wiping it once more does no harm.
    expect(codeOf(() => pairing.vault())).toBe('HandleUsed')
    pairing.wipe()
    expect(reports).toEqual([])
    expect(secretKey).toEqual(laptop.vault.secretKey())
    expect(vault.devices().map(({ name }) => name).sort()).toEqual(['Laptop', 'Phone'])
    const phone = new Device(core, vault).save()
    phone.reopen()
    storage.upload(phone)
    expect(storage.sync(laptop)).toEqual([])
    expect(laptop.vault.devices()).toHaveLength(2)
  })

  it('uses up a pairing code that is only the secret key', () => {
    const storage = new Files()
    const laptop = Device.create(core)
    storage.upload(laptop)
    const { code, password } = laptop.vault.pairing(ownerOf(laptop.vault), storage.of(laptop.vault)!, SERVER)
    const pairing = core.readPairing(text(code), text(password))
    const credential = {
      type: 'password',
      password: text(PASSWORD),
      secretKey: pairing,
    } as const
    storage.join(core, credential, laptop.vault.id())
    expect(codeOf(() => pairing.storage())).toBe('HandleUsed')
  })

  it('merges edits, and shows conflicts', () => {
    const { storage, laptop, phone } = pair()
    const id = laptop.vault.addEntry('password', [
      {
        type: 'password',
        value: text('start'),
      },
    ])
    laptop.save()
    storage.sync(laptop)
    storage.sync(phone)
    laptop.vault.edit(id, [
      {
        type: 'password',
        value: text('one'),
      },
    ])
    phone.vault.edit(id, [
      {
        type: 'password',
        value: text('two'),
      },
    ])
    laptop.save()
    phone.save()
    storage.sync(laptop)
    storage.sync(phone)
    storage.sync(laptop)
    for (const { vault } of [laptop, phone]) {
      expect(vault.list()[0]!.conflicts).toEqual(['password'])
      const versions = vault.reveal(id, 'password')
      expect(versions.map(version => version.conflicting)).toEqual([true, true, false])
      expect(versions.map(version => version.value).sort()).toEqual(['one', 'start', 'two'])
    }
  })

  it('asks about a large removal, and takes the answers', () => {
    const { storage, laptop, phone } = pair()
    const ids = Array.from({ length: 10 }, (_, index) => laptop.vault.addEntry('password', [
      nameOf(`${index}`),
    ]))
    laptop.save()
    storage.sync(laptop)
    storage.sync(phone)
    ids.forEach(id => phone.vault.trash(id))
    phone.vault.erase(ids[0]!)
    phone.save()
    storage.sync(phone)

    const { vault } = laptop
    const round = vault.prepareRound(storage.all(), null)
    const outcome = round.outcome()
    if (outcome.type !== 'ask')
      throw new Error(outcome.type)
    expect(outcome.entries).toHaveLength(10)
    expect(outcome.entries).toContainEqual({ id: ids[0], removal: 'erased' })
    expect(outcome.entries).toContainEqual({ id: ids[1], removal: 'trashed' })
    expect(vault.stopRound(round, laptop.saved)).toEqual({ type: 'nothing' })
    const answers = round.takeAnswers()!
    expect(round.takeAnswers()).toBeNull()
    answers.add(outcome.entries.slice(0, 1), 'keep')
    answers.add(outcome.entries.slice(1), 'accept')

    const again = vault.prepareRound(storage.all(), storage.listed(), answers)
    expect(codeOf(() => answers.add([], 'keep'))).toBe('HandleUsed')
    expect(again.outcome()).toEqual({ type: 'complete' })
    expect(vault.finishRound(again, laptop.saved)).toEqual({ type: 'file' })
    expect(vault.list().filter(entry => entry.inTrash === null)).toHaveLength(1)
  })

  it('gives the answers back if the round came too late', () => {
    const { storage, laptop } = pair()
    const round = laptop.vault.prepareRound(storage.all(), storage.listed())
    expect(round.takeAnswers()).toBeNull()
    laptop.vault.renameVault('Work')
    expect(codeOf(() => laptop.vault.finishRound(round, laptop.saved))).toBe('InvalidValue')
    expect(round.takeAnswers()).not.toBeNull()
  })

  it('reports what is wrong in storage', () => {
    const { storage, laptop, phone } = pair()
    const device = phone.vault.device()
    const stored = storage.of(phone.vault)!
    const reports = (bytes: Uint8Array | null) => {
      const files = storage.all().filter(file => hex(file.device) !== hex(device))
      if (bytes)
        files.push({ device, bytes })
      const round = laptop.vault.prepareRound(files, files.map(file => file.device))
      laptop.vault.stopRound(round, laptop.saved)
      return round.reports()
    }
    const key = laptop.vault.sessionKey()
    const otherFormat = stored.with(5, 0x03)
    expect(reports(stored)).toEqual([])
    expect(reports(null)).toEqual([
      { type: 'missing', device },
    ])
    expect(reports(stored.with(200, stored[200]! ^ 1))).toContainEqual({ type: 'unreadable', device })
    expect(reports(otherFormat)).toContainEqual({ type: 'notRecognised', device })
    expect(reports(forge(stored, key, 2))).toContainEqual({ type: 'needsNewerVersion', device })
    // Not opened, and not copied either: see `memory.test.ts`.
    const large = new Uint8Array(5 * 1024 * 1024)
    large.set(stored)
    expect(reports(large)).toContainEqual({ type: 'notRecognised', device })
  })

  it('reports a new password and kit, and an entry that came back', () => {
    const { storage, laptop, phone } = pair()
    const id = laptop.vault.addEntry('password', [
      nameOf('Mail'),
    ])
    laptop.save()
    storage.sync(laptop)
    storage.sync(phone)
    phone.vault.trash(id)
    phone.vault.erase(id)
    phone.save()
    laptop.vault.edit(id, [
      nameOf('Renamed'),
    ])
    vi.setSystemTime(NOW + 1000)
    laptop.vault.changePassword(ownerOf(laptop.vault), text('new password'), 'lowMemory')
    laptop.vault.newKit(ownerOf(laptop.vault, 'new password'), 'normal')
    laptop.save()
    storage.upload(laptop)

    const round = () => phone.vault.prepareRound(storage.all(), storage.listed())
    const waiting = round()
    expect(waiting.reports()).toHaveLength(3)
    phone.vault.stopRound(waiting, phone.saved)
    expect(waiting.reports()).toEqual([])
    const finished = round()
    phone.vault.finishRound(finished, phone.saved)
    const device = laptop.vault.device()
    const dateMs = BigInt(NOW + 1000)
    expect(finished.reports()).toEqual([
      { type: 'passwordChanged', device, dateMs },
      { type: 'kitChanged', device, dateMs },
      { type: 'entryCameBack', id },
    ])
  })

  it('does not overwrite what it cannot read', () => {
    const { storage, laptop } = pair()
    const { vault } = laptop
    const own = storage.of(vault)!
    vault.renameVault('Work')
    laptop.save()
    for (const [type, file] of [
      [
        'notRecognised',
        own.with(5, 0x03),
      ],
      [
        'needsNewerVersion',
        forge(own, vault.sessionKey(), 2),
      ],
    ] as const) {
      expect(vault.checkBeforeUpload(file)).toEqual({ type })
    }
  })

  // `undefined` is what a map gives for a file that was not downloaded.
  it('takes only `null` for a file that storage does not have', () => {
    const { laptop, phone } = pair()
    const missing = undefined as never
    expect(codeOf(() => laptop.vault.checkBeforeUpload(missing))).toBe('InvalidValue')
    expect(codeOf(() => laptop.vault.removeDevice(phone.vault.device(), missing))).toBe('InvalidValue')
    expect(laptop.vault.devices().some(({ removed }) => removed)).toBe(false)
    expect(laptop.vault.checkBeforeUpload(null).type).toBe('continue')
    laptop.vault.removeDevice(phone.vault.device(), null)
    expect(laptop.vault.devices().some(({ removed }) => removed)).toBe(true)
  })

  it('starts an upload again if another file is saved', () => {
    const { storage, laptop } = pair()
    const { vault } = laptop
    const check = vault.checkBeforeUpload(storage.of(vault))
    if (check.type !== 'continue')
      throw new Error(check.type)
    vault.renameVault('Work')
    expect(vault.needsUpload()).toEqual({ type: 'saveFirst' })
    laptop.save()
    expect(vault.uploadStarted(laptop.saved!, check.ready)).toEqual({ type: 'otherFile' })
  })

  it('waits if storage does not keep an upload', () => {
    const { storage, laptop } = pair()
    storage.files.delete(hex(laptop.vault.device()))
    const round = laptop.vault.prepareRound(storage.all(), storage.listed())
    const toSave = laptop.vault.finishRound(round, laptop.saved)
    expect(toSave.type).toBe('file')
    laptop.save()
    expect(laptop.vault.needsUpload()).toEqual({
      type: 'after',
      atMs: BigInt(NOW + 60_000),
    })
  })

  it('gives a copied device a new id', () => {
    const { storage, laptop } = pair()
    const copy = new Device(core, core.unlock({
      ...placeOf(laptop),
      credential: laptop.credential,
    }))
    copy.saved = laptop.saved
    for (const device of [laptop, copy]) {
      device.vault.addEntry('password', [
        nameOf('new'),
      ])
      device.save()
    }
    storage.upload(laptop)
    expect(copy.vault.checkBeforeUpload(storage.of(copy.vault))).toEqual({ type: 'roundFirst' })

    const old = copy.vault.device()
    const sealed = copy.vault.sealLocal(old, 'storage', text('login'))
    const round = copy.vault.prepareRound(storage.all(), storage.listed())
    const toSave = copy.vault.finishRound(round, copy.saved)
    expect(toSave).toEqual({
      type: 'asNewDevice',
      old,
      new: copy.vault.device(),
    })
    expect(copy.vault.device()).not.toEqual(old)
    expect(copy.vault.openLocal(old, 'storage', sealed)).toEqual(text('login'))
    copy.save()
    storage.upload(copy)
    storage.sync(laptop)
    expect(laptop.vault.list()).toHaveLength(2)
  })

  it('merges the late upload of a removed device if the user wants it', () => {
    const { storage, laptop, phone } = pair()
    const device = phone.vault.device()
    laptop.vault.removeDevice(device, storage.of(phone.vault))
    laptop.save()
    storage.upload(laptop)
    phone.vault.addEntry('password', [
      nameOf('Only here'),
    ])
    phone.save()
    storage.upload(phone)
    expect(storage.sync(laptop)).toEqual([
      { type: 'removedDeviceChanged', device },
    ])
    expect(laptop.vault.list()).toEqual([])

    const answers = core.newAnswers()
    expect(codeOf(() => answers.mergeRemoved(new Uint8Array(7)))).toBe('InvalidValue')
    answers.mergeRemoved(device)
    const round = laptop.vault.prepareRound(storage.all(), storage.listed(), answers)
    expect(laptop.vault.finishRound(round, laptop.saved)).toEqual({ type: 'file' })
    expect(round.reports()).toEqual([])
    expect(laptop.vault.list()).toHaveLength(1)
    laptop.vault.removeDevice(device, storage.of(phone.vault))
    laptop.save()
    expect(storage.sync(laptop)).toEqual([])
  })

  it('removes a device, which then refuses every edit', () => {
    const { storage, laptop, phone } = pair()
    phone.vault.addEntry('password', [
      nameOf('Only here'),
    ])
    phone.save()
    storage.upload(phone)
    const removed = phone.vault.device()
    expect(codeOf(() => laptop.vault.removeDevice(removed, storage.of(phone.vault)))).toBe('StorageChanged')
    storage.sync(laptop)
    laptop.vault.removeDevice(removed, storage.of(phone.vault))
    laptop.save()
    storage.upload(laptop)
    expect(laptop.vault.devices().find(device => !device.this)).toMatchObject({ id: removed, removed: true })

    const round = phone.vault.prepareRound(storage.all(), storage.listed())
    expect(round.outcome()).toEqual({ type: 'removed' })
    expect(round.reports()).toContainEqual({ type: 'removedHere' })
    const toSave = phone.vault.finishRound(round, phone.saved)
    if (toSave.type !== 'state')
      throw new Error(toSave.type)
    expect(toSave.state.removed).toBe(true)
    phone.saveState(toSave.state)
    expect(phone.vault.isRemoved()).toBe(true)
    expect(phone.vault.needsUpload()).toEqual({ type: 'removed' })

    // Its old vault is only shown and exported.
    const id = phone.vault.list()[0]!.id
    expect(phone.vault.isReadOnly()).toBe(false)
    expect(codeOf(() => phone.vault.edit(id, [
      nameOf('Too late'),
    ]))).toBe('ReadOnly')
    expect(codeOf(() => phone.vault.renameVault('Too late'))).toBe('ReadOnly')
    expect(phone.vault.needsSaving()).toBe(false)
    expect(phone.vault.list()).toMatchObject([
      { name: 'Only here' },
    ])
    phone.saveState(phone.vault.exportStarted(phone.saved!))
    expect(phone.saved!.state).toMatchObject({ mark: 'finished', removed: true })
  })

  it('saves what a removed device had edited before', () => {
    const { storage, laptop, phone } = pair()
    laptop.vault.removeDevice(phone.vault.device(), storage.of(phone.vault))
    laptop.save()
    storage.upload(laptop)
    phone.vault.addEntry('password', [
      nameOf('Only here'),
    ])
    const round = phone.vault.prepareRound(storage.all(), storage.listed())
    expect(phone.vault.finishRound(round, phone.saved)).toEqual({ type: 'file' })
    expect(phone.vault.isRemoved()).toBe(true)
    phone.save()
    expect(phone.saved!.state.removed).toBe(true)

    const { credential } = phone
    const opened = core.unlock({
      ...placeOf(phone),
      credential,
    })
    expect(opened.isRemoved()).toBe(true)
    expect(opened.list()).toMatchObject([
      { name: 'Only here' },
    ])
  })

  it('exports a backup, and restores it', () => {
    const device = Device.create(core)
    const { credential, vault } = device
    const { file } = device.saved!
    expect(core.exported(device.saved!)).toEqual({ ...device.saved!.state, mark: 'started' })
    device.saveState(vault.exportStarted(device.saved!))
    expect(device.saved!.state.mark).toBe('started')
    const restored = core.restoreBackup({
      file,
      credential,
      deviceName: 'Phone',
      clock: CLOCK,
    })
    expect(restored.type).toBe('new')
    expect(restored.vault.id()).toEqual(vault.id())
    expect(restored.vault.devices()).toHaveLength(2)
  })

  it('names the devices whose removal a backup takes back', () => {
    const { storage, laptop, phone } = pair()
    storage.sync(laptop)
    laptop.vault.removeDevice(phone.vault.device(), storage.of(phone.vault))
    laptop.save()
    const restored = core.restoreBackup({
      file: laptop.saved!.file,
      credential: laptop.credential,
      deviceName: 'Tablet',
      clock: CLOCK,
    })
    expect(restored).toMatchObject({
      type: 'new',
      notRemoved: [
        phone.vault.device(),
      ],
    })
    expect(restored.vault.devices().some(({ removed }) => removed)).toBe(false)
  })

  it('leaves a notice in the old storage, in one file only', () => {
    const { storage, laptop, phone } = pair()
    storage.sync(laptop)
    const { vault } = laptop
    const sealed = vault.sealNotice(laptop.saved, 'storageMoved')
    laptop.saved = sealed
    vault.confirmSaved(sealed)
    expect(vault.needsSaving()).toBe(true)
    const check = vault.checkBeforeUpload(storage.of(vault))
    if (check.type !== 'continue')
      throw new Error(check.type)
    const start = vault.uploadStarted(sealed, check.ready)
    if (start.type !== 'upload')
      throw new Error(start.type)
    laptop.saveState(start.state)
    expect(vault.uploadFinished(laptop.saved, start.upload)).toBe(null)
    storage.files.set(hex(vault.device()), sealed.file)
    expect(storage.sync(phone)).toMatchObject([
      {
        type: 'moved',
        device: vault.device(),
        kind: 1n,
      },
    ])
    laptop.save()
    storage.upload(laptop)
    expect(storage.sync(phone)).toEqual([])
    expect(codeOf(() => vault.sealNotice(laptop.saved, 'other' as never))).toBe('InvalidValue')
  })

  it('knows the files that an old password still opens', () => {
    const { storage, laptop, phone } = pair()
    storage.sync(laptop)
    const file = storage.of(phone.vault)!
    expect(laptop.vault.oldSlots(file)).toEqual({ password: false, kit: false })
    laptop.vault.changePassword(ownerOf(laptop.vault), text('brisk-magpie'), 'lowMemory')
    expect(laptop.vault.oldSlots(file)).toEqual({ password: true, kit: false })
    expect(codeOf(() => Device.create(core).vault.oldSlots(file))).toBe('WrongPlace')
  })

  it('carries a folder in Google Drive in both kinds of code', () => {
    const { vault } = Device.create(core)
    const drive: Storage = {
      type: 'googleDrive',
      accountId: '1234',
      accountName: 'änä@mail.example',
      folderId: 'folder-1',
    }
    const { code, password } = vault.writeStorageUpdate(ownerOf(vault), drive)
    expect(vault.readStorageUpdate(text(code), text(password))).toEqual(drive)
    expect(codeOf(() => vault.writeStorageUpdate(ownerOf(vault), { ...drive, folderId: '\uD800' }))).toBe('InvalidValue')
  })

  it('carries an account of OneDrive in a code', () => {
    const { vault } = Device.create(core)
    const oneDrive: Storage = {
      type: 'oneDrive',
      accountId: 'tenant.1234',
      accountName: 'älex@mail.example',
    }
    const { code, password } = vault.writeStorageUpdate(ownerOf(vault), oneDrive)
    expect(vault.readStorageUpdate(text(code), text(password))).toEqual(oneDrive)
    expect(codeOf(() => vault.writeStorageUpdate(ownerOf(vault), { ...oneDrive, accountId: '\uD800' }))).toBe('InvalidValue')
  })

  it('carries a new login for the storage', () => {
    const { laptop, phone } = pair()
    const { code, password } = laptop.vault.writeStorageUpdate(ownerOf(laptop.vault), SERVER)
    expect(code).toMatch(/^y3p-store:/)
    expect(phone.vault.readStorageUpdate(text(code), text(password))).toEqual(SERVER)
    const other = Device.create(core)
    expect(codeOf(() => other.vault.readStorageUpdate(text(code), text(password)))).toBe('WrongCredential')
    expect(codeOf(() => core.readPairing(text(code), text(password)))).toBe('WrongCodeKind')
  })
})

describe('errors', () => {
  it('have the code of the core and nothing else', () => {
    const error = (() => {
      try {
        core.readKit(text('crimson'))
      }
      catch (error) {
        return error
      }
    })()
    expect(error).toBeInstanceOf(Y3pError)
    expect(error).toMatchObject({ code: 'TypingMistake', message: 'TypingMistake', name: 'Y3pError' })
  })

  // The other tests have the rest.
  it('come from every part', () => {
    const device = Device.create(core)
    const { vault } = device
    const create = (password: string) => core.createVault({
      password: text(password),
      setting: 'lowMemory',
      vaultName: '',
      deviceName: '',
      kit: null,
      clock: CLOCK,
    })
    expect(codeOf(() => create('abé'))).toBe('PasswordTooShort')
    expect(codeOf(() => vault.renameVault('x'.repeat(1025)))).toBe('TooLarge')
    expect(codeOf(() => vault.trash(new Uint8Array(16)))).toBe('NotFound')
    expect(codeOf(() => core.readPairing(text('something'), text('')))).toBe('UnknownFormat')

    // The password is checked before the secret key.
    const unlockWith = (password: string, secretKey: Uint8Array) => () => core.unlock({
      ...placeOf(device),
      credential: {
        type: 'password',
        password: text(password),
        secretKey,
      },
    })
    expect(codeOf(unlockWith('abé', new Uint8Array(15)))).toBe('PasswordTooShort')
    expect(codeOf(unlockWith('abcd', new Uint8Array(15)))).toBe('InvalidValue')

    const { credential } = device
    const unlock = (file: Saved['file']) => () => {
      const place = placeOf(device)
      core.unlock({
        ...place,
        saved: { ...place.saved, file },
        credential,
      })
    }
    const { file } = device.saved!
    const noKeys = (plain: Uint8Array) => {
      // The length of the body, then a map without the keys that must be there.
      plain.fill(0).set([0, 0, 0, 1, 0xA0])
    }
    expect(codeOf(unlock(forge(file, vault.sessionKey(), 1, noKeys)))).toBe('InvalidContents')
    expect(codeOf(unlock(file.slice(0, 5000)))).toBe('Damaged')
    // Without memory for a copy. The array itself uses none, because nobody writes to it.
    expect(codeOf(() => vault.openLocal(vault.device(), 'draft', new Uint8Array(2 ** 31)))).toBe('OutOfMemory')

    vi.spyOn(crypto, 'getRandomValues').mockImplementation(() => {
      throw new Error('no random bytes')
    })
    expect(codeOf(() => vault.seal(device.saved))).toBe('RandomFailed')
    vi.setSystemTime(2 ** 47)
    vault.checkClock({
      storageMs: BigInt(2 ** 47),
      jumpedMs: 0n,
    })
    expect(codeOf(() => vault.renameVault('Work'))).toBe('ClockExhausted')
    expect(vault.name()).toBe('Home')
  })

  it('refuse what is not text', () => {
    const { vault } = Device.create(core)
    const lone = 'pass\uD800word'
    expect(codeOf(() => toUtf8(lone))).toBe('InvalidValue')
    expect(codeOf(() => vault.renameVault(lone))).toBe('InvalidValue')
    expect(codeOf(() => vault.addEntry('password', [
      nameOf(lone),
    ]))).toBe('InvalidValue')
    const id = vault.addEntry('password', [])
    const invalid = new Uint8Array([0x70, 0xED, 0xA0, 0x80])
    expect(codeOf(() => vault.edit(id, [
      { type: 'password', value: invalid },
    ]))).toBe('InvalidValue')
    expect(codeOf(() => vault.changePassword(ownerOf(vault), invalid, 'lowMemory'))).toBe('InvalidValue')
    expect(vault.reveal(id, 'password')).toEqual([])
    // A pair is fine.
    vault.renameVault('🗝')
    expect(vault.name()).toBe('🗝')
  })

  // WebAssembly would take each of these as another value.
  it('refuse numbers and values that do not fit', () => {
    const device = Device.create(core)
    const { vault } = device
    const saved = device.saved!
    const id = vault.addEntry('code', [])
    const token = vault.addEntry('token', [])
    const otp = {
      type: 'otp',
      secret: text('secret'),
      algorithm: 'sha1',
      digits: 6,
      period: 30,
    } as const
    const wrong: (() => unknown)[] = [
      () => vault.edit(id, [
        { type: 'iconHue', value: 65_536 + 5 },
      ]),
      () => vault.edit(id, [
        { type: 'iconHue', value: 5.5 },
      ]),
      () => vault.edit(id, [
        { type: 'iconHue', value: -1 },
      ]),
      () => vault.edit(id, [
        { ...otp, digits: 256 + 6 },
      ]),
      () => vault.edit(id, [
        { ...otp, period: 65_536 + 30 },
      ]),
      () => vault.edit(id, [
        { ...otp, algorithm: 'md5' as never },
      ]),
      () => vault.edit(id, [
        { type: 'other' } as never,
      ]),
      () => vault.edit(token, [
        { type: 'tokenExpiry', value: 2n ** 64n + 5n },
      ]),
      () => vault.edit(token, [
        { type: 'tokenExpiry', value: -1n },
      ]),
      () => vault.edit(token, [
        { type: 'tokenExpiry', value: 5 as never },
      ]),
      // Only `null` empties a field.
      ...(['account', 'icon', 'iconHue'] as const).map(type => () => vault.edit(id, [
        { type, value: undefined as never },
      ])),
      () => vault.edit(token, [
        { type: 'tokenExpiry' } as never,
      ]),
      // WebAssembly would take both as `false`.
      () => vault.edit(id, [
        { type: 'addWebsite', address: 'https://example.com', subdomains: 'true' as never },
      ]),
      () => vault.writeStorageUpdate(ownerOf(vault), {
        type: 's3',
        address: 'https://s3.example',
        region: '',
        bucket: 'vault',
        folder: '',
        keyId: 'key',
        secret: 'secret',
        pathStyle: 'true' as never,
      }),
      () => vault.addEntry('other' as never, []),
      () => vault.reveal(id, 'other' as never),
      () => vault.newKit(ownerOf(vault), 'other' as never),
      () => vault.changePassword(ownerOf(vault), 'a password' as never, 'lowMemory'),
      () => vault.changePassword(ownerOf(vault), text(PASSWORD), 'other' as never),
      () => vault.trash(id.slice(1)),
      () => vault.trash(hex(id) as never),
      () => vault.prepareRound([], [
        new Uint8Array(7),
        new Uint8Array(9),
      ]),
      () => vault.checkClock({ storageMs: null, jumpedMs: -1n }),
      () => vault.confirmSaved({
        ...saved,
        state: { ...saved.state, removed: null as never },
      }),
      () => vault.confirmSaved({
        ...saved,
        state: { ...saved.state, mark: 'other' as never },
      }),
    ]
    for (const run of wrong)
      expect(codeOf(run), String(run)).toBe('InvalidValue')
    expect(vault.list()).toHaveLength(2)
  })

  it('tell that a vault is locked', () => {
    const { vault, saved } = Device.create(core)
    vault.lock()
    expect(codeOf(() => vault.list())).toBe('HandleUsed')
    expect(codeOf(() => vault.seal(saved))).toBe('HandleUsed')
    expect(codeOf(() => vault.lock())).toBe('HandleUsed')
  })
})
