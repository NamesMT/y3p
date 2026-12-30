import type { PreparedPut } from './storage'

// For a page that closes at any moment: see `handOver` of the platform. The login never goes along with S3: there the
// request is signed for exactly this file.

/** The name of the Web Lock that rounds, uploads and changes of the storage of a vault share. */
export const uploadLock = (number: number): string => `sync-${number}`

/** How long somebody else has for it, from the moment that the job was made. Chrome lets a background worker live 30 seconds. */
export const LIMIT = 25_000

export interface UploadJob {
  number: number
  /** Of the saved file, in hex. */
  fingerprint: string
  /** Of the storage: see `SyncState`. */
  sync: string
  put: PreparedPut
  /** By the clock of this computer. */
  until: number
}
