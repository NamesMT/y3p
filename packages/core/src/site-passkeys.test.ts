import type { Core } from './core'
import type { Assertion, Ceremony, Edit, SitePasskey } from './types'
import { Buffer } from 'node:buffer'
import { createHash, createHmac, createPrivateKey, createPublicKey, verify } from 'node:crypto'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { loadCore, toUtf8 } from './index'
import { codeOf, Device, NOW, ownerOf } from './testing'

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

const USER = {
  userHandle: toUtf8('user 7'),
  userName: 'alex',
  displayName: 'Alex ✓',
}
const REQUEST: Ceremony = {
  rpId: 'example.com',
  challenge: toUtf8('challenge'),
  origin: 'https://login.example.com',
  topOrigin: null,
  prf: null,
}
const WITH_PRF: Ceremony = {
  ...REQUEST,
  prf: {
    first: toUtf8('one'),
    second: toUtf8('two'),
  },
}
const EDITS: Edit[] = [
  { type: 'name', value: 'Example' },
]

/** As a website does it. */
function isValid(publicKey: Uint8Array, { authenticatorData, clientData, signature }: Assertion): boolean {
  const key = createPublicKey({
    key: Buffer.from(publicKey),
    format: 'der',
    type: 'spki',
  })
  return verify('sha256', Buffer.concat([
    authenticatorData,
    createHash('sha256').update(clientData).digest(),
  ]), key, signature)
}

const read = (clientData: Uint8Array): unknown => JSON.parse(new TextDecoder().decode(clientData))

function imported(changes: Partial<SitePasskey> = {}): Edit {
  return {
    type: 'sitePasskey',
    credentialId: new Uint8Array(20).fill(1),
    algorithm: 1,
    privateKey: new Uint8Array(32).fill(3),
    prfSecret: null,
    countsByTime: true,
    rpId: 'example.com',
    userHandle: new Uint8Array(),
    userName: '',
    displayName: '',
    createdMs: 5n,
    ...changes,
  }
}

