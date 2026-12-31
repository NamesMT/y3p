import type { HistoryField } from '@y3p/core'
import type { Saving } from '../vault/operations'
import { cleanDraft } from '../vault/forms'
import { VaultError } from '../vault/protocol'
import { checkAccess } from './access'

// See `edits` in `vault/operations.ts`. With `alsoCopies`, a second copy that could not be written still has the
// secret: `problems` has `oldCopy` then, before the answer comes.

export interface Erased {
  /** How many unsaved forms went with their entries. */
  drafts: number
}

/** After the change of the vault: no draft keeps what the vault no longer has. */
async function clean({ vault, found, store, changes }: Saving, erased: Set<string>, alsoCopies: boolean, { told, cleared }: { told?: readonly string[], cleared?: string } = {}): Promise<Erased> {
  const { held = [] } = await navigator.locks.query()
  const locks = new Set(held.map(({ name }) => name))
  const dropped = new Set<string>()
  changes.row = {
    ...changes.row,
    erasure: crypto.randomUUID(),
  }
  changes.drafts = {
    change(draft) {
      // An open form keeps its draft, without the erased secrets: it may be the only place of what was typed.
      // So does one that the question did not name.
      const cleaned = cleanDraft(vault, draft, locks.has(`draft-${draft.id}`) || (told && !told.includes(draft.id))
        ? new Set()
        : erased, cleared)
      if (!cleaned)
        dropped.add(draft.id)
      return cleaned
    },
  }
  if (alsoCopies) {
    checkAccess(found)
    changes.copies = (await store.copies(found.number)).map(({ id }) => ({ id, file: null }))
    changes.replaced = null
    changes.bothCopies = true
  }
  // Counted in the transaction, which ends before the worker answers.
  return {
    get drafts() {
      return dropped.size
    },
  }
}

/**
 * All of them or none. `Changed` if one was restored meanwhile. One that is erased already is no error. `told`:
 * the drafts that the user knows would go too, or all without it.
 */
export async function eraseEntries(saving: Saving, ids: string[], alsoCopies: boolean, told?: string[]): Promise<Erased> {
  const { vault } = saving
  const wanted = new Set(ids)
  const found = vault.list().filter(({ id }) => wanted.has(id.toHex()))
  if (found.some(({ inTrash }) => inTrash === null))
    throw new VaultError('Changed')
  found.forEach(({ id }) => vault.erase(id))
  return await clean(saving, wanted, alsoCopies, { told })
}

/** Clears the replaced versions of a secret. A draft only loses a cleared value, not what was typed. */
export async function clearVersions(saving: Saving, id: string, field: HistoryField, alsoCopies: boolean): Promise<void> {
  saving.vault.clearHistory(Uint8Array.fromHex(id), field)
  await clean(saving, new Set(), alsoCopies, { cleared: id })
}
