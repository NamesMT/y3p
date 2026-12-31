import type { Core } from './core'
import type { EntryLock, Lock } from './lock'
import type { Approval, Edit, Storage } from './types'
import type { Vault } from './vault'
import { Buffer } from 'node:buffer'
import { createHash, createHmac, hkdfSync } from 'node:crypto'
import { xchacha20poly1305 } from '@noble/ciphers/chacha.js'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { CLOCK, codeOf, Device, Files, hex, ownerOf, PASSWORD, SERVER } from './testing'

// Each test starts with an instance of its own: its memory never shrinks, so what an earlier one
// used and gave back would hide what this one uses.
let core: Core
let raw: typeof import('../pkg/core.js')
let toUtf8: typeof import('./index').toUtf8
let loadCore: typeof import('./index').loadCore
beforeEach(async () => {
  vi.resetModules()
  ;({ loadCore, toUtf8 } = await import('./index'))
  raw = await import('../pkg/core.js')
  core = await loadCore()
})

/** The memory of the instance that is there. */
function memory() {
  return Buffer.from(raw.initSync({
    module: new Uint8Array(),
  }).memory.buffer)
}

/** The names of the secrets of which any 8 bytes in a row are still in memory. */
function findIn(memory: Buffer, secrets: Record<string, Uint8Array>): string[] {
  const names = new Map<string, string>()
  // By the first two bytes, so that the loop over all memory is fast.
  const starts = new Uint8Array(65_536)
  for (const [name, secret] of Object.entries(secrets)) {
    for (let at = 0; at + 8 <= secret.length; at++) {
      names.set(Buffer.from(secret.subarray(at, at + 8)).toString('latin1'), name)
      starts[secret[at]! << 8 | secret[at + 1]!] = 1
    }
  }
  const found = new Set<string>()
  for (let at = 0; at + 8 <= memory.length; at++) {
    if (starts[memory[at]! << 8 | memory[at + 1]!]) {
      const name = names.get(memory.toString('latin1', at, at + 8))
      if (name)
        found.add(name)
    }
  }
  return Array.from(found)
}

/** What the core calculates with a key: that for `label`, and the step before it. */
function derive(key: Uint8Array, ...label: (string | Uint8Array)[]) {
  const info = Buffer.concat(label.map(part => Buffer.from(part as Uint8Array)))
  return {
    root: new Uint8Array(createHmac('sha256', new Uint8Array(32)).update(key).digest()),
    derived: new Uint8Array(hkdfSync('sha256', key, new Uint8Array(), info, 32)),
    info,
  }
}

/** The lock key, which the core never gives, out of what is sealed for a passkey ("With a passkey" in `spec/lock.md`). */
function lockKeyOf(vaultId: Uint8Array, lockSecret: Uint8Array, sealed: Uint8Array): Uint8Array {
  const { derived, info } = derive(lockSecret, 'y3p/1/passkey/lock', vaultId)
  return xchacha20poly1305(derived, sealed.slice(0, 24), info).decrypt(sealed.slice(24))
}

/** The start of a QR code with this text (ISO/IEC 18004, alphanumeric mode), without what fills it up. */
function alphanumeric(text: string): Uint8Array {
  const values = Array.from(text, char => '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:'.indexOf(char))
  let bits = `0010${text.length.toString(2).padStart(9, '0')}`
  for (let at = 0; at + 1 < values.length; at += 2)
    bits += (values[at]! * 45 + values[at + 1]!).toString(2).padStart(11, '0')
  return new Uint8Array(Math.floor(bits.length / 8)).map((_, at) => Number.parseInt(bits.slice(at * 8, at * 8 + 8), 2))
}

// The arithmetic of a signature on P-256
const ORDER = 0xFFFFFFFF_00000000_FFFFFFFF_FFFFFFFF_BCE6FAAD_A7179E84_F3B9CAC2_FC632551n

const numberOf = (bytes: Uint8Array): bigint => BigInt(`0x${Buffer.from(bytes).toString('hex')}`)

function inverse(value: bigint): bigint {
  let result = 1n
  for (let power = ORDER - 2n, base = value; power > 0n; power >>= 1n, base = base * base % ORDER) {
    if (power & 1n)
      result = result * base % ORDER
  }
  return result
}

/** The two numbers in it, from DER. */
function readSignature(signature: Uint8Array): { r: bigint, s: bigint } {
  const end = 4 + signature[3]!
  return {
    r: numberOf(signature.slice(4, end)),
    s: numberOf(signature.slice(end + 2)),
  }
}

