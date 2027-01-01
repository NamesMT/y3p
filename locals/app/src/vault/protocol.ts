import type { BackupView, EntryView, KitView, StorageType } from '@local/ui'
import type { ClockCheck, ErrorCode, PackageErrorCode } from '@y3p/core'
import type { Mark, Problem } from '../store/compare'
import type { Place } from '../store/database'
import type { StoreErrorCode } from '../store/error'
import type { Fresh } from '../store/second'
import type { UploadJob } from '../sync/handover'
import type { Account } from '../sync/login'
import type { Calls } from './serve'

// What a page and its vault worker say to each other, as plain data. Ids are hexadecimal text.

/** Made with `toUtf8` or by the reader of kits. Given away to the worker, which wipes it. */
export type Typed = { password: Uint8Array } | { kit: Uint8Array, password?: Uint8Array }

/** What a passkey gave: see `passkey.ts`. The worker wipes it too. */
export interface FromPasskey { passkey: Uint8Array }

/** A page asks its worker for one of `Calls`. */
export interface Asked {
  id: number
  name: keyof Calls
  args: unknown[]
}

/** The operations that change nothing. Here, because pages do not load the operations themselves. */
const SHOWS = [
  'lookFor',
  'code',
  'codes',
  'secret',
  'hasPassword',
  'changedSince',
  'versions',
  'version',
  'plainParts',
  'plainFile',
  'signIn',
] as const
export type Show = typeof SHOWS[number]
export const isShow = (name: string): name is Show => (SHOWS as readonly string[]).includes(name)

/** Those that only read or keep drafts. */
const DRAFTINGS = [
  'startForm',
  'showInForm',
  'putDraft',
  'dropDraft',
  'listDrafts',
  'openDraft',
] as const
export type DraftingName = typeof DRAFTINGS[number]
export const isDrafting = (name: string): name is DraftingName => (DRAFTINGS as readonly string[]).includes(name)

/** What the worker needs from `platform.local`: see `marks.ts`. */
export type Need
  = | { need: 'mark', number: number }
    | { need: 'lastNumber' }
    | { need: 'marked' }
    | { need: 'forgotten' }
  /** `erase`: `Store.erase` follows, and then `erased`. */
    | { need: 'forget', number: number, erase?: boolean }
    | { need: 'erased', number: number }
  /** The state of the database, and what becomes of it. Each change is answered when it is written. */
    | { need: 'database' | 'databaseOpened' | 'beginDatabase' | 'endOldDatabase' }
    | { need: 'stopDatabase' | 'useDatabase', place: Place }
  /** For the background worker: see `sync/handover.ts`. */
    | { need: 'upload', job: UploadJob }
  /** See `sync/sign-in.ts`. */
    | { need: 'login', account: Account, ended: string | null }
  /** Before each request: see `checkFirst` in `sync/http.ts`. */
    | { need: 'maySend' }

/** `null` if the page could not find out, or not write it. */
export type Given = { value: unknown } | null

/** Everything that a worker says. */
export type Said
  = | { type: 'answer', id: number, result: unknown }
    | { type: 'error', id: number, code: VaultErrorCode }
  /** The answer, a `Given`, goes through the port that comes with it. */
    | { type: 'need', need: Need }
    | { type: 'mark', number: number, mark: Mark }
    | { type: 'seen', seen: Seen }
  /** Nothing is saved under this number any more. */
    | { type: 'gone', number: number }

/** Why the database cannot be used now, so that a page can only show the second copies. */
export type NoStore = Extract<StoreErrorCode, 'DiskFull' | 'NoDatabase'>

export const isNoStore = (code: VaultErrorCode): code is NoStore => code === 'DiskFull' || code === 'NoDatabase'

/** What a page knows of a vault. */
export interface Seen {
  number: number
  removed: boolean
  /** Why it cannot be opened. `notShown`: only second copies can be shown, and it has none. */
  problem: Problem | 'notShown' | null
  /** This is the second copy, for this reason, and nobody may change it. */
  copyFor: NoStore | null
  /** This copy does not have the last save. */
  lacksLast: boolean
  /** Of a copy: an old password or kit still opens the vault, but only with a file in the database. */
  hasOldAccess: boolean
  /** Of the last save or opening: see `SaveResult`. */
  secondCopyFailed: boolean
  oldCopyLeft: boolean
  /** `null` while it is locked. */
  open: SeenOpen | null
}

