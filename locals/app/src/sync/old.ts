import type { Bytes } from '@y3p/core'
import type { SyncState } from '../store/second'
import type { Saving } from '../vault/operations'
import type { Save } from './run'
import type { VaultStorage } from './storage'
import { VaultError } from '../vault/protocol'
import { StorageError } from './storage'

// The place that a vault has left: `spec/merging.md`, section 14. `run.ts` reads it under the lock of the uploads.

function oldNow({ found }: Saving, id: string): SyncState & Required<Pick<SyncState, 'old'>> {
  const { sync } = found
  if (sync?.id !== id || !sync.old)
    throw new VaultError('Changed')
  return { ...sync, old: sync.old }
}

/** It did not answer. `isOver`: nobody can leave a notice there any more. */
export function laterOld(saving: Saving, id: string, due: number, isOver: boolean): void {
  const sync = oldNow(saving, id)
  const { noticeDue } = sync.old
  saving.changes.row = {
    sync: {
      ...sync,
      old: {
        ...sync.old,
        noticeDue: isOver || noticeDue === null
          ? null
          : due,
      },
    },
  }
}

/** `strangers` or `readers`: these devices too. */
export function noteOld(saving: Saving, id: string, list: 'strangers' | 'readers', devices: string[]): void {
  const sync = oldNow(saving, id)
  saving.changes.row = {
    sync: {
      ...sync,
      old: {
        ...sync.old,
        [list]: [
          ...new Set([
            ...sync.old[list] ?? [],
            ...devices,
          ]),
        ],
      },
    },
  }
}

/** `ended`: these removed devices have no access there any more, or nobody can end it. Otherwise it is tried again at `due`. */
export function endedOld(saving: Saving, id: string, ended: string[] | null, due: number): void {
  const sync = oldNow(saving, id)
  const { endDue, ...old } = sync.old
  saving.changes.row = {
    sync: {
      ...sync,
      old: ended
        ? { ...old, ended }
        : { ...old, endDue: due },
    },
  }
}

/** The one write there: a file that says to the others that the vault has moved. */
export async function leaveNotice(save: Save, id: string, storage: VaultStorage, device: string): Promise<void> {
  for (let tries = 0; tries < 3; tries++) {
    const stored = await storage.get(device)
    const bytes = stored?.bytes ?? null
    const fingerprint = await save(saving => sealNotice(saving, id, bytes))
    // Another copy of this device has saved there. The next round looks at that first.
    if (fingerprint === null)
      break
    // Another page can have saved something since. Then that file has no notice.
    const file = await save(saving => startNotice(saving, id, fingerprint, bytes))
    if (!file)
      continue
    await storage.put(device, file, stored
      ? { tag: stored.tag }
      : 'none')
    // The next file is sealed without it.
    await save((saving) => {
      const sync = oldNow(saving, id)
      saving.changes.row = {
        sync: {
          ...sync,
          old: { ...sync.old, noticeDue: null },
        },
      }
    })
    return
  }
  throw new StorageError('conflict')
}

function sealNotice(saving: Saving, id: string, stored: Bytes | null): string | null {
  const { vault, found, changes } = saving
  oldNow(saving, id)
  if (vault.checkBeforeUpload(stored).type !== 'continue')
    return null
  changes.sealed = vault.sealNotice(found, 'storageMoved')
  return changes.sealed.state.file.toHex()
}

/** Marks the file with the notice as *started*, so that nobody takes this device for a copy of itself later. */
function startNotice(saving: Saving, id: string, fingerprint: string, stored: Bytes | null): Bytes | null {
  const { vault, found, changes } = saving
  oldNow(saving, id)
  const check = vault.checkBeforeUpload(stored)
  if (found.state.file.toHex() !== fingerprint || check.type !== 'continue')
    return null
  const started = vault.uploadStarted(found, check.ready)
  if (started.type !== 'upload')
    return null
  changes.sealed = { file: found.file, state: started.state }
  return found.file
}
