import type { Report } from '@y3p/core'

// What all kinds of storage have in common. What a file is, only the core says.

/** At most this many bytes go up. One more of a download is enough for the core to refuse it. */
export const MAX_FILE = 4 * 1024 * 1024

export type StorageProblem
  /** Nobody could be reached. Chrome does not say why. */
  = | 'offline'
  /** The browser does not let data out any more: see `checkFirst`. */
    | 'permission'
  /** The answer did not come in time, or stopped. */
    | 'slow'
  /** The login is not valid (any more). */
    | 'refused'
  /** There is no such vault or bucket. */
    | 'gone'
  /** Another file is there than expected. */
    | 'conflict'
    | 'full'
    | 'tooLarge'
    | 'busy'
  /** The answer is not from such a service, or was cut off. */
    | 'notStorage'
  /** The clock of this computer is wrong, and the service refuses it. */
    | 'clock'
  /** The service has another region than the settings. */
    | 'region'
  /** The user has to sign in again. */
    | 'signIn'
  /** The user is signed in to another account than that of the vault. */
    | 'account'

/** Never has a text of the storage. */
export class StorageError extends Error {
  override readonly name = 'StorageError'
  /** What the rounds before it had found out */
  reports: Report[] = []
  /** `waitMs`: how long the storage asked to wait. */
  constructor(readonly code: StorageProblem, readonly waitMs = 0) {
    super(code)
  }
}

/** Text without a meaning, which changes with the file. It only saves downloads. */
export type Tag = string

/** What must be stored for a write to be done: this one, none at all, or whatever there is. */
export type Expected = { tag: Tag } | 'none' | 'any'

export interface StoredInfo {
  device: string
  size: number
  tag: Tag
  /** When it was saved there, by the clock of the storage */
  savedMs: number | null
}

/** Always complete: a list that is cut off is an error. */
export interface StorageList {
  files: StoredInfo[]
  /** The time of the storage. */
  timeMs: number | null
}

/** One request that is ready to be sent, by whoever has it. It can have a login in its headers. */
export interface PreparedPut {
  /** Usually `PUT` */
  method?: 'PUT' | 'PATCH'
  url: string
  headers: Record<string, string>
}

/** The files of one vault. Ids are in hex. */
export interface VaultStorage {
  list: () => Promise<StorageList>
  /** How many objects of the vault this version does not know. Whoever deletes everything asks this before. */
  unknown: () => Promise<number>
  /** `null` if there is none. Stops one byte after `MAX_FILE`. */
  get: (device: string) => Promise<{ bytes: Uint8Array<ArrayBuffer>, tag: Tag } | null>
  put: (device: string, bytes: Uint8Array<ArrayBuffer>, expected: Expected) => Promise<void>
  /** The same as `put`, for the background worker: see `sendPut`. `null`: only `put` can do this one. */
  preparePut: (device: string, bytes: Uint8Array<ArrayBuffer>, expected: Expected) => Promise<PreparedPut | null>
  /** Also if there is none. S3 cannot look at the tag, so there the caller makes sure of it before. */
  delete: (device: string, tag: Tag) => Promise<void>
  /** Deletes what tests of the storage left behind when they were cut off. */
  tidy?: () => Promise<void>
}
