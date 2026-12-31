import type { Bytes } from '@y3p/core'
import type { Mark } from '../store/compare'
import type { SaveResult, Store } from '../store/save'
import type { Vaults } from '../vault/client'
import type { Saving } from '../vault/operations'
import { isSame } from '../bytes'
import { download } from '../download'
import { codeOf, VaultError } from '../vault/protocol'

declare global {
  interface Window {
    showSaveFilePicker?: (options: { suggestedName: string }) => Promise<FileSystemFileHandle>
  }
}

export interface Exported {
  file: Bytes
  device: string
  kitId: string | null
  passwordSet: number
  entries: number
}

/** Under the lock, before the file leaves the worker. */
export function startExport({ vault, core, found, changes }: Saving, kitId: string | null): Exported {
  if ((vault.kit()?.id ?? null) !== kitId || found.removedAt !== null)
    throw new VaultError('Changed')
  changes.row = {
    state: vault.isReadOnly()
      ? core.exported(found)
      : vault.exportStarted(found),
  }
  return {
    file: found.file,
    device: found.deviceId.toHex(),
    kitId,
    passwordSet: found.passwordSet,
    entries: vault.list().filter(entry => entry.inTrash === null).length,
  }
}

/** Under the lock again. The file can be several saves behind already. */
export function finishExport({ vault, found, changes }: Saving, { file, device, ...written }: Exported): void {
  if (device !== found.deviceId.toHex() || found.removedAt !== null)
    throw new VaultError('Changed')
  const mark = vault.markOf(file)
  try {
    changes.row = {
      exported: {
        ...written,
        at: Date.now(),
        mark: vault.sealLocal(found.deviceId, 'draft', mark),
      },
    }
  }
  finally {
    mark.fill(0)
  }
}

export type ExportResult
  = | { state: 'saved', file: string }
  /** The browser downloads it. `written` of a backup, for `checkDownload`. */
    | { state: 'handed', file: string, written?: Exported }
    | null

/** The last export may have been the file that is empty now. Works without the keys: the vault can be locked. */
export async function doubtExport(store: Store, number: number, mark: () => Promise<Mark | null>): Promise<SaveResult> {
  return await store.save(number, mark, async found => found?.exported?.mark
    ? {
        row: {
          ...found,
          exported: { ...found.exported, mark: null },
        },
      }
    : null)
}

/**
 * Straight from the click. Cancelling the picker changes nothing. Chrome empties a file that is there as soon as
 * the user has chosen it: so after any error but `NotOpen` and `PickBackup`, that file is no backup.
 */
export async function exportBackup(vaults: Vaults, number: number): Promise<ExportResult> {
  const kitId = vaults.kit(number).value?.id ?? null
  if (!vaults.views.value.some(vault => vault.number === number && vault.open))
    throw new VaultError('NotOpen')
  const suggestedName = `y3p-${fileTime()}-${kitId ?? 'no-kit'}.y3p`
  const picked = await pickFile(suggestedName)
  if (!picked)
    return null
  const { handle } = picked
  try {
    // Before anything can go wrong. Only `finishExport` takes it back.
    if (handle)
      await vaults.doubtExport(number)
    return await write(vaults, number, kitId, handle, suggestedName)
  }
  catch (error) {
    throw handle && !['ReadBack', 'RecordBackup'].includes(codeOf(error))
      ? new VaultError('WriteBackup', { cause: error })
      : error
  }
}

async function write(vaults: Vaults, number: number, kitId: string | null, handle: FileSystemFileHandle | undefined, name: string): Promise<ExportResult> {
  const written = await vaults.run(number, 'startExport', kitId)
  const result = await saveFile(handle, written.file, name)
  if (result.state === 'handed')
    return { ...result, written }
  await record(vaults, number, written)
  return result
}

async function record(vaults: Vaults, number: number, written: Exported): Promise<void> {
  try {
    await vaults.run(number, 'finishExport', written)
  }
  catch {
    throw new VaultError('RecordBackup')
  }
}

/** The user has chosen the downloaded file again. `false`: it is another one, or not whole, and does not count. */
export async function checkDownload(vaults: Vaults, number: number, written: Exported, chosen: File): Promise<boolean> {
  const file = await readSame(chosen, written.file)
  if (!file)
    return false
  // The call wipes what it gets, and `written` may be needed again.
  await record(vaults, number, { ...written, file })
  return true
}

/** What is in `file`, if that is `expected`. */
async function readSame(file: File, expected: Uint8Array): Promise<Bytes | null> {
  if (file.size !== expected.length)
    return null
  try {
    const bytes = new Uint8Array(await file.arrayBuffer())
    return isSame(bytes, expected)
      ? bytes
      : null
  }
  catch {
    throw new VaultError('ReadBack')
  }
}

/** For names: with the time, so that nobody replaces an earlier file without wanting to. */
export function fileTime(): string {
  const now = new Date(Date.now() - new Date().getTimezoneOffset() * 60_000).toISOString()
  return `${now.slice(0, 10)}-${now.slice(11, 16).replace(':', '')}`
}

/** `null` if the user cancelled. Without a `handle`, this browser has no picker. */
export async function pickFile(suggestedName: string): Promise<{ handle?: FileSystemFileHandle } | null> {
  try {
    return { handle: await window.showSaveFilePicker?.({ suggestedName }) }
  }
  catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError')
      return null
    throw new VaultError('PickBackup')
  }
}

/** Writes it, and reads it back. */
export async function saveFile(handle: FileSystemFileHandle | undefined, file: Uint8Array<ArrayBuffer>, name: string): Promise<NonNullable<ExportResult>> {
  if (!handle) {
    download(new Blob([file], { type: 'application/octet-stream' }), name)
    return { state: 'handed', file: name }
  }
  try {
    const stream = await handle.createWritable()
    try {
      await stream.write(file)
      await stream.close()
    }
    catch (error) {
      await stream.abort().catch(() => {})
      throw error
    }
  }
  catch {
    throw new VaultError('WriteBackup')
  }
  try {
    if (!await readSame(await handle.getFile(), file))
      throw new VaultError('ReadBack')
  }
  catch {
    throw new VaultError('ReadBack')
  }
  return { state: 'saved', file: handle.name }
}
