// lock.md, sections 3 to 7: sealed values and locked entries.

import type { CborMap, Value } from './cbor.ts'
import type { Item, Version } from './fields.ts'
import type { RecoveryCode } from './recovery-codes.ts'
import type { List } from './shapes.ts'
import { isEntryValue } from './body.ts'
import { bigEndian, hex, isZero, join, label, readNumber } from './bytes.ts'
import { compareValues, decode, encode } from './cbor.ts'
import { deriveKey, open, seal } from './crypto.ts'
import { check, VaultError } from './errors.ts'
import { canHave, isHistory, isReservedForSecrets, isUnknownSecret, PASSKEY, PASSKEY_INFO, RECOVERY_CODES, USED_CODES, versionsOf } from './fields.ts'
import { readHeader, writeFile } from './file.ts'
import { recoveryCodesOrNone } from './recovery-codes.ts'
import { fits, hasShape } from './site-passkey.ts'
import { writeSlots } from './slots.ts'
import { entriesOf, lookUp, readVaultFile, recordOf, valueOf, withPair } from './vault.ts'

export interface LockInput {
  lockKey?: Uint8Array
  nonce: () => Uint8Array
}

/** The secret fields that this version knows. */
export const SECRETS = [
  5n,
  6n,
  7n,
  8n,
  PASSKEY,
  RECOVERY_CODES,
]

/** The deepest nesting inside of a sealed value that can be anything. */
const MAX_DEPTH_INSIDE = 8

function isSecretValue(field: bigint, value: Value): boolean {
  if (value === '')
    return false
  return isReservedForSecrets(field)
    ? !(value instanceof Uint8Array)
    : isEntryValue(field, value)
}

export function entryLock(lockKey: Uint8Array, vaultId: Uint8Array, id: Uint8Array): Uint8Array {
  return deriveKey(lockKey, new Uint8Array(), join(label('lock'), vaultId, id))
}

export function openValue(key: Uint8Array | undefined, field: bigint, value: Value): Value {
  if (!(value instanceof Uint8Array))
    return value
  check(key !== undefined, 'Locked')
  const plain = open(key, value.slice(0, 24), bigEndian(field, 1), value.slice(24))
  check(plain !== undefined, 'Damaged')
  const end = 4 + Number(readNumber(plain.slice(0, 4)))
  check(plain.length === Math.ceil(end / 64) * 64 && isZero(plain.slice(end)), 'InvalidContents')
  let result: Value
  try {
    result = decode(plain.slice(4, end), isReservedForSecrets(field)
      ? MAX_DEPTH_INSIDE
      : undefined)
  }
  catch (error) {
    if (error instanceof VaultError)
      throw new VaultError('InvalidContents')
    throw error
  }
  check(isSecretValue(field, result), 'InvalidContents')
  return result
}

export function sealValue(key: Uint8Array, field: bigint, value: Value, nonce: Uint8Array): Uint8Array {
  const bytes = encode(value)
  const plain = new Uint8Array(Math.ceil((4 + bytes.length) / 64) * 64)
  plain.set(bigEndian(bytes.length, 4))
  plain.set(bytes, 4)
  const sealed = join(nonce, seal(key, nonce, bigEndian(field, 1), plain))
  check(compareValues(openValue(key, field, sealed), value) === 0, 'Damaged')
  return sealed
}

/** The secret fields that are there, in ascending order, also those that the type does not have. */
export function secretFields(entry: CborMap): bigint[] {
  return [
    ...recordOf(entry),
  ].filter(([number, field]) => isHistory(number) || isUnknownSecret(number, field)).map(([number]) => number).sort((a, b) => Number(a - b))
}

/** Those that the type has. Every type has every one from 17 on, also an unknown type. */
export function secretsOf(entry: CborMap): bigint[] {
  return secretFields(entry).filter(field => isReservedForSecrets(field) || canHave(entry.get(1n) as bigint, field))
}

export function isLocked(entry: CborMap): boolean {
  const record = recordOf(entry)
  return valueOf(record.get(16n)) === 1n
    || secretsOf(entry).some(field => versionsOf(record, field).at(-1)?.[1] instanceof Uint8Array)
}

/** Sections 6 and 7: nothing that was sealed is plain in a copy, whether or not the entry counts as locked. */
export function isLockedInCopies(entry: CborMap): boolean {
  return valueOf(recordOf(entry).get(16n)) === 1n || hasSealed(entry)
}

export function hasSealed(entry: CborMap): boolean {
  return secretFields(entry).some(field => versionsOf(recordOf(entry), field).some(([, value]) => value instanceof Uint8Array))
}