describe('memory of the core', () => {
  it('holds no secret after everything is locked', () => {
    const text = toUtf8
    const words = {
      master: PASSWORD,
      newMaster: 'brisk-magpie-staple',
      // Not ASCII, and long enough to be moved if a buffer grows.
      password: 'crimson-é-'.repeat(20),
      notes: 'turquoise '.repeat(500),
      token: 'violet-umbrella-stand',
      oldPassword: 'older-pineapple-pie',
      entryName: 'Bank of Somewhere',
      website: 'bank-of-somewhere.example',
      vaultName: 'Family vault',
      deviceCode: 'login-for-the-server',
      bucketSecret: 'secret-of-the-bucket',
      local: 'local-secret-value',
    }
    const secrets: Record<string, Uint8Array> = Object.fromEntries(
      Object.entries(words).map(([name, value]) => [
        name,
        text(value),
      ]),
    )
    // Otherwise they would be found in the code of the core.
    expect(findIn(memory(), secrets)).toEqual([])
    const keep = (name: string, value: string | Uint8Array) => {
      secrets[name] = typeof value === 'string'
        ? text(value)
        : value
    }
    const s3: Storage = {
      type: 's3',
      address: 'https://s3.example',
      region: 'eu',
      bucket: 'vaults',
      folder: '',
      keyId: 'key id',
      secret: words.bucketSecret,
      pathStyle: false,
    }

    const { vault, kit } = core.createVault({
      password: secrets.master!,
      setting: 'lowMemory',
      vaultName: words.vaultName,
      deviceName: 'Laptop',
      kit: 'normal',
      clock: CLOCK,
    })
    keep('kit', kit!.code)
    keep('kitWithoutDashes', kit!.code.replaceAll('-', ''))
    // How a QR code holds it, and the squares in the form in which they are made.
    keep('kitInQrCode', alphanumeric(kit!.code))
    const { dark } = core.drawKit(secrets.kit!)
    keep('kitSquares', new Uint8Array(Math.floor(dark.length / 8)).map((_, at) =>
      dark.subarray(at * 8, at * 8 + 8).reduce((byte, square, bit) => byte | square << bit, 0)))
    keep('vaultKey', vault.sessionKey())
    keep('secretKey', vault.secretKey())
    // What the core calculates on the way from the vault key to the secret key.
    const info = Buffer.concat([
      text('y3p/1/secret'),
      vault.id(),
    ])
    const derived = new Uint8Array(hkdfSync('sha256', secrets.vaultKey!, new Uint8Array(), info, 32))
    expect(derived.slice(0, 16)).toEqual(secrets.secretKey)
    keep('restOfSecretKey', derived.slice(16))
    keep('rootOfSecretKey', createHmac('sha256', new Uint8Array(32)).update(secrets.vaultKey!).digest())
    const id = vault.addEntry('password', [
      { type: 'name', value: words.entryName },
      { type: 'addWebsite', address: words.website, subdomains: true },
      { type: 'password', value: secrets.oldPassword! },
      { type: 'notes', value: secrets.notes! },
    ])
    vault.edit(id, [
      { type: 'password', value: secrets.password! },
    ])
    vault.addEntry('token', [
      { type: 'token', value: secrets.token! },
    ])
    keep('otpSecret', new Uint8Array(20).map((_, index) => 200 - index * 7))
    const code = vault.addEntry('code', [
      {
        type: 'otp',
        secret: secrets.otpSecret!,
        algorithm: 'sha1',
        digits: 8,
        period: 30,
      },
    ])
    keep('oneTimeCode', vault.code(code).code)
    keep('otpInBase32', vault.reveal(code, 'otp')[0]!.value)
    expect(core.readSetupKey(secrets.otpInBase32!)).toEqual(secrets.otpSecret)
    expect(vault.reveal(id, 'password')).toHaveLength(2)
    expect(vault.reveal(id, 'notes')[0]!.value).toBe(words.notes)
    expect(vault.list()).toHaveLength(3)
    vault.openLocal(vault.device(), 'draft', vault.sealLocal(vault.device(), 'draft', secrets.local!))

    keep('passkey', new Uint8Array(32).map((_, index) => 90 + index * 5))
    keep('passkeyForLock', new Uint8Array(32).map((_, index) => 250 - index * 3))
    const sealed = vault.sealForPasskey({
      credential: { type: 'password', password: secrets.master!, secretKey: secrets.secretKey! },
    }, secrets.passkey!, secrets.passkeyForLock!)
    core.openWithPasskey({
      vaultId: vault.id(),
      secret: secrets.passkey!,
      sealed: sealed.key,
    })
    // Everything that follows goes through slots with this key in them.
    keep('lockKey', lockKeyOf(vault.id(), secrets.passkeyForLock!, sealed.lock))

    // Everything that opens or takes a vault, also when it fails.
    const device = new Device(core, vault).save()
    const place = () => ({
      saved: device.saved!,
      vaultId: device.vault.id(),
      deviceId: device.vault.device(),
      clock: CLOCK,
    })
    const secretKey = secrets.secretKey!
    const owner = (password: Uint8Array): Approval => ({
      credential: { type: 'password', password, secretKey },
    })
    core.unlock({
      ...place(),
      credential: { type: 'password', password: secrets.master!, secretKey },
    }).lock()
    core.unlock({
      ...place(),
      credential: { type: 'kit', code: secrets.kit! },
    }).lock()
    const wrong = { type: 'password', password: secrets.newMaster!, secretKey } as const
    expect(codeOf(() => core.unlock({
      ...place(),
      credential: wrong,
    }))).toBe('WrongCredential')
    const notText = new Uint8Array([
      ...text('scarlet-tricycle-'.repeat(20)),
      0xFF,
    ])
    keep('notText', notText)
    expect(codeOf(() => vault.changePassword(owner(secrets.master!), notText, 'lowMemory'))).toBe('InvalidValue')
    const before = device.saved!
    vault.changePassword(owner(secrets.master!), secrets.newMaster!, 'lowMemory')
    keep('strictKit', vault.newKit(owner(secrets.newMaster!), 'strict').code)
    device.save()
    const storage = new Files()
    storage.upload(device)
    const paired = vault.pairing(owner(secrets.newMaster!), device.saved!.file, s3)
    keep('pairingPassword', paired.password)
    keep('pairingPasswordWithoutDash', paired.password.replace('-', ''))
    const pairing = core.readPairing(text(paired.code), text(paired.password))
    expect(pairing.storage()).toEqual(s3)
    const credential = { type: 'password', password: secrets.newMaster!, secretKey: pairing } as const
    // Joining uses it up: the client does not have to wipe it.
    const phone = storage.join(core, credential, vault.id(), pairing)
    const update = vault.writeStorageUpdate(owner(secrets.newMaster!), { ...SERVER, deviceCode: words.deviceCode } as Storage)
    keep('updatePassword', update.password)
    phone.vault.readStorageUpdate(text(update.code), text(update.password))
    // One round that is finished, one that was refused, and one that nobody used.
    storage.sync(device)
    const refused = vault.prepareRound(storage.all(), storage.listed())
    expect(codeOf(() => vault.finishRound(refused, null))).toBe('SavedVaultChanged')
    const round = vault.prepareRound(storage.all(), storage.listed())
    const copy = vault.openCopy(before.file)

    // What the vault holds as it is can be found, so this way of looking works.
    const found = findIn(memory(), secrets)
    expect(found).toEqual(expect.arrayContaining([
      'vaultKey',
      'password',
      'oldPassword',
      'notes',
      'token',
      'otpSecret',
      'entryName',
      'website',
      'vaultName',
    ]))
    // The vault does not hold it, but calculates it each time.
    expect(found.filter(name => name.endsWith('ecretKey'))).toEqual([])
    expect(found).not.toContain('lockKey')
    const last = place()
    phone.vault.lock()
    vault.lock()
    expect(codeOf(() => round.outcome())).toBe('HandleUsed')
    expect(codeOf(() => copy.dateMs())).toBe('HandleUsed')
    expect(findIn(memory(), secrets)).toEqual([])

    // What was called last matters: a later call can write over what an earlier one left behind.
    const key = { type: 'sessionKey', key: secrets.vaultKey! } as const
    const { file } = last.saved
    const lastCalls: ((opened: Vault) => unknown)[] = [
      opened => opened,
      opened => opened.secretKey(),
      opened => opened.needsUpload(),
      opened => opened.list(),
      opened => opened.reveal(id, 'password'),
      opened => opened.code(code),
      opened => opened.edit(id, [
        { type: 'notes', value: secrets.notes! },
      ]),
      opened => codeOf(() => opened.edit(id, [
        { type: 'password', value: notText },
      ])),
      opened => opened.seal(last.saved),
      opened => opened.checkBeforeUpload(file),
      opened => opened.prepareRound(storage.all(), null),
      opened => opened.pairing(owner(secrets.newMaster!), file, s3),
      opened => opened.openCopy(file).reveal(id, 'password'),
      opened => opened.rewriteCopy(file),
      opened => opened.changedSince(opened.markOf(file)),
      () => core.drawKit(secrets.kit!),
      (opened) => {
        opened.trash(id)
        opened.erase(id)
        const copy = opened.openCopy(file)
        opened.bringBack(copy, [
          { id, fields: null },
        ])
      },
      (opened) => {
        const target = Device.create(core).vault
        expect(opened.copyTo(target, null, true, false).entries).not.toEqual([])
        target.lock()
      },
      (opened) => {
        const entries = [
          {
            kind: 'password',
            edits: [
              { type: 'name', value: words.entryName },
              { type: 'password', value: secrets.password! },
              { type: 'notes', value: secrets.notes! },
            ],
          },
        ] as const
        expect(opened.lookFor(entries)).toMatchObject([
          { type: 'sameName' },
        ])
        opened.addEntries(entries)
      },
      opened => opened.lookFor([
        {
          kind: 'password',
          edits: [
            { type: 'name', value: words.entryName },
          ],
        },
      ]),
    ]
    for (const call of lastCalls) {
      const opened = core.unlock({ ...last, credential: key })
      call(opened)
      opened.lock()
      expect(findIn(memory(), secrets), String(call)).toEqual([])
    }
    core.restoreBackup({
      file,
      credential: key,
      deviceName: 'Tablet',
      clock: CLOCK,
    }).vault.lock()
    expect(findIn(memory(), secrets)).toEqual([])
    const backup = core.openBackup({ file, credential: key })
    expect(backup.reveal(id, 'password')).not.toEqual([])
    backup.wipe()
    expect(findIn(memory(), secrets)).toEqual([])
  })

  it('holds nothing of a passkey of a website after a call', () => {
    const { vault } = Device.create(core)
    const lock = vault.openLock(ownerOf(vault))
    const privateKey = new Uint8Array(32).map((_, index) => 240 - index * 5)
    const prfSecret = new Uint8Array(32).map((_, index) => 17 + index * 7)
    const input = toUtf8('what the page wants to have a key for')
    const request = {
      rpId: 'example.com',
      challenge: toUtf8('challenge'),
      origin: 'https://example.com',
      topOrigin: null,
      prf: { first: input, second: null },
    }
    const secrets: Record<string, Uint8Array> = { prfSecret, input }
    /** A number of the calculation, as the crates can hold it. */
    const keep = (name: string, value: bigint) => {
      for (const [form, number] of [
        ['', value],
        ['InMontgomeryForm', (value << 256n) % ORDER],
      ] as const) {
        const bytes = Buffer.from(number.toString(16).padStart(64, '0'), 'hex')
        secrets[name + form] = bytes
        secrets[`${name + form}Reversed`] = Buffer.from(bytes).reverse()
      }
    }
    keep('privateKey', numberOf(privateKey))
    const passkey: Edit = {
      type: 'sitePasskey',
      credentialId: new Uint8Array(16),
      algorithm: 1,
      privateKey,
      prfSecret,
      countsByTime: false,
      rpId: 'example.com',
      userHandle: new Uint8Array(),
      userName: '',
      displayName: '',
      createdMs: 0n,
    }
    const id = vault.addEntry('password', [passkey])
    // It is in the open vault, so this way of looking works.
    expect(findIn(memory(), secrets).sort()).toEqual(['prfSecret', 'privateKey'])
    const key = lock.entry(id)
    vault.lockEntry(key)
    key.wipe()
    expect(findIn(memory(), secrets)).toEqual([])

    const { authenticatorData, clientData, signature, prf } = vault.signIn(id, request, lock)
    // Whoever knows the random number of a signature has the private key.
    const { r, s } = readSignature(signature)
    const signed = createHash('sha256').update(authenticatorData).update(createHash('sha256').update(clientData).digest()).digest()
    const random = inverse(s) * (numberOf(signed) + r * numberOf(privateKey)) % ORDER
    keep('random', random)
    keep('negativeRandom', ORDER - random)
    keep('inverseOfRandom', inverse(random))
    keep('product', r * numberOf(privateKey) % ORDER)
    secrets.prfResult = prf!.first
    expect(findIn(memory(), secrets)).toEqual([])

    const exported = vault.exportSitePasskeys(ownerOf(vault), [id])
    expect(exported).toMatchObject([
      { type: 'passkey', prfSecret },
    ])
    expect(findIn(memory(), secrets)).toEqual([])

    // A new one goes into an entry without the extra lock.
    const { entry, attestation } = vault.createSitePasskey([], request, {
      userHandle: toUtf8('7'),
      userName: '',
      displayName: '',
    }, lock)
    secrets.prfResult = attestation.prf!.first
    expect(findIn(memory(), secrets)).toEqual([])
    const [made] = vault.exportSitePasskeys(ownerOf(vault), [entry])
    if (made?.type !== 'passkey')
      throw new Error('no passkey')
    keep('newPrivateKey', numberOf(made.privateKey.slice(36, 68)))
    secrets.newPrfSecret = made.prfSecret!
    expect(findIn(memory(), secrets).sort()).toEqual(['newPrfSecret', 'newPrivateKey'])
    lock.wipe()
    vault.lock()
    expect(findIn(memory(), secrets)).toEqual([])
  })

  it('holds nothing of a round that is over, or that was wiped', () => {
    const storage = new Files()
    const laptop = Device.create(core)
    storage.upload(laptop)
    const phone = storage.join(core, laptop.credential, laptop.vault.id())
    const secrets = {
      password: toUtf8('crimson-pineapple'),
    }
    phone.vault.addEntry('password', [
      { type: 'password', value: secrets.password },
    ])
    phone.save()
    storage.upload(phone)
    phone.vault.lock()
    expect(findIn(memory(), secrets)).toEqual([])

    // The vault of the laptop stays open, and never gets the entry.
    const { vault } = laptop
    const prepare = () => {
      const round = vault.prepareRound(storage.all(), storage.listed())
      expect(round.outcome()).toEqual({ type: 'complete' })
      expect(findIn(memory(), secrets)).toEqual(['password'])
      return round
    }
    const unused = prepare()
    unused.wipe()
    expect(findIn(memory(), secrets)).toEqual([])
    expect(codeOf(() => unused.outcome())).toBe('HandleUsed')
    unused.wipe()

    const stopped = prepare()
    vault.stopRound(stopped, laptop.saved)
    expect(findIn(memory(), secrets)).toEqual([])
    expect(stopped.outcome()).toEqual({ type: 'complete' })
    // It has to wait, and starts again with these.
    expect(stopped.takeAnswers()).not.toBeNull()
    expect(stopped.takeAnswers()).toBeNull()

    for (const how of ['finishRound', 'stopRound'] as const) {
      const refused = prepare()
      expect(codeOf(() => vault[how](refused, null))).toBe('SavedVaultChanged')
      expect(findIn(memory(), secrets)).toEqual([])
      // The client still needs these.
      expect(refused.reports()).toEqual([])
      expect(refused.takeAnswers()).not.toBeNull()
      expect(refused.takeAnswers()).toBeNull()
      expect(codeOf(() => vault[how](refused, laptop.saved))).toBe('HandleUsed')
    }
    expect(vault.list()).toEqual([])
  })

  it('holds nothing of another copy of the vault that was wiped', () => {
    const device = Device.create(core)
    const { credential, vault } = device
    const secrets = {
      password: toUtf8('crimson-pineapple'),
    }
    const old = core.unlock({
      saved: device.saved!,
      vaultId: vault.id(),
      deviceId: vault.device(),
      credential,
      clock: CLOCK,
    })
    old.addEntry('password', [
      { type: 'password', value: secrets.password },
    ])
    const { file } = old.seal(device.saved)
    old.lock()
    const copy = vault.openCopy(file)
    expect(vault.compare(copy)).toHaveLength(1)
    expect(findIn(memory(), secrets)).toEqual(['password'])
    copy.wipe()
    expect(findIn(memory(), secrets)).toEqual([])
    expect(codeOf(() => copy.dateMs())).toBe('HandleUsed')
    expect(codeOf(() => vault.compare(copy))).toBe('HandleUsed')
    copy.wipe()
    expect(vault.list()).toEqual([])
  })

  it('holds nothing of a locked entry in an open vault, also after errors', () => {
    const device = Device.create(core)
    const { vault } = device
    const lockSecret = new Uint8Array(32).map((_, index) => 250 - index * 3)
    const forPasskey = vault.sealForPasskey(ownerOf(vault), new Uint8Array(32), lockSecret)
    const id = vault.addEntry('password', [
      { type: 'name', value: 'Example' },
      {
        type: 'password',
        value: toUtf8('crimson-pineapple'),
      },
    ])
    const plain = device.save().saved!.file
    const lockKey = lockKeyOf(vault.id(), lockSecret, forPasskey.lock)
    const forEntry = derive(lockKey, 'y3p/1/lock', vault.id(), id)
    const newer = toUtf8('turquoise-tricycle')
    const draft = toUtf8('half-typed-draft')
    const secrets = {
      lockSecret,
      lockKey,
      rootOfLockKey: forEntry.root,
      entryKey: forEntry.derived,
      password: toUtf8('crimson-pineapple'),
      newer,
      draft,
    }
    expect(findIn(memory(), secrets)).toEqual(['password'])

    const lock = vault.openLock(ownerOf(vault))
    const key = lock.entry(id)
    vault.lockEntry(key)
    expect(findIn(memory(), secrets).sort()).toEqual(['entryKey', 'lockKey'])
    lock.wipe()
    // It does not hold the other one.
    expect(findIn(memory(), secrets)).toEqual(['entryKey'])
    key.wipe()
    expect(findIn(memory(), secrets)).toEqual([])
    const { file } = device.save().saved!

    const target = Device.create(core).vault
    const newPassword = [
      { type: 'password', value: newer },
    ] as const
    const calls: ((lock: Lock, key: EntryLock) => unknown)[] = [
      (_, key) => vault.revealLocked(key, 'password'),
      (_, key) => key.openDraft(key.sealDraft(draft)),
      (_, key) => vault.sealCopy([key], plain),
      lock => vault.compare(vault.openCopy(file), { here: lock, there: lock }),
      (_, key) => vault.editLocked(key, newPassword),
      (lock) => {
        const copy = vault.openCopy(file)
        vault.bringBack(copy, [
          { id, fields: null },
        ], { here: lock, there: lock })
      },
      (lock) => {
        const there = target.openLock(ownerOf(target))
        expect(vault.copyTo(target, null, true, false, { here: lock, there }).entries).toHaveLength(1)
        there.wipe()
      },
      () => core.openLock({ file, credential: ownerOf(vault).credential }).wipe(),
    ]
    const failing: [code: string, call: (lock: Lock, key: EntryLock) => unknown][] = [
      [
        'WrongCredential',
        () => vault.openLock(ownerOf(vault, 'horse-batterz')),
      ],
      [
        'WrongCredential',
        () => vault.openLockWithPasskey(lockSecret, forPasskey.key),
      ],
      [
        'InvalidValue',
        () => vault.sealForPasskey(ownerOf(vault), lockSecret, lockSecret),
      ],
      [
        'InvalidValue',
        lock => lock.entry(id.slice(1)),
      ],
      [
        'Damaged',
        (_, key) => key.openDraft(key.sealDraft(draft).slice(1)),
      ],
      [
        'InvalidValue',
        (_, key) => vault.editLocked(key, [
          ...newPassword,
          ...newPassword,
        ]),
      ],
      [
        'TooLarge',
        (_, key) => vault.editLocked(key, [
          ...newPassword,
          {
            type: 'name',
            value: 'x'.repeat(1025),
          },
        ]),
      ],
      [
        'InvalidValue',
        (_, key) => vault.editLocked(key, [
          ...newPassword,
          { type: 'iconHue', value: -1 },
        ]),
      ],
      [
        'Damaged',
        (_, key) => vault.sealCopy([key], plain.slice(0, -1)),
      ],
      // One key is missing or wrong.
      [
        'Locked',
        lock => vault.compare(vault.openCopy(file), { here: lock }),
      ],
      [
        'WrongPlace',
        lock => target.compare(target.asCopy(), { here: lock }),
      ],
      [
        'Locked',
        lock => vault.copyTo(target, null, true, false, { here: lock }),
      ],
      [
        'InvalidValue',
        lock => vault.bringBack(vault.openCopy(file), [], { here: lock, there: lock }),
      ],
      [
        'InvalidValue',
        lock => vault.bringBack(vault.openCopy(file), [
          {
            id: id.slice(1),
            fields: null,
          },
        ], { here: lock, there: lock }),
      ],
    ]
    const run = (call: (lock: Lock, key: EntryLock) => unknown) => {
      const lock = vault.openLockWithPasskey(lockSecret, forPasskey.lock)
      const key = lock.entry(id)
      const code = codeOf(() => call(lock, key))
      lock.wipe()
      key.wipe()
      expect(findIn(memory(), secrets), String(call)).toEqual([])
      return code
    }
    for (const call of calls)
      expect(run(call), String(call)).toBeUndefined()
    for (const [code, call] of failing)
      expect(run(call), String(call)).toBe(code)

    // Locking the vault does not wipe them: the client does.
    const left = vault.openLockWithPasskey(lockSecret, forPasskey.lock)
    vault.lock()
    expect(findIn(memory(), secrets)).toEqual(['lockKey'])
    left.wipe()
    expect(findIn(memory(), secrets)).toEqual([])
  })

  // What Argon2id leaves behind gives the hash of the password.
  it('wipes the memory of hashing a password', () => {
    const { vault } = core.createVault({
      password: toUtf8(PASSWORD),
      setting: 'standard',
      vaultName: '',
      deviceName: '',
      kit: null,
      clock: CLOCK,
    })
    vault.lock()
    const all = memory()
    expect(all.length).toBeGreaterThan(64 * 1024 * 1024)
    let used = 0
    for (const byte of all) {
      if (byte !== 0)
        used++
    }
    expect(used).toBeLessThan(4 * 1024 * 1024)
  })

  it('does not grow when a vault is unlocked again', () => {
    const { vault } = core.createVault({
      password: toUtf8(PASSWORD),
      setting: 'standard',
      vaultName: '',
      deviceName: '',
      kit: null,
      clock: CLOCK,
    })
    const device = new Device(core, vault).save()
    const place = {
      saved: device.saved!,
      vaultId: vault.id(),
      deviceId: vault.device(),
      clock: CLOCK,
    }
    const credential = {
      type: 'password',
      password: toUtf8(PASSWORD),
      secretKey: vault.secretKey(),
    } as const
    vault.lock()
    core.unlock({ ...place, credential }).lock()
    const before = memory().length
    expect(before).toBeGreaterThan(64 * 1024 * 1024)
    core.unlock({ ...place, credential }).lock()
    expect(memory().length).toBe(before)
  })

  it('does not keep the files that a call takes', () => {
    const device = Device.create(core)
    const { vault } = device
    const large = new Uint8Array(16 * 1024 * 1024)
    const saved = { ...device.saved!, file: large }
    const stored = [
      {
        device: new Uint8Array(8),
        bytes: large,
      },
    ]
    const calls = () => {
      expect(codeOf(() => vault.confirmSaved(saved))).toBe('SavedVaultChanged')
      expect(codeOf(() => vault.seal(saved))).toBe('SavedVaultChanged')
      core.exported(saved)
      vault.checkBeforeUpload(large)
      const round = vault.prepareRound(stored, null)
      expect(codeOf(() => vault.finishRound(round, saved))).toBe('SavedVaultChanged')
      const credential = {
        type: 'kit',
        code: toUtf8('wrong'),
      } as const
      const place = {
        vaultId: vault.id(),
        deviceId: vault.device(),
        clock: CLOCK,
      }
      expect(codeOf(() => core.unlock({ ...place, saved, credential }))).toBe('TypingMistake')
    }
    calls()
    const before = memory().length
    for (let time = 0; time < 5; time++)
      calls()
    expect(memory().length).toBe(before)
  })

  it('does not keep the files of a call that fails before it starts', () => {
    const device = Device.create(core)
    const { vault } = device
    const large = new Uint8Array(16 * 1024 * 1024)
    const stored = [
      {
        device: new Uint8Array(8),
        bytes: large,
      },
      // Not the id of a device.
      {
        device: new Uint8Array(7),
        bytes: large,
      },
    ]
    const saved = {
      file: large,
      state: {
        ...device.saved!.state,
        lastFinished: {
          // Not a digest.
          contentDigest: new Uint8Array(31),
          atMs: 0n,
          repeats: 0,
        },
      },
    }
    for (const call of [
      () => vault.prepareRound(stored, null),
      () => vault.confirmSaved(saved),
    ]) {
      expect(codeOf(call)).toBe('InvalidValue')
      const before = memory().length
      // More than what hashing the password left free.
      for (let time = 0; time < 20; time++)
        expect(codeOf(call)).toBe('InvalidValue')
      expect(memory().length, String(call)).toBe(before)
    }
  })

  it('takes only the start of a file that is too large', () => {
    const { vault } = Device.create(core)
    const before = memory().length
    const huge = new Uint8Array(256 * 1024 * 1024)
    huge.set(new TextEncoder().encode('Y3PV'))
    const files = [
      {
        device: new Uint8Array(8),
        bytes: huge,
      },
    ]
    expect(vault.prepareRound(files, null).reports()).toEqual([
      { type: 'notRecognised', device: files[0]!.device },
    ])
    const credential = {
      type: 'sessionKey',
      key: vault.sessionKey(),
    } as const
    const restore = (file: Uint8Array) => () =>
      core.restoreBackup({
        file,
        credential,
        deviceName: '',
        clock: CLOCK,
      })
    expect(codeOf(restore(huge))).toBe('TooLarge')
    expect(codeOf(restore(huge.subarray(0, 16 * 1024 * 1024)))).toBe('UnknownFormat')
    expect(memory().length - before).toBeLessThan(32 * 1024 * 1024)
  })
})

