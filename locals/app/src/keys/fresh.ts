import type { StorageType } from '@local/ui'
import type { Saving } from '../vault/operations'

// After a theft: what is still to do for a vault with new keys. Its list is only on this device, beside the vault.

/** Ticks entries, or takes that back. Not in the file of the vault: other devices don't get it. */
export function tickFresh({ found, changes }: Pick<Saving, 'found' | 'changes'>, ids: string[], isDone: boolean): void {
  const { fresh } = found
  if (!fresh)
    return
  const done = new Set(fresh.done)
  for (const id of ids) {
    if (isDone && fresh.ids.includes(id))
      done.add(id)
    else
      done.delete(id)
  }
  changes.row = {
    ...changes.row,
    fresh: {
      ...fresh,
      done: [...done],
    },
  }
}

/** Where the old vault is synced now, for as long as it is locked */
export function noteOldStorage({ found, changes }: Pick<Saving, 'found' | 'changes'>, type: StorageType | null): void {
  if (!found.fresh || found.fresh.storage === type)
    return
  changes.row = {
    ...changes.row,
    fresh: {
      ...found.fresh,
      storage: type,
    },
  }
}

/** The user wants no more of it. */
export function endFresh({ changes }: Pick<Saving, 'changes'>): void {
  changes.row = {
    ...changes.row,
    fresh: undefined,
  }
}
