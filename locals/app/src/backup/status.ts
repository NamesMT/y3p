import type { BackupView } from '@local/ui'
import type { Bytes, ChangedSince, KitInfo, Vault } from '@y3p/core'
import type { Row } from '../store/second'
import { isReadBack } from '../sync/merge'
import { codeOf } from '../vault/protocol'

/** What this device knows of its file in the storage. */
interface CopyThere {
  /** The last upload was read back. */
  isRead: boolean
  /** So was all that is here. `false` also if only something is missing that other devices have there. */
  isAll: boolean
  changed: ChangedSince | null
}

export function backupStatus(row: Row, kit: KitInfo | null, changed: ChangedSince | null, there: CopyThere | null = null): BackupView {
  const { exported, sync } = row
  const kitSaved = kit !== null && row.kitSaved === kit.id
  const ofExport: BackupView = exported?.entries && opens(row, kit, exported)
    ? stateOf(exported.at, changed)
    : { state: 'none', kitSaved }
  // A file of the user counts first: nobody else can change it.
  if (ofExport.state === 'fine' || !there || !sync?.copy || !opens(row, kit, sync.copy))
    return ofExport
  if (there.isAll)
    return { state: 'synced', at: sync.copy.at }
  if (ofExport.state !== 'none')
    return ofExport
  const ofCopy = stateOf(sync.copy.at, there.changed)
  return ofCopy.state === 'fine'
    ? { state: 'synced', at: sync.copy.at }
    : ofCopy
}

/** Whether the kit that the user has saved opens this file. */
function opens({ kitSaved, passwordSet }: Row, kit: KitInfo | null, file: { kitId: string | null, passwordSet: number }): boolean {
  return kit !== null && kitSaved === kit.id && file.kitId === kit.id && (kit.kind !== 'strict' || file.passwordSet === passwordSet)
}

/**
 * When the last upload was read back, if the kit opens it. While the vault is synced, it has everything together with
 * the files of the other devices, which only a page knows.
 */
export function copyAt(row: Row, kit: KitInfo | null, there: CopyThere | null): number | null {
  const copy = row.sync?.copy
  return copy && there?.isRead && opens(row, kit, copy)
    ? copy.at
    : null
}

function stateOf(exportedAt: number, changed: ChangedSince | null): BackupView {
  if (!changed)
    return { state: 'unknown', exportedAt }
  const { important: { length: entries }, others } = changed
  return entries || others >= 20
    ? {
        state: 'behind',
        entries,
        others,
        exportedAt,
      }
    : { state: 'fine', exportedAt }
}

export function changesSinceExport(vault: Vault, { exported, deviceId }: Row): ChangedSince | null {
  return exported?.mark
    ? changesSince(vault, deviceId, exported.mark)
    : null
}

export function copyThere(vault: Vault, row: Row): CopyThere | null {
  const { sync, deviceId } = row
  if (!sync?.copy || vault.isRemoved())
    return null
  const isRead = isReadBack(row)
  return {
    isRead,
    isAll: isRead && !vault.isReadOnly() && vault.needsUpload().type === 'no',
    changed: changesSince(vault, deviceId, sync.copy.mark),
  }
}

function changesSince(vault: Vault, device: Bytes, sealed: Bytes): ChangedSince | null {
  try {
    const mark = vault.openLocal(device, 'draft', sealed)
    try {
      return vault.changedSince(mark)
    }
    finally {
      mark.fill(0)
    }
  }
  catch (error) {
    if (codeOf(error) === 'CoreStopped')
      throw error
    return null
  }
}
