import type { Bytes, EntrySummary, Vault } from '@y3p/core'
import type { Draft } from '../store/database'
import type { Saving } from '../vault/operations'
import { copyId } from '../store/second'
import { lockDraft, plainEntryOf } from '../vault/forms'
import { isLocked, keyOf, neededKey } from '../vault/locks'
import { codeOf } from '../vault/protocol'

// See `edits` in `vault/operations.ts`, and `spec/lock.md`, section 4: putting the extra lock on an entry, also in what
// this device keeps beside the vault.

export interface Unsealed {
  /** Earlier copies on this device that still have a secret without the extra lock. They stay. */
  unsealedCopies: number
  /** Those that the user can have deleted, for `deleteCopies`: not one that an old password or kit still needs. */
  copies: string[]
}

/** The copies that still open the vault with an old password or kit */
function neededCopies({ found: { oldAccess } }: Pick<Saving, 'found'>): (string | undefined)[] {
  return [oldAccess?.password, oldAccess?.kit]
}

/** Seals these entries in the earlier copies and in the drafts. After the change of the vault, with their keys. */
async function sealKept(saving: Saving, ids: string[]): Promise<Unsealed> {
  const { vault, found, store, changes } = saving
  const keys = ids.map(id => neededKey(vault, id))
  const unsealed: string[] = []
  /** `null` if there was nothing to do, or if it failed: then the file stays as it is. */
  function seal(id: string, file: Bytes | null): Bytes | null {
    let sealed: Bytes | null = null
    let hasFailed = !file
    for (const key of file
      ? keys
      : []) {
      try {
        sealed = vault.sealCopy(key, sealed ?? file!) ?? sealed
      }
      catch (error) {
        if (['CoreStopped', 'OutOfMemory'].includes(codeOf(error)))
          throw error
        hasFailed = true
      }
    }
    if (hasFailed)
      unsealed.push(id)
    return sealed
  }
  changes.copies = (await store.copies(found.number)).flatMap(({ id, file }) => {
    const sealed = seal(id, file)
    return sealed
      ? { id, file: sealed }
      : []
  })
  if (vault.needsSaving())
    changes.replaced = seal(copyId(found), found.file) ?? undefined
  // One of the files of the second copy can be from before the lock.
  changes.bothCopies = true
  const left = found.unsealed?.filter(id => !ids.includes(id))
  // A form that is open in another page can have what was read before.
  changes.row = {
    ...changes.row,
    erasure: crypto.randomUUID(),
    unsealed: left?.length
      ? left
      : undefined,
  }
  changes.drafts = {
    change: draft => lockDraft(vault, draft, ids),
  }
  const needed = neededCopies(saving)
  return {
    unsealedCopies: unsealed.length,
    copies: unsealed.filter(id => !needed.includes(id)),
  }
}

/** Those with the extra lock on every secret, in hex */
function wholeIn(entries: EntrySummary[]): string[] {
  return entries.filter(entry => isLocked(entry) && !entry.partlyLocked).map(({ id }) => id.toHex())
}

/**
 * After a merge, which has no key: the entries whose earlier copies and drafts still have to be sealed. `before`: the
 * entries before it.
 */
export function unsealedAfter({ vault, found }: Pick<Saving, 'vault' | 'found'>, before: EntrySummary[]): string[] | undefined {
  const was = new Set(wholeIn(before))
  const known = new Set(before.map(({ id }) => id.toHex()))
  const left = wholeIn(vault.list()).filter(id => found.unsealed?.includes(id) || (known.has(id) && !was.has(id)))
  return left.length
    ? left
    : undefined
}

/**
 * The same for a vault that takes the place of another state of it: what stays here beside it can be from before the lock.
 * `files`: `null` for one that stays although nobody can look into it.
 */
export async function unsealedIn(vault: Vault, files: (Bytes | null)[], readDrafts: () => Promise<Draft[]>): Promise<string[] | undefined> {
  const whole = wholeIn(vault.list())
  if (!whole.length)
    return undefined
  const plain = new Set((await readDrafts()).map(draft => plainEntryOf(vault, draft)))
  for (const file of files) {
    if (!file)
      return whole
    const copy = vault.openCopy(file)
    try {
      const entries = copy.list()
      const sealed = new Set(wholeIn(entries))
      entries.map(({ id }) => id.toHex()).filter(id => !sealed.has(id)).forEach(id => plain.add(id))
    }
    finally {
      copy.wipe()
    }
  }
  const left = whole.filter(id => plain.has(id))
  return left.length
    ? left
    : undefined
}

/** Does that for those whose key is there. If a copy fails, they stay in the list: only `lockEntry` tells the user. */
export async function sealLeft(saving: Saving): Promise<void> {
  const { vault, found: { unsealed = [] }, changes } = saving
  const ids = unsealed.filter(id => keyOf(vault, id))
  if (ids.length && (await sealKept(saving, ids)).unsealedCopies)
    changes.row!.unsealed = unsealed
}

/**
 * After an edit that can have put the lock on something: another device had brought it without one, or it came from a copy.
 * `before`: the entries before the edit.
 */
export function sealAfter(saving: Saving, before: EntrySummary[], ids: string[]): Promise<Unsealed> | undefined {
  const was = wholeIn(before)
  const sealed = wholeIn(saving.vault.list()).filter(id => ids.includes(id) && !was.includes(id))
  return sealed.length
    ? sealKept(saving, sealed)
    : undefined
}

/** Also for one that is locked already: then for what another device has brought since. */
export async function lockEntry(saving: Saving, id: string): Promise<Unsealed> {
  saving.vault.lockEntry(neededKey(saving.vault, id))
  return await sealKept(saving, [id])
}

/** For good. The earlier versions stay sealed. */
export function unlockEntry({ vault }: Pick<Saving, 'vault'>, id: string): void {
  vault.unlockEntry(neededKey(vault, id))
}

/** After `Unsealed`, if the user wants that. */
export function deleteCopies(saving: Saving, ids: string[]): void {
  const needed = neededCopies(saving)
  saving.changes.copies = ids.filter(id => !needed.includes(id)).map(id => ({ id, file: null }))
}
