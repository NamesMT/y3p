// merging.md, sections 1 and 3: lists, and joining fields.

import type { CborMap, Value } from './cbor.ts'
import type { List, Stamp } from './shapes.ts'
import { compare, equal, hex } from './bytes.ts'
import { compareValues, encode } from './cbor.ts'

export type Version = [stamp: Stamp, value: Value, seen: List]
export type Item = [key: Value, stamp: Stamp, value: Value]

/** The fields that can be edited, by entry type. */
const FIELDS = new Map([
  [
    1n,
    [1n, 2n, 3n, 4n, 5n, 6n, 10n, 18n, 258n],
  ],
  [
    2n,
    [1n, 2n, 3n, 4n, 5n, 7n, 10n, 18n, 258n],
  ],
  [
    3n,
    [1n, 2n, 3n, 4n, 5n, 8n, 9n],
  ],
])
export const isKnownType = (type: bigint): boolean => FIELDS.has(type)
/** format.md, section 8: the passkey of a website, and what is readable of it. */
export const PASSKEY = 17n
export const PASSKEY_INFO = 257n
/** The recovery codes of a website, and which of them were used. */
export const RECOVERY_CODES = 18n
export const USED_CODES = 258n
/** The histories that this version knows. All are secret fields. */
export const isHistory = (field: bigint): boolean => (field >= 5n && field <= 8n) || field === PASSKEY || field === RECOVERY_CODES
/** format.md, section 8, "Values of secrets": a history with such a number in an entry can hold any value. */
export const isReservedForSecrets = (field: bigint): boolean => field >= 17n && field <= 255n
export const isUnknownSecret = (number: bigint, field: Value): boolean => isReservedForSecrets(number) && !isHistory(number) && (field as Value[])[0] === 1n
export const hasField = (type: bigint, field: bigint): boolean => FIELDS.get(type)?.includes(field) ?? false
/** Includes the lock, and a one-time code and a passkey beside a password. */
export function canHave(type: bigint, field: bigint): boolean {
  return hasField(type, field)
    || (type === 2n && [6n, PASSKEY, PASSKEY_INFO].includes(field))
    || (isKnownType(type) && field === 16n)
}
/** merging.md, section 6: where a version can be picked and the history cleared. */
export const canPick = (type: bigint, field: bigint): boolean => isHistory(field) && (canHave(type, field) || (isKnownType(type) && isReservedForSecrets(field)))

/** An unknown field can be of another kind, and then has no version. */
export function versionsOf(record: CborMap, field: bigint): Version[] {
  const [kind, , versions] = (record.get(field) ?? []) as Value[]
  return kind === 1n
    ? versions as Version[]
    : []
}

/** Everything of both sides, in order of the encoded key. What has the same key on both sides is joined. */
export function joinByKey<T>(a: T[], b: T[], keyOf: (item: T) => Value, joinItems: (x: T, y: T) => T): T[] {
  const all = new Map<string, T>()
  for (const item of a.concat(b)) {
    const key = hex(encode(keyOf(item)))
    const other = all.get(key)
    all.set(key, other
      ? joinItems(other, item)
      : item)
  }
  return Array.from(all.keys()).sort().map(key => all.get(key)!)
}

/** The same for pairs of an id and something else. */
export function joinPairs<T>(a: [Uint8Array, T][], b: [Uint8Array, T][], joinValues: (x: T, y: T) => T): [Uint8Array, T][] {
  return joinByKey(a, b, ([id]) => id, ([id, x], [, y]) => [
    id,
    joinValues(x, y),
  ])
}

export function greaterNumber(a: bigint, b: bigint): bigint {
  return a > b
    ? a
    : b
}

function greaterValue<T extends Value>(a: T, b: T): T {
  return compareValues(a, b) > 0
    ? a
    : b
}

export function compareStamps([tickA, idA]: Stamp, [tickB, idB]: Stamp): number {
  return Number(tickA - tickB) || compare(idA, idB)
}

// Section 1: words

export function covers(list: List, [tick, deviceId]: Stamp): boolean {
  return list.some(([id, seen]) => equal(id, deviceId) && seen >= tick)
}

export function coversList(list: List, other: List): boolean {
  return other.every(([id, tick]) => covers(list, [tick, id]))
}

export const joinLists = (a: List, b: List): List => joinPairs(a, b, greaterNumber)

// Section 3: joining fields

/** A stamp and a value: the greater stamp, then the greater value. */
function isNewer(stamp: Stamp, value: Value, otherStamp: Stamp, otherValue: Value): boolean {
  return (compareStamps(stamp, otherStamp) || compareValues(value, otherValue)) > 0
}

function joinSingles(a: Value[], b: Value[]): Value[] {
  return isNewer(a[1] as Stamp, a[2]!, b[1] as Stamp, b[2]!)
    ? a
    : b
}

function joinHistories(a: Value[], b: Value[], secret: boolean): Value[] {
  const cleared = joinLists(a[1] as List, b[1] as List)
  const versions = joinByKey(a[2] as Version[], b[2] as Version[], ([stamp]) => stamp, (x, y) => {
    if (secret && (x[1] instanceof Uint8Array) !== (y[1] instanceof Uint8Array)) {
      return x[1] instanceof Uint8Array
        ? x
        : y
    }
    return greaterValue(x, y)
  })
  const kept = versions.filter(([stamp]) => !covers(cleared, stamp))
  return [1n, cleared, kept]
}

function joinMarks(a: Value[], b: Value[]): Value[] {
  const value = greaterValue(a[1]!, b[1]!)
  return [2n, value]
}

function joinItems(a: Value[], b: Value[]): Value[] {
  const items = joinByKey(a[1] as Item[], b[1] as Item[], ([key]) => key, (x, y) => isNewer(x[1], x[2], y[1], y[2])
    ? x
    : y)
  return [3n, items]
}

export function joinFields(a: Value, b: Value, secret = false): Value {
  const [x, y] = [a, b] as [Value[], Value[]]
  const [kind, otherKind] = [x[0], y[0]] as [bigint, bigint]
  if (kind !== otherKind) {
    return kind > otherKind
      ? x
      : y
  }
  return [
    joinSingles,
    joinHistories,
    joinMarks,
    joinItems,
  ][Number(kind)]!(x, y, secret)
}

/** Section 4: all field numbers of both sides. */
export function joinRecords(a: CborMap, b: CborMap, entry = false): CborMap {
  const joined = new Map(a)
  for (const [number, field] of b) {
    const other = joined.get(number)
    joined.set(number, other === undefined
      ? field
      : joinFields(other, field, entry && (isHistory(number) || isReservedForSecrets(number))))
  }
  return joined
}

/** The table "Reading a history". */
export function readHistory(field: Value) {
  const versions = (field as Value[])[2] as Version[]
  const isReplaced = (version: Version): boolean =>
    versions.some(other => other !== version && covers(other[2], version[0]))
  const replaced = versions.filter(isReplaced).map(([stamp]) => stamp)
  const open = versions.filter(version => !isReplaced(version))
  const values = open.map(([, value]) => hex(encode(value)))
  const current = versions.at(-1)?.[0] ?? null
  return {
    current,
    replaced,
    open,
    hasConflict: new Set(values).size > 1,
  }
}