describe('memory of JavaScript', () => {
  it.each([
    [
      'server',
      'deviceCode',
      { ...SERVER, deviceCode: 'login-for-the-server' },
    ],
    [
      's3',
      'secret',
      {
        type: 's3',
        address: 'https://s3.example',
        region: 'eu',
        bucket: 'vaults',
        folder: '',
        keyId: 'key id',
        secret: 'secret-of-the-bucket',
        pathStyle: false,
      },
    ],
  ] as [type: 'server' | 's3', field: string, storage: Storage][])('keeps no copy of the login: %s', (type, field, storage) => {
    const { vault } = Device.create(core)
    const login = toUtf8(storage[field as keyof Storage])
    const make = raw.Storage[type] as (...values: unknown[]) => unknown
    let copy: Uint8Array | undefined
    const spy = vi.spyOn(raw.Storage, type)
    const watch = (then: (...values: unknown[]) => unknown) =>
      spy.mockImplementationOnce(((...values: unknown[]) => {
        copy = values.find((value): value is Uint8Array =>
          value instanceof Uint8Array && hex(value) === hex(login))
        return then(...values)
      }) as never)

    watch(make)
    const { code, password } = vault.writeStorageUpdate(ownerOf(vault), storage)
    expect(copy).toEqual(new Uint8Array(login.length))
    expect(vault.readStorageUpdate(toUtf8(code), toUtf8(password))).toEqual(storage)

    copy = undefined
    watch(() => {
      // As the core does it.
      // eslint-disable-next-line no-throw-literal
      throw 'OutOfMemory'
    })
    expect(codeOf(() => vault.writeStorageUpdate(ownerOf(vault), storage))).toBe('OutOfMemory')
    expect(copy).toEqual(new Uint8Array(login.length))
  })

  it('keeps no copy of the secret of a bucket when another value is refused', () => {
    const { vault } = Device.create(core)
    const secret = 'secret-of-the-bucket'
    const encode = vi.spyOn(TextEncoder.prototype, 'encode')
    try {
      expect(codeOf(() => vault.writeStorageUpdate(ownerOf(vault), {
        type: 's3',
        address: 'https://s3.example',
        region: 'eu',
        bucket: 'vaults',
        folder: '',
        keyId: 'key id',
        secret,
        pathStyle: 'true' as never,
      }))).toBe('InvalidValue')
      const copies = encode.mock.results.map(({ value }) => new TextDecoder().decode(value as Uint8Array))
      expect(copies).not.toContain(secret)
    }
    finally {
      encode.mockRestore()
    }
  })
})

