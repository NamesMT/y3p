// lock.md, sections 3 to 7: sealed values and locked entries.

import type { CborMap, Value } from './cbor.ts'
import type { Version } from './fields.ts'
import type { List } from './shapes.ts'
import { isEntryValue } from './body.ts'
import { bigEndian, hex, isZero, join, label, readNumber } from './bytes.ts'
import { compareValues, decode, encode } from './cbor.ts'
import { deriveKey, open, seal } from './crypto.ts'
import { check, VaultError } from './errors.ts'
import { canHave, versionsOf } from './fields.ts'
import { entriesOf, lookUp, recordOf, valueOf } from './vault.ts'

export interface LockInput {
  lockKey?: Uint8Array
  nonce: () => Uint8Array
}

export const SECRETS = [5n, 6n, 7n, 8n]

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
    result = decode(plain.slice(4, end))
  }
  catch (error) {
    if (error instanceof VaultError)
      throw new VaultError('InvalidContents')
    throw error
  }
  check(result !== '' && isEntryValue(field, result), 'InvalidContents')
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

export function secretsOf(entry: CborMap): bigint[] {
  return SECRETS.filter(field => canHave(entry.get(1n) as bigint, field))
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
  return SECRETS.some(field => versionsOf(recordOf(entry), field).some(([, value]) => value instanceof Uint8Array))
}

function mapSecrets(entry: CborMap, change: (field: bigint, version: Version) => Value): CborMap {
  const record = new Map(recordOf(entry))
  for (const field of SECRETS) {
    if (!record.has(field))
      continue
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
  const old = new Set(before && SECRETS.flatMap(field => versionsOf(recordOf(before), field)))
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

export function showVersions(shared: CborMap, id: Uint8Array, field: bigint, key?: Uint8Array): Value[] {
  const entry = lookUp(entriesOf(shared), id)
  check(entry !== undefined, 'NotFound')
  return versionsOf(recordOf(entry), field).toReversed().map(([stamp, value]) => {
    const opened = key
      ? tryOpen(key, field, value)
      : value
    return [
      stamp,
      opened instanceof Uint8Array
        ? null
        : opened,
    ]
  })
}
