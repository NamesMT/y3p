import type { Instance } from './instance'
import type { EntryLock, Locks } from './lock'
import type { Ceremony, ClockReport, Credential, Edit, EntryPick, NewEntry, Saved, Storage, StoredFile } from './types'
import * as raw from '../pkg/core.js'
import { Y3pError } from './error'
import { Handle, use } from './handle'
import { toUtf8 } from './text'

// These check everything that TypeScript cannot, before it reaches the core: WebAssembly takes
// other numbers and text without a word, and changes them.

export function bytes(value: Uint8Array): Uint8Array {
  // Also one from another window.
  if (Object.prototype.toString.call(value) !== '[object Uint8Array]')
    throw new Y3pError('InvalidValue')
  return value
}

function integer(value: number, max: number): number {
  if (!Number.isInteger(value) || value < 0 || value > max)
    throw new Y3pError('InvalidValue')
  return value
}

export function boolean(value: boolean): boolean {
  if (typeof value !== 'boolean')
    throw new Y3pError('InvalidValue')
  return value
}

export function uint64(value: bigint): bigint {
  if (typeof value !== 'bigint' || BigInt.asUintN(64, value) !== value)
    throw new Y3pError('InvalidValue')
  return value
}

export function optional<T, U>(value: T | null | undefined, convert: (value: T) => U): U | undefined {
  return value === null || value === undefined
    ? undefined
    : convert(value)
}

/** For a value where `null` means something, so that a missing one is not taken for it. */
export function nullable<T, U>(value: T | null, convert: (value: T) => U): U | undefined {
  if (value === undefined)
    throw new Y3pError('InvalidValue')
  return value === null
    ? undefined
    : convert(value)
}

/**
 * The file of one device in storage. Only `null` says that there is none: `undefined` can also be a
 * file that was not downloaded.
 */
export function storedFile(value: Uint8Array | null): Uint8Array | undefined {
  return nullable(value, bytes)
}

function joinIds(ids: readonly Uint8Array[], length: number): Uint8Array {
  if (!Array.isArray(ids))
    throw new Y3pError('InvalidValue')
  const joined = new Uint8Array(ids.length * length)
  ids.forEach((id, index) => {
    if (bytes(id).length !== length)
      throw new Y3pError('InvalidValue')
    joined.set(id, index * length)
  })
  return joined
}

export const deviceIds = (ids: readonly Uint8Array[]): Uint8Array => joinIds(ids, 8)

export const entryIds = (ids: readonly Uint8Array[]): Uint8Array => joinIds(ids, 16)

// These make objects of the core. A call takes them by value, which frees them. So a function
// makes them last, and the ones that hold large files after all others.

/** Makes an object of the core and fills it. If that fails, nothing of it stays in memory. */
function filled<T extends { free: () => void }>(
  instance: Instance,
  make: () => T,
  fill: (made: T) => void,
): T {
  const made = instance.call(make)
  try {
    fill(made)
  }
  catch (error) {
    instance.free(made)
    throw error
  }
  return made
}

export function rawClock(instance: Instance, { storageMs, jumpedMs }: ClockReport): raw.Clock {
  const storage = optional(storageMs, uint64)
  const jumped = uint64(jumpedMs)
  return instance.call(() => new raw.Clock(storage, jumped))
}

export function rawSaved(instance: Instance, { file, state }: Saved): raw.Saved {
  bytes(file)
  bytes(state.file)
  const removed = boolean(state.removed)
  const last = optional(state.lastFinished, ({ contentDigest, atMs, repeats }) => ({
    contentDigest: bytes(contentDigest),
    atMs: uint64(atMs),
    repeats: integer(repeats, 0xFFFF_FFFF),
  }))
  return filled(instance, () => new raw.Saved(file, state.file, state.mark, removed), (saved) => {
    if (last)
      instance.call(() => saved.lastFinished(last.contentDigest, last.atMs, last.repeats))
  })
}

export function rawFiles(instance: Instance, files: readonly StoredFile[]): raw.Files {
  files.forEach((file) => {
    bytes(file.device)
    bytes(file.bytes)
  })
  return filled(instance, () => new raw.Files(), (all) => {
    files.forEach(file => instance.call(() => all.add(file.device, file.bytes)))
  })
}

