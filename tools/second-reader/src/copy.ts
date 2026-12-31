// merging.md, section 13: copying entries to another vault.

import type { CborMap } from './cbor.ts'
import type { LockInput } from './lock.ts'
import type { Trash } from './merge.ts'
import type { Vault } from './vault.ts'
import { equal, hex } from './bytes.ts'
import { noteTime } from './clock.ts'
import { copyEntry, hasOnlyItsFields } from './compare.ts'
import { putEntry } from './edit.ts'
import { check } from './errors.ts'
import { isHistory, readHistory } from './fields.ts'
import { entryLock, hasSealed, isLockedInCopies, openEntry, sealEntry } from './lock.ts'
import { checkSize, checkTakesEdits, copyOf, entriesOf, erasedOf, included, isInTrash, lookUp, recordOf } from './vault.ts'

export interface Source {
  vaultId: Uint8Array
  shared: CborMap
  needsNewer: boolean
}

export interface CopyInput extends LockInput {
  sourceLockKey?: Uint8Array
  /** `null` for all entries. */
  ids: Uint8Array[] | null
  withTrash: boolean
  /** The id of each copied entry, or `null` to keep the ids. */
  newIds: Uint8Array[] | null
}

export interface CopyResult {
  vault: Vault
  /** Pairs of the id in the source and in the target. */
  copied: [Uint8Array, Uint8Array][]
  left: Uint8Array[]
  /** The ids in the source of those that had a conflict. */
  conflicts: Uint8Array[]
}

export function copyEntries(target: Vault, source: Source, { ids, withTrash, newIds, lockKey, sourceLockKey, nonce }: CopyInput): CopyResult {
  checkTakesEdits(target) // 1
  check(!equal(target.vaultId, source.vaultId), 'InvalidValue') // 2
  const all = entriesOf(source.shared)
  const picked = ids ?? all.filter(([, entry]) => withTrash || !isInTrash(entry)).map(([id]) => id)
  const entries = picked.map((id) => {
    const entry = lookUp(all, id)
    check(entry !== undefined, 'NotFound') // 3
    return { id, entry }
  })
  check(withTrash || !entries.some(({ entry }) => isInTrash(entry)), 'NotAllowedForType') // 4
  check(ids === null || (ids.length > 0 && new Set(ids.map(hex)).size === ids.length), 'InvalidValue') // 5
  const canGo = (entry: CborMap): boolean => !source.needsNewer && hasOnlyItsFields(entry)
  const candidates = entries.filter(({ entry }) => canGo(entry))
  const isTaken = (id: Uint8Array): boolean =>
    lookUp(entriesOf(target.shared), id) !== undefined || lookUp(erasedOf(target.shared), id) !== undefined
  check(newIds !== null || !candidates.some(({ id }) => isTaken(id)), 'InvalidValue')

  const left: Uint8Array[] = []
  const going = entries.flatMap(({ id, entry }) => {
    if (canGo(entry)) {
      const opened = openEntry(entry, source.vaultId, id, sourceLockKey)
      if (!hasSealed(opened)) {
        return [
          { id, entry, opened },
        ]
      }
    }
    left.push(id)
    return []
  })
  check(lockKey !== undefined || !going.some(({ entry }) => isLockedInCopies(entry)), 'Locked')

  const vault = copyOf(target)
  const copied = going.map(({ id, entry, opened }, i): [Uint8Array, Uint8Array] => {
    const newId = newIds?.[i] ?? id
    const locked = isLockedInCopies(entry)
    let copy = copyEntry(vault, opened, { withNulls: false, seesSource: false, locked })
    if (locked)
      copy = sealEntry(copy, entryLock(lockKey!, vault.vaultId, newId), nonce)
    if (isInTrash(entry)) {
      copy.set(4n, [
        (entry.get(4n) as Trash)[0],
        included(copy),
      ])
    }
    putEntry(vault, newId, copy)
    return [id, newId]
  })
  noteTime(vault.notes, vault.clock)
  checkSize(vault) // 7
  return {
    vault,
    copied,
    left,
    conflicts: going.filter(({ entry }) => hasConflict(entry)).map(({ id }) => id),
  }
}

function hasConflict(entry: CborMap): boolean {
  return [
    ...recordOf(entry),
  ].some(([field, value]) => isHistory(field) && readHistory(value).hasConflict)
}
