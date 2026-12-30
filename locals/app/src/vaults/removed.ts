import type { LastBackupView, RemovedVaultView } from '@local/ui'
import type { Bytes } from '@y3p/core'
import type { Mark } from '../store/compare'
import type { SaveResult, Store } from '../store/save'
import type { Row } from '../store/second'
import { locate } from '../backup/restore'
import { VaultError } from '../vault/protocol'

// "Removed vaults", in the vault worker. All of it works without the keys of the vault.

type ReadMark = () => Promise<Mark | null>
type ReadForgotten = () => Promise<number[]>

export async function removeVault(store: Store, number: number, mark: ReadMark): Promise<SaveResult> {
  return await store.save(number, mark, async found => found?.removedAt === null
    ? {
        row: {
          ...found,
          removedAt: Date.now(),
        },
      }
    : null)
}

/** `inUse`: the same vault is there under another number, for comparing it with this file. Nothing changed. */
export async function putBack(store: Store, number: number, mark: ReadMark, forgotten: ReadForgotten) {
  let inUse: { number: number, file: Bytes } | null = null
  const result = await store.save(number, mark, async (found) => {
    // Under the lock: from this mark on, it is being deleted.
    const gone = await forgotten()
    if (!found || gone.includes(number))
      throw new VaultError('NoVault')
    if (found.removedAt === null)
      return null
    const other = await locate(store, found.vaultId.toHex(), gone)
    if (other && 'removed' in other && !other.removed) {
      inUse = { number: other.number, file: found.file }
      return null
    }
    return {
      row: { ...found, removedAt: null },
    }
  })
  return { result, inUse: inUse as { number: number, file: Bytes } | null }
}

/**
 * The moment from which it is deleted, under the lock: `forget` writes that down, and `Store.erase` follows,
 * if need be at the next start. `Changed` if it is no removed vault, for example put back in another page.
 */
export async function startErasing(store: Store, number: number, mark: ReadMark, forget: () => Promise<void>): Promise<void> {
  await store.save(number, mark, async (found) => {
    if (!found || found.removedAt === null)
      throw new VaultError('Changed')
    await forget()
    return null
  })
}

/** What the row alone tells about the last export: whether it opens without this computer. */
export function lastBackupOf({ exported, kitId, kitSaved }: Pick<Row, 'exported' | 'kitId' | 'kitSaved'>): LastBackupView | null {
  if (!exported)
    return null
  const { at, kitId: kit, entries, mark } = exported
  // Of a kit that was replaced since, only its name is known, unless the user never confirmed any.
  const isSaved = kitSaved === kit || (kitSaved !== null && kitId !== kit)
  return {
    at,
    kit,
    doubt: !entries
      ? 'empty'
      : kit !== null && !isSaved
        ? 'kitNotSaved'
        : mark
          ? null
          : 'notSure',
  }
}

/** Without the names, which the page may know. */
export async function removedVaults(store: Store, forgotten: number[]): Promise<Omit<RemovedVaultView, 'name'>[]> {
  const rows = await Promise.all((await store.numbers())
    .filter(number => !forgotten.includes(number))
    .map(async number => (await store.read(number)).row))
  const known = rows.filter(row => row !== null)
  const used = new Set(known.filter(({ removedAt }) => removedAt === null).map(({ vaultId }) => vaultId.toHex()))
  return known.flatMap(row => row.removedAt === null
    ? []
    : {
        number: row.number,
        removedAt: row.removedAt,
        changedAt: row.savedAt,
        lastBackup: lastBackupOf(row),
        inUse: used.has(row.vaultId.toHex()),
      })
}

/** For the question before it is removed, also of a locked vault. */
export async function datesOf(store: Store, number: number): Promise<{ changedAt: number, lastBackup: LastBackupView | null }> {
  const { row } = await store.read(number)
  if (!row)
    throw new VaultError('NoVault')
  return {
    changedAt: row.savedAt,
    lastBackup: lastBackupOf(row),
  }
}
