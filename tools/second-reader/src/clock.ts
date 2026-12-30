// merging.md, section 2: ticks, dates and the clock.

import type { CborMap, Value } from './cbor.ts'
import type { Entries, ErasedEntries, Records, Trash } from './merge.ts'
import type { List, Stamp } from './shapes.ts'
import type { Slot } from './slots.ts'
import { MAX_TICK } from './bytes.ts'
import { check } from './errors.ts'
import { greaterNumber } from './fields.ts'

const DAY = 86_400_000n
const TICKS_IN_MS = 65_536n
const MAX_CLOCK = 2n ** 47n

export interface Clock {
  /** The clock of the computer, in milliseconds. */
  now: bigint
  looksWrong: boolean
  /** As it was at the last check of the clock, if it was known then. */
  storageTime?: bigint
}

/** One of another device's files: key 2 of the notes. */
export type KnownFile = [deviceId: Uint8Array, sequence: bigint, short: Uint8Array, latestDate: bigint, uploads: Upload[]]
export type Upload = [sequence: bigint, short: Uint8Array, lastTick: bigint]

export const knownFiles = (notes: CborMap): KnownFile[] => notes.get(2n) as KnownFile[]
export const lastTick = (notes: CborMap): bigint => notes.get(3n) as bigint

const greatest = (numbers: bigint[]): bigint => numbers.reduce(greaterNumber, 0n)

const latestDates = (notes: CborMap): bigint[] => knownFiles(notes).map(([, , , date]) => date)

/** The next tick, which `notes` then has. */
export function nextTick(notes: CborMap, clock: Clock): bigint {
  let tick = lastTick(notes) + 1n
  if (!clock.looksWrong) {
    check(clock.now < MAX_CLOCK, 'ClockExhausted')
    tick = greaterNumber(clock.now * TICKS_IN_MS, tick)
  }
  check(tick <= MAX_TICK, 'ClockExhausted')
  notes.set(3n, tick)
  return tick
}

const ticksOfList = (list: List): bigint[] => list.map(([, tick]) => tick)

function ticksOfField(field: Value): bigint[] {
  const [kind, second, third] = field as [bigint, Value, Value[][]]
  if (kind === 0n)
    return [(second as Stamp)[0]]
  if (kind === 1n) {
    return ticksOfList(second as List).concat(third.flatMap(([stamp, , seen]) => [
      (stamp as Stamp)[0],
      ...ticksOfList(seen as List),
    ]))
  }
  if (kind === 3n)
    return (second as Value[][]).map(([, stamp]) => (stamp as Stamp)[0])
  return []
}

function ticksOfRecord(record: CborMap): bigint[] {
  return [
    ...record.values(),
  ].flatMap(ticksOfField)
}

function ticksOfEntry(entry: CborMap): bigint[] {
  const trash = entry.get(4n) as Trash | undefined
  return [
    ...ticksOfList(entry.get(2n) as List),
    ...ticksOfRecord(entry.get(3n) as CborMap),
    ...ticksOfList(trash?.[1] ?? []),
  ]
}

/** The greatest tick in shared contents. */
export function greatestTick(shared: CborMap): bigint {
  return greatest([...shared].flatMap(([key, part]) => {
    if (key === 1n)
      return ticksOfRecord(part as CborMap)
    if (key === 3n)
      return (part as Entries).flatMap(([, entry]) => ticksOfEntry(entry))
    if (key === 4n)
      return (part as ErasedEntries).flatMap(([, list]) => ticksOfList(list))
    return (part as Records).flatMap(([, record]) => ticksOfRecord(record))
  }))
}

/** Raising the clock, after a file was opened or merged. */
export function raiseClock(notes: CborMap, fileNotes: CborMap, shared: CborMap, slots: Slot[]): void {
  notes.set(3n, greatest([
    lastTick(notes),
    lastTick(fileNotes),
    greatestTick(shared),
    ...slots.map(slot => slot.tick),
  ]))
}

/** For a vault that was opened, changed or sealed. */
export function noteTime(notes: CborMap, clock: Clock): void {
  if (!clock.looksWrong)
    notes.set(4n, greaterNumber(notes.get(4n) as bigint, clock.now))
}

export function trashDate(notes: CborMap, clock: Clock): bigint {
  return greatest([
    clock.now,
    notes.get(4n) as bigint,
    ...latestDates(notes),
    clock.storageTime ?? 0n,
  ])
}

export interface ClockCheck {
  now: bigint
  storageTime?: bigint
  /** The last check that found the clock right, and how long ago that really is. */
  lastRight?: { clock: bigint, passed: bigint }
}

const isFar = (a: bigint, b: bigint): boolean => a - b > DAY || b - a > DAY

export function looksWrong({ now, storageTime, lastRight }: ClockCheck, notes: CborMap): boolean {
  if (storageTime !== undefined && isFar(now, storageTime)) // 1
    return true
  if (lastRight !== undefined && isFar(now, lastRight.clock + lastRight.passed)) // 2
    return true
  const dates = latestDates(notes).filter(date => storageTime === undefined || date <= storageTime + DAY) // 3
  return greatest(dates) > now + DAY
}

export function checkClock(input: ClockCheck, notes: CborMap): Clock {
  return {
    now: input.now,
    looksWrong: looksWrong(input, notes),
    storageTime: input.storageTime,
  }
}
