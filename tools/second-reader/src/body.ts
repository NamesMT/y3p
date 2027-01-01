// format.md, sections 8 and 9: contents and the content digest.

import type { CborMap, Value } from './cbor.ts'
import type { Entries, ErasedEntries } from './merge.ts'
import type { List, Shape, Stamp } from './shapes.ts'
import { equal, isZero, join, label, MAX_NUMBER } from './bytes.ts'
import { decode, encode } from './cbor.ts'
import { sha256 } from './crypto.ts'
import { check } from './errors.ts'
import { covers, isReservedForSecrets, isUnknownSecret } from './fields.ts'
import { SYMBOLS } from './kit.ts'
import { isErased } from './merge.ts'
import { recoveryCodesOrNone } from './recovery-codes.ts'
import { anything, asArray, asMap, bytes, date, deviceId, list, must, number, numbered, orNull, sequence, sorted, stamp, text, tick, tuple } from './shapes.ts'
import { hasShape, passkeyInfo, passkeySecret } from './site-passkey.ts'

// Known fields

const SINGLE = 0n
const HISTORY = 1n
const MARK = 2n
const ITEMS = 3n

interface KnownField {
  kind: bigint
  value: Shape
  /** For items. */
  key?: Shape
}

const single = (value: Shape): KnownField => ({ kind: SINGLE, value })
const history = (value: Shape): KnownField => ({ kind: HISTORY, value })
const mark = (value: Shape): KnownField => ({ kind: MARK, value })
/** `null`: the item was removed. */
function items(key: Shape, value: Shape): KnownField {
  return {
    kind: ITEMS,
    key,
    value: orNull(value),
  }
}

const orZero = (shape: Shape): Shape => value => value === 0n || shape(value)

const kitId: Shape = value =>
  must(typeof value === 'string' && value.length === 4 && [...value].every(symbol => SYMBOLS.includes(symbol)))

const SETTINGS = numbered({
  1: single(text),
  3: items(bytes(32), tuple(kitId, number(1n, 2n), date)),
})

const removed: Shape = (value) => {
  tuple(orZero(sequence), bytes(8), date)(value)
  const [sequenceValue, shortFingerprint] = value as [bigint, Uint8Array]
  must(sequenceValue !== 0n || isZero(shortFingerprint))
}

const DEVICE = numbered({
  1: single(text),
  2: single(date),
  3: single(number(0n, 65_535n)),
  4: mark(removed),
})

const secret: Shape = value =>
  must(value instanceof Uint8Array && value.length >= 1 && value.length <= 128)

const ENTRY_RECORD = numbered({
  1: single(orNull(text)),
  2: single(orNull(text)),
  3: single(orNull(text)),
  4: single(orNull(number(0n, 359n))),
  5: history(text),
  6: history(tuple(secret, number(1n, 3n), number(6n, 8n), number(1n, 300n))),
  7: history(text),
  8: history(text),
  9: single(orNull(number(0n, MAX_NUMBER))),
  10: items(text, number(0n, 1n)),
  16: single(number(0n, 1n)),
  17: history(passkeySecret),
  18: history(recoveryCodesOrNone),
  257: single(passkeyInfo),
  // Nobody removes a mark, so `null` is refused.
  258: {
    kind: ITEMS,
    key: bytes(16),
    value: number(1n, 1n),
  },
})

/** Whether an entry may hold this plain value in a field. For an item, `null` means removed. */
export function isEntryValue(field: bigint, value: Value): boolean {
  return hasShape(value, ENTRY_RECORD.get(field)!.value)
}

const NO_KNOWN_FIELDS = numbered<KnownField>({})

// Fields and records

const firstOf = ([first]: Value[]): Value => first!

function checkHistory(field: Value[], value: Shape): void {
  tuple(anything, list, sorted(tuple(stamp, value, list), firstOf))(field)
  const [, cleared, versions] = field as [bigint, List, [Stamp, Value, List][]]
  must(versions.every(([stamp]) => !covers(cleared, stamp)))
}

function checkField(field: Value[], known: KnownField | undefined, isSecret: boolean, canBeAnything: boolean): void {
  const kind = field[0]
  const { value, key = anything } = known ?? { value: anything }
  must(known === undefined || kind === known.kind)
  if (kind === SINGLE) {
    tuple(anything, stamp, value)(field)
  }
  else if (kind === HISTORY) {
    checkHistory(field, (item) => {
      if (isSecret && item instanceof Uint8Array)
        must(item.length >= 104 && (item.length - 40) % 64 === 0)
      else if (!canBeAnything)
        value(item)
    })
  }
  else if (kind === MARK) {
    tuple(anything, value)(field)
  }
  else if (kind === ITEMS) {
    tuple(anything, sorted(tuple(key, stamp, value), firstOf))(field)
  }
  else {
    must(false)
  }
}