/** Wipes its own copy of the login afterwards, whatever happens. */
export function rawStorage(instance: Instance, storage: Storage): raw.Storage {
  switch (storage.type) {
    case 'server': {
      const address = toUtf8(storage.address)
      const deviceCode = toUtf8(storage.deviceCode)
      try {
        return instance.call(() => raw.Storage.server(address, deviceCode))
      }
      finally {
        deviceCode.fill(0)
      }
    }
    case 's3': {
      // Before the secret: what fails after that and before `try` would leave the copy behind.
      const pathStyle = boolean(storage.pathStyle)
      const address = toUtf8(storage.address)
      const region = toUtf8(storage.region)
      const bucket = toUtf8(storage.bucket)
      const folder = toUtf8(storage.folder)
      const keyId = toUtf8(storage.keyId)
      const secret = toUtf8(storage.secret)
      try {
        return instance.call(() => raw.Storage.s3(address, region, bucket, folder, keyId, secret, pathStyle))
      }
      finally {
        secret.fill(0)
      }
    }
    case 'googleDrive': {
      // None of it is a login.
      const accountId = toUtf8(storage.accountId)
      const accountName = toUtf8(storage.accountName)
      const folderId = toUtf8(storage.folderId)
      return instance.call(() => raw.Storage.googleDrive(accountId, accountName, folderId))
    }
    case 'oneDrive': {
      const accountId = toUtf8(storage.accountId)
      const accountName = toUtf8(storage.accountName)
      return instance.call(() => raw.Storage.oneDrive(accountId, accountName))
    }
    default:
      throw new Y3pError('InvalidValue')
  }
}

export function rawEntryLocks(instance: Instance, keys: readonly EntryLock[]): raw.EntryLocks {
  const entries = keys.map(use)
  return filled(instance, () => new raw.EntryLocks(), (all) => {
    entries.forEach(key => instance.call(() => all.add(key)))
  })
}

/** Lets go of the keys afterwards, whatever happens. The client wipes them. */
export function withLocks<T>(instance: Instance, locks: Locks, run: (locks: raw.Locks) => T): T {
  const here = optional(locks.here, use)
  const there = optional(locks.there, use)
  const made = instance.call(() => new raw.Locks())
  try {
    if (here)
      instance.call(() => made.here(here))
    if (there)
      instance.call(() => made.there(there))
    return run(made)
  }
  finally {
    instance.free(made)
  }
}

/** Wipes the inputs for `prf` in the memory of the core afterwards, whatever happens. */
export function withCeremony<T>(instance: Instance, ceremony: Ceremony, run: (ceremony: raw.Ceremony) => T): T {
  const rpId = toUtf8(ceremony.rpId)
  const challenge = bytes(ceremony.challenge)
  const origin = toUtf8(ceremony.origin)
  const topOrigin = nullable(ceremony.topOrigin, toUtf8)
  const prf = nullable(ceremony.prf, ({ first, second }) => ({
    first: bytes(first),
    second: nullable(second, bytes),
  }))
  const openVaultVerifies = boolean(ceremony.openVaultVerifies ?? false)
  const backedUp = boolean(ceremony.backedUp ?? false)
  const relatedOrigin = boolean(ceremony.relatedOrigin ?? false)
  const made = instance.call(() => new raw.Ceremony(rpId, challenge, origin, topOrigin, openVaultVerifies, backedUp, relatedOrigin))
  try {
    if (prf)
      instance.call(() => made.prf(prf.first, prf.second))
    return run(made)
  }
  finally {
    instance.free(made)
  }
}

/** Wipes the credential in the memory of the core afterwards, whatever happens. */
export function withCredential<T>(
  instance: Instance,
  credential: Credential,
  run: (credential: raw.Credential) => T,
): T {
  const made = rawCredential(instance, credential)
  try {
    return run(made)
  }
  finally {
    instance.free(made)
  }
}

function rawCredential(instance: Instance, credential: Credential): raw.Credential {
  switch (credential.type) {
    case 'password': {
      const { secretKey } = credential
      const password = bytes(credential.password)
      if (secretKey instanceof Handle) {
        const pairing = use(secretKey)
        return instance.call(() => raw.Credential.paired(password, pairing))
      }
      bytes(secretKey)
      return instance.call(() => raw.Credential.password(password, secretKey))
    }
    case 'kit': {
      const code = bytes(credential.code)
      const password = optional(credential.password, bytes)
      return instance.call(() => raw.Credential.kit(code, password))
    }
    case 'sessionKey': {
      const key = bytes(credential.key)
      return instance.call(() => raw.Credential.key(key))
    }
    default:
      throw new Y3pError('InvalidValue')
  }
}