/** A vault that is not open here, and of which nothing else is known. */
export function closed(number: number, problem: Seen['problem'] = null, copyFor: NoStore | null = null): Seen {
  return {
    number,
    removed: false,
    problem,
    copyFor,
    lacksLast: false,
    hasOldAccess: false,
    secondCopyFailed: false,
    oldCopyLeft: false,
    open: null,
  }
}

export interface SeenOpen {
  kit: KitView | null
  backup: BackupView
  name: string
  readOnly: boolean
  passwordSet: number
  /** While it looks wrong, `trashDue` is 0. */
  clock: ClockCheck
  /** When it was last saved, if that is more than a day from now. */
  savedLater: number | null
  trashDue: number
  entries: EntryView[]
  /** Also after sync was stopped. The password first: the kit can need it. */
  newAccess: 'password' | 'kit' | null
  /** A passkey unlocks it on this device. */
  hasPasskey: boolean
  /** New keys: what is still to do */
  fresh: Fresh | null
  /** Where else it is kept. */
  sync: SyncView | null
}

export interface SyncView {
  /** Another one after each change of the storage or its login. */
  id: string
  type: StorageType
  address: string
  /** Where each device signs in by itself */
  account: Account | null
  /** Where the vault was before, as long as this device still reads that. */
  old: { type: StorageType, address: string } | null
  /** The other devices, without removed ones */
  others: string[]
  /** Those of them that have saved nothing here since the vault moved */
  waiting: string[]
  /** Another device changed these, and the user has not shown yet that they know the new ones. */
  newPassword: boolean
  newKit: boolean
  /** When the last upload was read back, if the saved kit opens it */
  copyAt: number | null
  /** The id of this device */
  device: string
  /** The names of all devices by their ids, also of removed ones */
  devices: Record<string, string>
}

/** On the `BroadcastChannel` `y3p`, for the other pages. */
export type Announced
  /**
   * `id` is that of the save. A page that says it for a worker that was ended does not know the id, or whether
   * anything was saved.
   */
  = | { saved: number, id?: string, /** Not an edit: it came from a storage, or is about it. */ isSync?: boolean }
  /** Lock this vault, also if it is open "Every time". */
    | { lock: number }
  /** A vault that is open for every page is over at this time. A page that is frozen hears it only here. */
    | { shorten: number, until: number }
  /** The time of a vault is over. Each page looks whether it is that of its own. */
    | { check: true }
  /** The computer was locked. For a page that makes a new vault: nobody else knows its number yet. */
    | { computer: 'locked' }

export type VaultErrorCode = ErrorCode | PackageErrorCode | StoreErrorCode
  /** This page does not have the vault open. The `Locked` of the core is about the extra lock of an entry. */
  | 'NotOpen'
  /** The user did not give the key for an entry with the extra lock, or the vault locked before: nothing is said about it. */
  | 'GivenUp'
  /** The form has no draft. So it was saved or discarded already, and is not saved again. */
  | 'NoDraft'
  /** The form of this draft is open, perhaps in another page. */
  | 'DraftOpen'
  /** The worker was ended before it answered. The list shows what is saved now. */
  | 'NotKnown'
  /** The vault is open, but only in this page and for 5 minutes, because Chrome did not keep its key. */
  | 'OnlyHere'
  /** The new vault would open with the password of the old one. */
  | 'OldPassword'
  /** Another device changed the password or kit, and the user has not shown the new one yet: see `confirmAccess`. */
  | 'ConfirmAccess'
  | 'ReadBack' | 'WriteBackup' | 'PickBackup' | 'RecordBackup' | 'KitRequired' | 'PasswordRequired'
  | 'Unknown'

/** The error of every call for a vault. It never contains anything from one. */
export class VaultError extends Error {
  override readonly name = 'VaultError'

  constructor(readonly code: VaultErrorCode, options?: ErrorOptions) {
    super(code, options)
  }
}

/** Also of the errors of the store and of the core. */
export function codeOf(error: unknown): VaultErrorCode {
  const { code } = (error ?? {}) as { code?: unknown }
  return typeof code === 'string'
    ? code as VaultErrorCode
    : 'Unknown'
}

/** All bytes in a value. Only secrets are bytes here. */
export function bytesIn(value: unknown): Uint8Array[] {
  if (value instanceof Uint8Array)
    return [value]
  return typeof value === 'object' && value
    ? Object.values(value).flatMap(bytesIn)
    : []
}

/** Leaves out what was given away. */
export function wipe(value: unknown): void {
  bytesIn(value).filter(({ length }) => length).forEach(bytes => bytes.fill(0))
}