/** Checks a record. For a newer file, fields of an unknown kind are left out. */
function checkRecord(value: Value | undefined, known: Map<bigint, KnownField>, isNewer: boolean): CborMap {
  const record = asMap(value)
  for (const [number, value] of record) {
    const field = asArray(value)
    if (isNewer && typeof field[0] === 'bigint' && field[0] > ITEMS)
      record.delete(number)
    else
      checkField(field, known.get(number), known === ENTRY_RECORD && (known.has(number) || isUnknownSecret(number, field)), isReservedForSecrets(number))
  }
  return record
}

/** The stamps of singles, versions and items in a record that was checked. */
function stampsOf(record: CborMap): Stamp[] {
  return Array.from(record.values()).flatMap((field) => {
    const [kind, second, third] = field as [bigint, Value, Value[][]]
    if (kind === SINGLE)
      return [second as Stamp]
    if (kind === HISTORY)
      return third.map(version => version[0] as Stamp)
    if (kind === ITEMS)
      return (second as Value[][]).map(item => item[1] as Stamp)
    return []
  })
}

function checkCollection(value: Value | undefined, id: Shape, known: Map<bigint, KnownField>, isNewer: boolean): void {
  sorted(tuple(id, record => checkRecord(record, known, isNewer)), firstOf)(value!)
}

function checkEntry(value: Value, isNewer: boolean): void {
  const entry = asMap(value)
  number(0n, MAX_NUMBER)(entry.get(1n)!)
  list(entry.get(2n)!)
  const record = checkRecord(entry.get(3n), ENTRY_RECORD, isNewer)
  must(stampsOf(record).every(stamp => covers(entry.get(2n) as List, stamp)))
  if (entry.has(4n))
    tuple(date, list)(entry.get(4n)!)
}

// Notes

const shortFingerprint = bytes(8)
const lastTick = orZero(tick)
const uploads = (most: number): Shape => sorted(tuple(sequence, shortFingerprint, lastTick), firstOf, most)

const knownFile = tuple(deviceId, orZero(sequence), shortFingerprint, date, uploads(20))

const NOTES = numbered({
  1: uploads(1000),
  2: sorted(knownFile, ([id, , short]) => [id, short]),
  3: lastTick,
  4: date,
  6: tuple(number(1n, 2n), date),
  7: tuple(sequence, bytes(32)),
})

function checkNotes(notes: CborMap, ownId: Uint8Array): void {
  for (const [key, shape] of NOTES) {
    if (notes.has(key))
      shape(notes.get(key)!)
  }
  const otherIds = (notes.get(2n) as Value[][]).map(firstOf)
  must(otherIds.every(id => !equal(id as Uint8Array, ownId)))
}

// The body

function hasKeys(map: CborMap, ...keys: bigint[]): boolean {
  return keys.every(key => map.has(key))
}

/** Refuses keys from `first` to `last`, or leaves them out for a newer file. */
function checkReserved(map: CborMap, first: bigint, last: bigint, isNewer: boolean): void {
  for (const key of map.keys()) {
    if (key >= first && key <= last) {
      check(isNewer, 'NeedsNewerVersion')
      map.delete(key)
    }
  }
}

/** The body in the CBOR of a genuine file, after all checks. */
export function readBody(cbor: Uint8Array, minReader: number, ownId: Uint8Array): CborMap {
  const isNewer = minReader > 1
  const body = asMap(decode(cbor)) // 1, 2
  must(hasKeys(body, 1n, 2n, 3n, 4n, 5n) && !body.has(0n))
  checkReserved(body, 6n, 15n, isNewer) // 3
  const notes = asMap(body.get(5n)) // 4
  must(hasKeys(notes, 1n, 2n, 3n, 4n) && !notes.has(0n) && !notes.has(5n))
  checkReserved(notes, 8n, 15n, isNewer) // 5
  const entries = asArray(body.get(3n)) // 6
  entries.forEach(tuple(bytes(16), entry => must(!asMap(entry).has(0n))))
  for (const entry of entries) // 7
    checkReserved((entry as Value[])[1] as CborMap, 5n, MAX_NUMBER, isNewer)

  checkRecord(body.get(1n), SETTINGS, isNewer) // 8
  checkCollection(body.get(2n), deviceId, DEVICE, isNewer)
  sorted(tuple(bytes(16), entry => checkEntry(entry, isNewer)), firstOf)(entries)
  sorted(tuple(bytes(16), list), firstOf)(body.get(4n)!)
  must(!(entries as Entries).some(entry => isErased(body.get(4n) as ErasedEntries, entry)))
  checkNotes(notes, ownId)
  for (const [key, collection] of body) {
    if (key >= 16n)
      checkCollection(collection, bytes(), NO_KNOWN_FIELDS, isNewer)
  }
  return body
}

/** The shared contents: everything except the notes. */
export function sharedOf(body: CborMap): CborMap {
  return new Map([...body].filter(([key]) => key !== 5n))
}

export function contentDigest(body: CborMap, slots: Uint8Array): Uint8Array {
  return sha256(join(label('digest'), encode(sharedOf(body)), slots))
}