describe('passkeys of websites', () => {
  it('binds a verified related origin to the original RP for this request only', () => {
    const { vault } = Device.create(core)
    const foreign = { ...REQUEST, origin: 'https://shop.example.net' }
    expect(codeOf(() => vault.createSitePasskey(EDITS, foreign, USER))).toBe('InvalidValue')
    const verified = { ...foreign, relatedOrigin: true }
    const { entry, attestation } = vault.createSitePasskey(EDITS, verified, USER)
    expect(read(attestation.clientData)).toMatchObject({ origin: foreign.origin, crossOrigin: false })
    expect(codeOf(() => vault.signIn(entry, foreign))).toBe('InvalidValue')
    expect(codeOf(() => vault.signIn(entry, { ...verified, topOrigin: 'https://example.org' }))).toBe('InvalidValue')
    expect(codeOf(() => vault.signIn(entry, { ...verified, origin: 'http://localhost' }))).toBe('InvalidValue')
    const assertion = vault.signIn(entry, verified)
    expect(read(assertion.clientData)).toMatchObject({ origin: foreign.origin })
    expect(isValid(attestation.publicKey, assertion)).toBe(true)
    expect(isValid(attestation.publicKey, vault.signIn(entry, REQUEST))).toBe(true)
    for (const rpId of [
      'localhost',
      'example.com:443',
      '127.0.0.1',
      'example.com/',
    ])
      expect(codeOf(() => vault.createSitePasskey(EDITS, { ...verified, rpId }, USER))).toBe('InvalidValue')
  })

  it('are created, saved, and sign in', () => {
    const device = Device.create(core)
    const { vault } = device
    const { entry, attestation } = vault.createSitePasskey(EDITS, { ...REQUEST, topOrigin: 'https://outside.example' }, USER)
    expect(read(attestation.clientData)).toEqual({
      type: 'webauthn.create',
      challenge: Buffer.from('challenge').toString('base64url'),
      origin: 'https://login.example.com',
      crossOrigin: true,
      topOrigin: 'https://outside.example',
    })
    expect(attestation.credentialId).toHaveLength(16)
    expect(attestation.prf).toBeNull()
    expect(Buffer.from(attestation.attestationObject).subarray(-attestation.authenticatorData.length))
      .toEqual(Buffer.from(attestation.authenticatorData))
    expect(vault.list()).toMatchObject([
      {
        id: entry,
        kind: 'password',
        name: 'Example',
        locked: false,
        sitePasskey: {
          ...USER,
          rpId: 'example.com',
          algorithm: 1,
          credentialId: attestation.credentialId,
          createdMs: BigInt(NOW),
        },
      },
    ])
    device.save()

    const assertion = vault.signIn(entry, REQUEST)
    expect(isValid(attestation.publicKey, assertion)).toBe(true)
    expect(assertion.credentialId).toEqual(attestation.credentialId)
    expect(assertion.userHandle).toEqual(USER.userHandle)
    expect(assertion.prf).toBeNull()
    expect(read(assertion.clientData)).toMatchObject({ type: 'webauthn.get', crossOrigin: false })
    expect(Buffer.from(assertion.authenticatorData.slice(0, 32)))
      .toEqual(createHash('sha256').update('example.com').digest())
    // Another answer of the same passkey does not fit.
    expect(isValid(attestation.publicKey, { ...assertion, authenticatorData: attestation.authenticatorData })).toBe(false)
    expect(vault.needsSaving()).toBe(false)
  })

  it('count the open vault as verification only when asked to, and never for a locked one', () => {
    const { vault } = Device.create(core)
    const flags = ({ authenticatorData }: { authenticatorData: Uint8Array }) => authenticatorData[32]
    const request = { ...WITH_PRF, openVaultVerifies: true }
    const { entry, attestation } = vault.createSitePasskey(EDITS, request, USER)
    expect(flags(attestation)).toBe(0x4D)
    const assertion = vault.signIn(entry, request)
    expect(flags(assertion)).toBe(0x0D)
    expect(assertion.prf).toEqual(attestation.prf)
    expect(isValid(attestation.publicKey, assertion)).toBe(true)
    expect(codeOf(() => vault.signIn(entry, { ...request, openVaultVerifies: 1 } as unknown as Ceremony))).toBe('InvalidValue')

    const lock = vault.openLock(ownerOf(vault))
    const key = lock.entry(entry)
    vault.lockEntry(key)
    key.wipe()
    expect(codeOf(() => vault.signIn(entry, request))).toBe('Locked')
    expect(codeOf(() => vault.signIn(entry, { ...REQUEST, openVaultVerifies: true }))).toBe('Locked')
    expect(flags(vault.signIn(entry, request, lock))).toBe(0x0D)
    lock.wipe()
  })

  it('otherwise say that the user was verified only with a lock key', () => {
    const { vault } = Device.create(core)
    const lock = vault.openLock(ownerOf(vault))
    const flags = ({ authenticatorData }: { authenticatorData: Uint8Array }) => authenticatorData[32]
    const { entry, attestation } = vault.createSitePasskey(EDITS, WITH_PRF, USER, lock)
    expect(flags(attestation)).toBe(0x4D)
    const verified = vault.signIn(entry, WITH_PRF, lock)
    expect(flags(verified)).toBe(0x0D)
    expect(isValid(attestation.publicKey, verified)).toBe(true)
    expect(flags(vault.createSitePasskey(EDITS, REQUEST, USER, null).attestation)).toBe(0x49)
    expect(flags(vault.signIn(entry, REQUEST, null))).toBe(0x09)
    const backedUp = { ...REQUEST, backedUp: true }
    expect(flags(vault.createSitePasskey(EDITS, backedUp, USER).attestation)).toBe(0x49)
    expect(flags(vault.signIn(entry, backedUp))).toBe(0x19)
    expect(flags(vault.signIn(entry, backedUp, lock))).toBe(0x1D)

    // The values are the same each time, and what WebAuthn wants.
    expect(verified.prf).toEqual(attestation.prf)
    const [exported] = vault.exportSitePasskeys(ownerOf(vault), [entry])
    if (exported?.type !== 'passkey')
      throw new Error('no passkey')
    const evaluate = (input: string) => new Uint8Array(createHmac('sha256', exported.prfSecret!)
      .update(createHash('sha256').update('WebAuthn PRF\0').update(input).digest())
      .digest())
    expect(verified.prf).toEqual({
      first: evaluate('one'),
      second: evaluate('two'),
    })
    const one = {
      ...REQUEST,
      prf: {
        first: toUtf8('two'),
        second: null,
      },
    }
    expect(vault.signIn(entry, one, lock).prf).toEqual({
      first: evaluate('two'),
      second: null,
    })

    expect(codeOf(() => vault.signIn(entry, WITH_PRF))).toBe('Locked')
    expect(codeOf(() => vault.createSitePasskey(EDITS, WITH_PRF, USER))).toBe('Locked')
    const key = lock.entry(entry)
    vault.lockEntry(key)
    key.wipe()
    expect(codeOf(() => vault.signIn(entry, REQUEST))).toBe('Locked')
    expect(isValid(attestation.publicKey, vault.signIn(entry, REQUEST, lock))).toBe(true)
    lock.wipe()
    expect(codeOf(() => vault.signIn(entry, REQUEST, lock))).toBe('HandleUsed')
    const other = Device.create(core).vault
    const foreign = other.openLock(ownerOf(other))
    expect(codeOf(() => vault.signIn(entry, REQUEST, foreign))).toBe('WrongPlace')
    foreign.wipe()
  })

  it('come from another app, and go to one', () => {
    const { vault } = Device.create(core)
    const id = vault.addEntry('password', [
      ...EDITS,
      imported(),
    ])
    const { authenticatorData, prf } = vault.signIn(id, REQUEST)
    expect(prf).toBeNull()
    expect(new DataView(authenticatorData.buffer).getUint32(33)).toBe(Math.floor(NOW / 1000))
    const later = vault.addEntry('password', [
      imported({
        algorithm: 2,
        privateKey: new Uint8Array(5),
      }),
    ])
    expect(codeOf(() => vault.signIn(later, REQUEST))).toBe('NeedsNewerVersion')
    const code = vault.addEntry('token', [
      {
        type: 'token',
        value: toUtf8('x'),
      },
    ])

    const all = vault.exportSitePasskeys(ownerOf(vault), [
      id,
      later,
      code,
      new Uint8Array(16),
    ])
    expect(all.slice(1)).toEqual([
      { type: 'failed', error: 'NeedsNewerVersion' },
      { type: 'failed', error: 'NotAllowedForType' },
      { type: 'failed', error: 'NotFound' },
    ])
    const [first] = all
    if (first?.type !== 'passkey')
      throw new Error('no passkey')
    expect(first).toMatchObject({
      prfSecret: null,
      countsByTime: true,
      rpId: 'example.com',
      createdMs: 5n,
    })
    // Node reads it, and finds the same number.
    const key = createPrivateKey({
      key: Buffer.from(first.privateKey),
      format: 'der',
      type: 'pkcs8',
    })
    expect(key.export({ format: 'jwk' })).toMatchObject({
      crv: 'P-256',
      d: Buffer.alloc(32, 3).toString('base64url'),
    })
    const publicKey = createPublicKey(key).export({ format: 'der', type: 'spki' })
    expect(isValid(publicKey, vault.signIn(id, REQUEST))).toBe(true)

    const wrong = ownerOf(vault, 'not the right password')
    expect(codeOf(() => vault.exportSitePasskeys(wrong, [id]))).toBe('WrongCredential')
    // Nothing else shows the key.
    expect(vault.reveal(id, 'sitePasskey')).toMatchObject([
      {
        value: '',
        sitePasskey: { rpId: 'example.com' },
      },
    ])
  })

  it('refuse what does not fit, and then change nothing', () => {
    const { vault } = Device.create(core)
    const { entry } = vault.createSitePasskey(EDITS, REQUEST, USER)
    const before = vault.list()
    const errorOf = (changes: object) => {
      const request = {
        ...REQUEST,
        ...changes,
      } as Ceremony
      const code = codeOf(() => vault.signIn(entry, request))
      expect(codeOf(() => vault.createSitePasskey(EDITS, request, USER))).toBe(code)
      return code
    }
    for (const changes of [
      { rpId: 'evil.example' },
      { rpId: 'com' },
      { rpId: 'ample.com' },
      { origin: 'http://login.example.com' },
      { origin: 'https://login.example.com/' },
      { origin: 'https://example.com.evil.example' },
      { origin: 'null' },
      { topOrigin: 'https://"' },
      {
        challenge: new Uint8Array(),
      },
      {
        challenge: new Uint8Array(1025),
      },
      // Mistakes of a client
      { rpId: '\uD800' },
      { challenge: 'text' },
      { topOrigin: undefined },
      { prf: undefined },
      {
        prf: { first: 'text', second: null },
      },
      {
        prf: {
          first: new Uint8Array(1),
          second: undefined,
        },
      },
    ])
      expect(errorOf(changes), JSON.stringify(changes)).toBe('InvalidValue')

    expect(codeOf(() => vault.signIn(entry, { ...REQUEST, rpId: 'login.example.com' }))).toBe('NotFound')
    expect(codeOf(() => vault.signIn(new Uint8Array(16), REQUEST))).toBe('NotFound')
    for (const user of [
      {
        ...USER,
        userHandle: new Uint8Array(),
      },
      {
        ...USER,
        userHandle: new Uint8Array(65),
      },
      { ...USER, userName: '\uD800' },
    ])
      expect(codeOf(() => vault.createSitePasskey(EDITS, REQUEST, user))).toBe('InvalidValue')
    expect(codeOf(() => vault.createSitePasskey(EDITS, REQUEST, {
      ...USER,
      displayName: 'x'.repeat(1025),
    }))).toBe('TooLarge')
    for (const changes of [
      {
        privateKey: new Uint8Array(32),
      },
      {
        privateKey: new Uint8Array(32).fill(0xFF),
      },
      {
        privateKey: new Uint8Array(31),
      },
      {
        prfSecret: new Uint8Array(31),
      },
      { prfSecret: undefined },
      { algorithm: 0 },
      { algorithm: 65_537 },
      { countsByTime: 1 },
      { createdMs: 5 },
    ] as object[]) {
      expect(codeOf(() => vault.addEntry('password', [
        imported(changes),
      ])), Object.keys(changes)[0]).toBe('InvalidValue')
    }
    expect(codeOf(() => vault.edit(entry, [
      imported(),
    ]))).toBe('NotAllowedForType')
    expect(vault.list()).toEqual(before)
    vault.trash(entry)
    expect(codeOf(() => vault.signIn(entry, REQUEST))).toBe('NotFound')
  })
})