export function rawPicks(instance: Instance, picks: readonly EntryPick[]): raw.Picks {
  return filled(instance, () => new raw.Picks(), (made) => {
    picks.forEach(({ id, fields }) => {
      bytes(id)
      instance.call(() => made.entry(id, fields === null))
      fields?.forEach((field) => {
        const add = pickAdder(field)
        instance.call(() => add(made))
      })
    })
  })
}

function pickAdder({ field, version }: NonNullable<EntryPick['fields']>[number]): (picks: raw.Picks) => void {
  if (field.type === 'secret') {
    if (version === null)
      throw new Y3pError('InvalidValue')
    const tick = uint64(version.tick)
    const device = bytes(version.device)
    return picks => picks.secret(field.field, tick, device)
  }
  if (version !== null)
    throw new Y3pError('InvalidValue')
  if (field.type === 'website') {
    const address = toUtf8(field.address)
    return picks => picks.website(address)
  }
  return picks => picks.single(field.type)
}

export function rawEdits(instance: Instance, edits: readonly Edit[]): raw.Edits {
  return filled(instance, () => new raw.Edits(), (made) => {
    edits.forEach((edit) => {
      const add = editAdder(edit)
      instance.call(() => add(made))
    })
  })
}

export function rawNewEntries(instance: Instance, entries: readonly NewEntry[]): raw.NewEntries {
  return filled(instance, () => new raw.NewEntries(), (made) => {
    entries.forEach(({ kind, edits }) => {
      const all = rawEdits(instance, edits)
      instance.call(() => made.add(kind, all))
    })
  })
}

function editAdder(edit: Edit): (edits: raw.Edits) => void {
  switch (edit.type) {
    case 'name': {
      const value = toUtf8(edit.value)
      return edits => edits.name(value)
    }
    case 'account': {
      const value = nullable(edit.value, toUtf8)
      return edits => edits.account(value)
    }
    case 'icon': {
      const value = nullable(edit.value, toUtf8)
      return edits => edits.icon(value)
    }
    case 'iconHue': {
      const value = nullable(edit.value, hue => integer(hue, 0xFFFF))
      return edits => edits.iconHue(value)
    }
    case 'notes': {
      const value = bytes(edit.value)
      return edits => edits.notes(value)
    }
    case 'otp': {
      const { algorithm } = edit
      const secret = bytes(edit.secret)
      const digits = integer(edit.digits, 0xFF)
      const period = integer(edit.period, 0xFFFF)
      return edits => edits.otp(secret, algorithm, digits, period)
    }
    case 'password': {
      const value = bytes(edit.value)
      return edits => edits.password(value)
    }
    case 'token': {
      const value = bytes(edit.value)
      return edits => edits.token(value)
    }
    case 'tokenExpiry': {
      const value = nullable(edit.value, uint64)
      return edits => edits.tokenExpiry(value)
    }
    case 'addWebsite': {
      const address = toUtf8(edit.address)
      const subdomains = boolean(edit.subdomains)
      return edits => edits.addWebsite(address, subdomains)
    }
    case 'removeWebsite': {
      const address = toUtf8(edit.address)
      return edits => edits.removeWebsite(address)
    }
    case 'sitePasskey': {
      const credentialId = bytes(edit.credentialId)
      const algorithm = integer(edit.algorithm, 0xFFFF)
      const privateKey = bytes(edit.privateKey)
      const prfSecret = nullable(edit.prfSecret, bytes)
      const countsByTime = boolean(edit.countsByTime)
      const rpId = toUtf8(edit.rpId)
      const userHandle = bytes(edit.userHandle)
      const userName = toUtf8(edit.userName)
      const displayName = toUtf8(edit.displayName)
      const createdMs = uint64(edit.createdMs)
      return edits => edits.sitePasskey(credentialId, algorithm, privateKey, prfSecret, countsByTime, rpId, userHandle, userName, displayName, createdMs)
    }
    case 'siteRecoveryCodes': {
      const codes = edit.codes.map(({ id, text, used }) => [
        bytes(id),
        bytes(text),
        boolean(used),
      ] as const)
      return (edits) => {
        edits.siteRecoveryCodes()
        codes.forEach(code => edits.siteRecoveryCode(...code))
      }
    }
    case 'siteRecoveryCodeUsed': {
      const id = bytes(edit.id)
      return edits => edits.siteRecoveryCodeUsed(id)
    }
    default:
      throw new Y3pError('InvalidValue')
  }
}