describe('a core that stopped', () => {
  /** Makes the next `list` read far outside of the memory, which is a real trap. */
  function breakList() {
    const { list } = raw.Vault.prototype
    vi.spyOn(raw.Vault.prototype, 'list').mockImplementationOnce(function (this: { __wbg_ptr: number }) {
      this.__wbg_ptr = 0xFFFF_FFF0
      return list.call(this as never)
    } as never)
  }

  it('says so, wipes its memory, and is replaced', async () => {
    const { vault } = Device.create(core)
    const round = vault.prepareRound([], null)
    const lock = vault.openLock(ownerOf(vault))
    const key = {
      vaultKey: vault.sessionKey(),
    }
    const old = memory()
    expect(findIn(old, key)).toEqual(['vaultKey'])
    breakList()
    const error = (() => {
      try {
        return vault.list()
      }
      catch (error) {
        return error
      }
    })()
    expect(error).toMatchObject({
      code: 'CoreStopped',
      cause: expect.any(WebAssembly.RuntimeError),
    })
    expect(old.every(byte => byte === 0)).toBe(true)

    const fresh = await loadCore()
    expect(fresh).not.toBe(core)
    const other = Device.create(fresh)
    for (const run of [
      () => vault.name(),
      () => vault.lock(),
      () => round.reports(),
      () => lock.entry(new Uint8Array(16)),
      () => other.vault.compare(other.vault.asCopy(), { here: lock }),
      () => other.vault.finishRound(round, other.saved),
      () => core.readKit(new Uint8Array()),
      () => Device.create(core),
    ])
      expect(codeOf(run)).toBe('CoreStopped')
    expect(other.vault.name()).toBe('Home')
  })

  it('says why, also if it was using a credential or edits', async () => {
    const trap = () => {
      throw new WebAssembly.RuntimeError('unreachable')
    }
    const stopped = expect.objectContaining({
      code: 'CoreStopped',
      cause: expect.any(WebAssembly.RuntimeError),
    })
    const { saved, vault, credential } = Device.create(core)
    const place = {
      saved: saved!,
      vaultId: vault.id(),
      deviceId: vault.device(),
      clock: CLOCK,
    }
    vi.spyOn(raw.Vault, 'unlock').mockImplementationOnce(trap)
    expect(() => core.unlock({ ...place, credential })).toThrow(stopped)

    const other = Device.create(await loadCore())
    vi.spyOn(raw.Edits.prototype, 'name').mockImplementationOnce(trap)
    expect(() => other.vault.addEntry('password', [
      { type: 'name', value: 'Example' },
    ])).toThrow(stopped)

    // Wiping is for a `finally` block, so it must not hide the error either.
    const last = Device.create(await loadCore())
    const round = last.vault.prepareRound([], null)
    vi.spyOn(raw.Vault.prototype, 'finishRound').mockImplementationOnce(trap)
    expect(() => {
      try {
        last.vault.finishRound(round, last.saved)
      }
      finally {
        round.wipe()
      }
    }).toThrow(stopped)

    const { vault: newest } = Device.create(await loadCore())
    const lock = newest.openLock(ownerOf(newest))
    vi.spyOn(raw.Vault.prototype, 'compare').mockImplementationOnce(trap)
    expect(() => {
      try {
        newest.compare(newest.asCopy(), { here: lock, there: lock })
      }
      finally {
        lock.wipe()
      }
    }).toThrow(stopped)
  })

  it('also stops after an error of JavaScript in the middle of a call', async () => {
    const { vault } = Device.create(core)
    vi.spyOn(Date, 'now').mockImplementationOnce(() => {
      throw new Error('crimson')
    })
    const run = () => vault.renameVault('Work')
    expect(run).toThrow(expect.objectContaining({ code: 'CoreStopped', message: 'CoreStopped', cause: undefined }))
    expect(Device.create(await loadCore()).vault.name()).toBe('Home')
  })
})
