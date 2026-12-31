// merging.md, sections 4 and 5: merging shared contents and slots.

import type { CborMap, Value } from './cbor.ts'
import type { List, Stamp } from './shapes.ts'
import type { Slot } from './slots.ts'
import { compare, equal } from './bytes.ts'
import { compareStamps, coversList, greaterNumber, joinByKey, joinLists, joinPairs, joinRecords } from './fields.ts'
import { slotKey } from './slots.ts'

export type Records = [id: Uint8Array, record: CborMap][]
export type Entries = [id: Uint8Array, entry: CborMap][]
export type ErasedEntries = [id: Uint8Array, list: List][]
export type Trash = [date: bigint, list: List]

// Section 4: joining the larger parts

export function joinTrash([dateA, listA]: Trash, [dateB, listB]: Trash): Trash {
  return [
    greaterNumber(dateA, dateB),
    joinLists(listA, listB),
  ]
}

export function joinEntries(a: CborMap, b: CborMap): CborMap {
  const joined: CborMap = new Map()
  joined.set(1n, greaterNumber(a.get(1n) as bigint, b.get(1n) as bigint))
  joined.set(2n, joinLists(a.get(2n) as List, b.get(2n) as List))
  joined.set(3n, joinRecords(a.get(3n) as CborMap, b.get(3n) as CborMap, true))
  const [trashA, trashB] = [
    a.get(4n),
    b.get(4n),
  ] as (Trash | undefined)[]
  const trash = trashA && trashB
    ? joinTrash(trashA, trashB)
    : trashA ?? trashB
  if (trash)
    joined.set(4n, trash)
  return joined
}

function isGreaterSlot(a: Slot, b: Slot): boolean {
  const stampOf = (slot: Slot): Stamp => [slot.tick, slot.deviceId]
  return (compareStamps(stampOf(a), stampOf(b)) || compare(a.contents, b.contents)) > 0
}

export function joinSlots(a: Slot[], b: Slot[]): Slot[] {
  return joinByKey(a, b, slotKey, (x, y) => isGreaterSlot(x, y)
    ? x
    : y)
}

// Section 5: merging shared contents

/** Whether whoever erased the entry had seen every edit in it. */
export function isErased(erased: ErasedEntries, [id, entry]: Entries[number]): boolean {
  const list = erased.find(([other]) => equal(other, id))?.[1]
  return list !== undefined && coversList(list, entry.get(2n) as List)
}

export function mergeShared(a: CborMap, b: CborMap): CborMap {
  const both = (key: bigint): [Value | undefined, Value | undefined] => [
    a.get(key),
    b.get(key),
  ]

  // 1
  const merged: CborMap = new Map()
  merged.set(1n, joinRecords(...both(1n) as [CborMap, CborMap]))
  merged.set(2n, joinPairs(...both(2n) as [Records, Records], joinRecords))
  const erased = joinPairs(...both(4n) as [ErasedEntries, ErasedEntries], joinLists)
  merged.set(4n, erased)
  for (const key of new Set(a.keys()).union(b)) {
    const [x = [], y = []] = both(key) as (Records | undefined)[]
    if (key >= 16n)
      merged.set(key, joinPairs(x, y, joinRecords))
  }

  // 2
  const [ours, theirs] = (both(3n) as [Entries, Entries]).map(entries => entries.filter(one => !isErased(erased, one)))
  merged.set(3n, joinPairs(ours!, theirs!, joinEntries))
  return merged
}
