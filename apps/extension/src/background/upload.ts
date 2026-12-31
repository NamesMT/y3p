import type { Row } from '@local/app/store/second'
import type { UploadJob } from '@local/app/sync/handover'
import type { FromBackground } from '../handover'
import { openDatabase, readRow } from '@local/app/store/database'
import { LIMIT, uploadLock } from '@local/app/sync/handover'
import { checkFirst, sendPut } from '@local/app/sync/http'
import { isOwnFile } from '@local/app/sync/names'
import { PORT } from '../handover'
import { maySend } from '../permissions'
import { readPlace } from './read'

// Sends a file for a popup that may be closed already: see `handover.ts`. It saves nothing and repeats nothing:
// the next sync reads from the storage what came of it.

export function startUploads(): void {
  if (import.meta.env.FIREFOX)
    checkFirst(maySend)
  chrome.runtime.onConnect.addListener((port) => {
    // Not a script in a web page.
    if (port.name !== PORT || port.sender?.id !== chrome.runtime.id || port.sender.origin !== location.origin)
      return
    port.onMessage.addListener((job: UploadJob) => {
      const say = (what: FromBackground) => {
        try {
          port.postMessage(what)
        }
        catch {
          // The popup is closed.
        }
      }
      const left = Math.min(job.until - Date.now(), LIMIT)
      if (left <= 0)
        return say('done')
      const signal = AbortSignal.timeout(left)
      const uploading = navigator.locks.request(uploadLock(job.number), { signal }, () => upload(job, signal))
      // Only now: this is behind whoever has the lock.
      say('waiting')
      uploading.catch(() => {}).then(() => say('done'))
    })
  })
}

async function upload(job: UploadJob, signal: AbortSignal): Promise<void> {
  const place = await readPlace()
  if (!place)
    return
  const db = await openDatabase(place)
  let row
  try {
    ({ row } = await readRow(db, job.number))
  }
  finally {
    db.close()
  }
  if (row && isStillRight(job, row) && !signal.aborted)
    await sendPut(job.put, new Uint8Array(row.file), signal)
}

/** Another page can have changed anything before the lock came. */
export function isStillRight({ fingerprint, sync, put }: UploadJob, row: Row): boolean {
  const { state } = row
  return row.sync?.id === sync
    && row.removedAt === null
    && !state.removed
    && state.mark === 'started'
    && state.file.toHex() === fingerprint
    && isOwnFile(put.url, row.sync, row.vaultId.toHex(), row.deviceId.toHex())
}
