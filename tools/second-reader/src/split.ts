// merging.md, section 7, "Copied devices": step 1 of split(common).

import type { CborMap, Value } from './cbor.ts'
import type { Item, Version } from './fields.ts'
import type { Entries, ErasedEntries, Records, Trash } from './merge.ts'
import type { List, Stamp } from './shapes.ts'
import { equal } from './bytes.ts'
import { compareStamps, joinLists } from './fields.ts'

function mapValues<T, K, V, W>(pairs: Iterable<[K, V]>, change: (value: V) => W, collect: (pairs: [K, W][]) => T): T {
  return collect(Array.from(pairs, ([key, value]) => [
    key,
    change(value),
  ]))
}

export function splitShared(shared: CborMap, oldId: Uint8Array, newId: Uint8Array, common: bigint): CborMap {
  const isAfter = (id: Uint8Array, tick: bigint): boolean => equal(id, oldId) && tick > common

  function splitStamp([tick, id]: Stamp): Stamp {
    return [
      tick,
      isAfter(id, tick)
        ? newId
        : id,
    ]
  }

  function splitList(list: List): List {
    const tick = list.find(([id]) => equal(id, oldId))?.[1] ?? 0n
    if (tick <= common)
      return list
    const others = list.filter(([id]) => !equal(id, oldId))
    const before: List = common > 0n
      ? [
          [oldId, common],
        ]
      : []
    return joinLists(joinLists(others, before), [
      [newId, tick],
    ])
  }

  function splitField(field: Value): Value {
    const [kind, second, third] = field as [bigint, Value, Value]
    if (kind === 0n) {
      return [
        kind,
        splitStamp(second as Stamp),
        third,
      ]
    }
    if (kind === 1n) {
      const versions = (third as Version[]).map(([stamp, value, seen]): Version => [
        splitStamp(stamp),
        value,
        splitList(seen),
      ])
      versions.sort(([a], [b]) => compareStamps(a, b))
      return [
        kind,
        splitList(second as List),
        versions,
      ]
    }
    if (kind === 3n) {
      const items = (second as Item[]).map(([key, stamp, value]): Item => [
        key,
        splitStamp(stamp),
        value,
      ])
      return [kind, items]
    }
    return field
  }

  const splitRecord = (record: CborMap): CborMap => mapValues(record, splitField, pairs => new Map(pairs))

  function splitEntry(entry: CborMap): CborMap {
    const result = new Map(entry)
    result.set(2n, splitList(entry.get(2n) as List))
    result.set(3n, splitRecord(entry.get(3n) as CborMap))
    if (entry.has(4n)) {
      const [date, list] = entry.get(4n) as Trash
      result.set(4n, [
        date,
        splitList(list),
      ])
    }
    return result
  }

  const result: CborMap = new Map()
  for (const [key, part] of shared) {
    if (key === 1n)
      result.set(key, splitRecord(part as CborMap))
    else if (key === 3n)
      result.set(key, mapValues(part as Entries, splitEntry, pairs => pairs))
    else if (key === 4n)
      result.set(key, mapValues(part as ErasedEntries, splitList, pairs => pairs))
    else
      result.set(key, mapValues(part as Records, splitRecord, pairs => pairs))
  }
  return result
}