function mapSecrets(entry: CborMap, change: (field: bigint, version: Version) => Value): CborMap {
  const record = new Map(recordOf(entry))
  for (const field of secretFields(entry)) {
    const [kind, cleared, versions] = record.get(field) as [bigint, List, Version[]]
    record.set(field, [
      kind,
      cleared,
      versions.map(version => [
        version[0],
        change(field, version),
        version[2],
      ]),
    ])
  }
  return new Map(entry).set(3n, record)
}

/** Only equal values that were plain before this edit share the sealed bytes. */
export function sealEntry(entry: CborMap, key: Uint8Array, nonce: () => Uint8Array, before?: CborMap): CborMap {
  const old = new Set(before && secretFields(before).flatMap(field => versionsOf(recordOf(before), field)))
  const sealed = new Map<string, Uint8Array>()
  return mapSecrets(entry, (field, version) => {
    const value = version[1]
    if (value instanceof Uint8Array || value === '')
      return value
    if (!old.has(version))
      return sealValue(key, field, value, nonce())
    const name = hex(encode([field, value]))
    const bytes = sealed.get(name) ?? sealValue(key, field, value, nonce())
    sealed.set(name, bytes)
    return bytes
  })
}

/** An unreadable version keeps its bytes for comparison. */
function tryOpen(key: Uint8Array | undefined, field: bigint, value: Value): Value {
  try {
    return openValue(key, field, value)
  }
  catch (error) {
    if (error instanceof VaultError && (error.code === 'Damaged' || error.code === 'InvalidContents'))
      return value
    throw error
  }
}

export function openEntry(entry: CborMap, vaultId: Uint8Array, id: Uint8Array, lockKey?: Uint8Array): CborMap {
  if (!hasSealed(entry))
    return entry
  check(lockKey !== undefined, 'Locked')
  const key = entryLock(lockKey, vaultId, id)
  return mapSecrets(entry, (field, [, value]) => tryOpen(key, field, value))
}

/** Each code with whether it was used. `null` for a list that has not its form. */
function withMarks(record: CborMap, codes: Value): Value {
  if (!hasShape(codes, recoveryCodesOrNone))
    return null
  const used = ((record.get(USED_CODES) as Value[] | undefined)?.[1] ?? []) as Item[]
  return ((codes || []) as RecoveryCode[]).map(([id, text]) => [
    id,
    text,
    used.some(([key]) => compareValues(key, id) === 0),
  ])
}

export function showVersions(shared: CborMap, id: Uint8Array, field: bigint, key?: Uint8Array): Value[] {
  const entry = lookUp(entriesOf(shared), id)
  check(entry !== undefined, 'NotFound')
  check(isHistory(field), 'NotAllowedForType') // Section 5: an unknown secret is never shown.
  return versionsOf(recordOf(entry), field).toReversed().map(([stamp, value]) => {
    const opened = key
      ? tryOpen(key, field, value)
      : value
    if (opened instanceof Uint8Array)
      return [stamp, null]
    if (field === RECOVERY_CODES) {
      return [
        stamp,
        withMarks(recordOf(entry), opened),
      ]
    }
    if (field !== PASSKEY)
      return [stamp, opened]
    // Never the private key.
    const info = valueOf(recordOf(entry).get(PASSKEY_INFO))
    return [
      stamp,
      info !== undefined && fits(opened, info)
        ? info
        : null,
    ]
  })
}

/** Section 4, "Earlier copies on this device": the new file, or `undefined` if the copy is left as it is. */
export function sealCopy(file: Uint8Array, vaultId: Uint8Array, vaultKey: Uint8Array, ids: Uint8Array[], lockKey: Uint8Array, random: { nonce: () => Uint8Array, fileSalt: Uint8Array, fileNonce: Uint8Array }): Uint8Array | undefined {
  const { deviceId } = readHeader(file)
  const place = { vaultId, deviceId }
  const copy = readVaultFile(file, vaultKey, place) // 1
  const before = entriesOf(copy.shared)
  let entries = before
  for (const id of ids) { // 2
    const entry = lookUp(entries, id)
    if (entry !== undefined)
      entries = withPair(entries, id, sealEntry(entry, entryLock(lockKey, vaultId, id), random.nonce, entry))
  }
  if (compareValues(entries, before) === 0)
    return undefined
  const shared = new Map(copy.shared).set(3n, entries) // 3
  const written = writeFile({
    ...place,
    sequence: copy.sequence,
    minReader: 1,
    fileSalt: random.fileSalt,
    nonce: random.fileNonce,
    slots: writeSlots(copy.slots),
  }, vaultKey, encode(new Map(shared).set(5n, copy.notes)))
  readVaultFile(written, vaultKey, place)
  return written
}
