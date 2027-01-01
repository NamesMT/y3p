import type { DeviceSettings, EntryView, KitView, LastBackupView, LockAfter, RemovedVaultView, StoreProblemView, SyncNote, VaultSettings, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { Comparison } from '../backup/copies'
import type { Settled } from '../backup/restore'
import type { CopiedEntries, CopyOptions } from '../keys/copy'
import type { Passkey } from '../passkey'
import type { Problem, Verdict } from '../store/compare'
import type { Choice, Loss } from '../store/save'
import type { Fresh } from '../store/second'
import type { NewPlace, SyncResult } from '../sync/calls'
import type { JoinFrom, JoinPreview } from '../sync/join'
import type { GivenAnswer } from '../sync/merge'
import type { NewLogin, UpdatePreview } from '../sync/move'
import type { Note } from '../sync/notes'
import type { SyncStatus } from '../sync/timing'
import type { Operations } from './operations'
import type { FromPasskey, SyncView, Typed, VaultErrorCode } from './protocol'
import type { Calls } from './serve'

// What `openVaults` of `client.ts` gives to a page.

/** What an operation gets after the vault, or after what it saves. */
type Args<K extends Name> = K extends 'changePassword'
  ? [typed: Typed, password: Uint8Array]
  : Operations[K] extends (vault: any, ...args: infer A) => unknown ? A : never
export type Name = keyof Operations

type Preview = Awaited<ReturnType<Calls['prepare']>>

export type BackupResult
  = | { type: 'locked' | 'removed', number: number }
  /** `null` if that needs `openAll`: then compare again with `run`. */
    | { type: 'compare', number: number, comparison: Comparison | null }
    | { type: 'kit' }
    | Extract<Preview, { type: 'readOnly' }> & {
      show: Calls['showBackup']
      versions: Calls['backupVersions']
      version: Calls['backupVersion']
      /** The key of its entries with the extra lock, until `closeBackupLock`. Needs the kit, as opening the backup did. */
      openBackupLock: (typed: Typed) => Promise<UnlockAnswer>
      closeBackupLock: () => Promise<void>
      /** Everything into a new vault, which is open then. `Locked` if that needs `openBackupLock`. */
      copy: (options: CopyOptions) => Promise<CopiedEntries & { number: number }>
      cancel: () => void
      signal: AbortSignal
    }
    | Extract<Preview, { type: 'restore' }> & {
      /** `hasOther`: the second copy of the missing vault is an earlier copy now. */
      restore: (device: string, password?: Uint8Array) => Promise<{ number: number, hasOther: boolean } & Omit<Settled, 'other'>>
      cancel: () => void
      signal: AbortSignal
    }

/** `tries`: how many wrong ones in a row. `wait`: until the next one, in milliseconds. `wait` alone: nothing was checked. */
export type UnlockAnswer = { type: 'right' } | { type: 'wrong' | 'wait', tries: number, wait: number }

export type UnlockResult
  = | { type: 'open' }
  /** Also for a kit. `tries`: how many in a row. `wait`: until the next one, in milliseconds. */
    | { type: 'wrong', tries: number, wait: number }
  /** Too early after wrong ones, so nothing was checked. */
    | { type: 'wait', wait: number }
  /** The user has to choose first: see `Store.settle`. */
    | { type: 'problem', verdict: Verdict }
  /** It is open, and after a normal kit the user sets a new password. */
    | { type: 'newPassword' }

/**
 * `Settled` is there if the copy was taken. `locked`: it was, but then the vault was locked, or given up, or did
 * not open. `onlyHere`: see the error `OnlyHere`.
 */
export type TakeResult = (UnlockResult | { type: 'locked' }) & Partial<Settled> & { onlyHere?: true }

/** What the page says as long as it is so. */
export type VaultProblem
  /** The vaults of this device are not known: `views` says nothing. */
  = | { type: 'notStarted', code: VaultErrorCode }
  /**
   * The database did not open, so only the second copies are shown until Chrome was started again. `canReplace`: that
   * did not help. See `replaceDatabase`.
   */
    | { type: 'noDatabase', canReplace: boolean }
    | { type: 'diskFull' }
  /**
   * With one of these two. `notShown`: there is no second copy. `lacksLast`: what is shown is from before the last save.
   * `oldAccess`: the vault also opens with an old password or kit, but only with the database.
   */
    | Loss
  /** See `SaveResult`. */
    | { type: 'secondCopy' | 'oldCopy', number: number }
    | { type: 'verdict', number: number, verdict: Problem }
    | { type: 'clock', number: number }
  /** The last save is from a time that has not come yet. */
    | { type: 'savedLater', number: number, savedAt: number }

/**
 * The vaults of this device, for one page. Every call that fails throws a `VaultError`. Bytes that a call
 * gets are secrets, and are wiped.
 */
export interface Vaults {
  /** Whether `views` has all vaults. Before that, a page never offers to make the first one. */
  isReady: Readonly<Ref<boolean>>
  /** Those that `views` still lacks, because they are being opened. `null` until the page knows which ones. */
  opening: Readonly<Ref<Pick<VaultView, 'number' | 'name'>[] | null>>
  /** Changes even if the page had no key to drop. */
  lastLocked: (number: number) => number
  views: Readonly<Ref<VaultView[]>>
  problems: Readonly<Ref<VaultProblem[]>>
  /** Empty while the vault is locked. */
  entries: (number: number) => Readonly<Ref<EntryView[]>>
  kit: (number: number) => Readonly<Ref<KitView | null>>
  /** Of a vault with new keys: what the user still has to do. */
  fresh: (number: number) => Readonly<Ref<Fresh | null>>
  /** First without a credential. Only a vault that is new here asks for a kit. */
  openBackup: (file: Blob, credential?: Typed, missing?: number) => Promise<BackupResult>
  storeProblem: (number: number) => Promise<StoreProblemView & { choice: Choice }>
  /** The newest one of a missing vault that can be read, for `openBackup`: only its kit opens it. */
  earlierCopy: (number: number) => Promise<{ savedAt: number, file: Blob } | null>
  /** After either choice, compare with the earlier copy named by `other`, if any. */
  keepDatabase: (choice: Choice) => Promise<Settled>
  takeSecondCopy: (choice: Choice, credential: Typed, signal?: AbortSignal, lockAfter?: LockAfter, onlyNow?: boolean) => Promise<TakeResult>
  forget: (number: number) => Promise<void>
  /**
   * To "Removed vaults", also while it is locked. It locks in all pages first, which keeps the drafts of their
   * forms.
   */
  removeVault: (number: number) => Promise<void>
  /** `inUse`: nothing changed. Compare `file` with that vault: `openBackup(file)`. */
  putBack: (number: number) => Promise<{ type: 'back' } | { type: 'inUse', number: number, file: Blob }>
  /**
   * Only a removed vault: `Changed` if another page has put it back. If this fails or is cut off after it
   * began, no page shows the vault any more, and the next one that starts deletes the rest.
   */
  deleteForGood: (number: number) => Promise<void>
  removedVaults: () => Promise<RemovedVaultView[]>
  /** From now on, nobody knows whether the last backup is still there. For `exportBackup`, also after a lock. */
  doubtExport: (number: number) => Promise<void>
  /** For the question before `removeVault`, also of a locked vault. */
  datesOf: (number: number) => Promise<{ changedAt: number, lastBackup: LastBackupView | null }>
  /**
   * All entries into a new vault with new keys, which is open then, but locked if the old one was locked
   * meanwhile. The old one stays as it is. `OldPassword` if the password is that of the old one. Without a kit:
   * `newKit` follows as an operation. `file` is a backup of the vault, to copy instead. `mark` is for
   * `changedSince`, and `null` for a backup. `Locked` if that needs `openAll`.
   */
  copyToNewVault: (number: number, options: CopyOptions, file?: Blob) => Promise<CopiedEntries & { number: number, mark: Uint8Array | null }>
  /** Tries again to replace an older second copy, as long as `problems` has `oldCopy`. */
  rewriteOldCopy: (number: number) => Promise<void>
  /** Without a kit: `newKit` follows as an operation. Gives the number. The vault is open then. */
  create: (options: { name: string, device: string, password: Uint8Array }) => Promise<number>
  /**
   * `lockAfter` becomes the setting of the vault. Other pages open it too, except for "Every time". If only its
   * key could not be kept, this throws `OnlyHere`, and the vault is open. Abort works until the session write
   * starts, or for a normal kit until `resetPassword` saves the password.
   */
  unlock: (number: number, credential: Typed | FromPasskey, lockAfter: LockAfter, signal?: AbortSignal, onlyNow?: boolean) => Promise<UnlockResult>
  /** `typed`: the old password. Without it, only after a normal kit, which stays page-local until the password is saved. */
  resetPassword: (number: number, password: Uint8Array, typed?: Typed) => Promise<{ deleted: number | null, onlyHere: boolean }>
  /** The passkey that unlocks a vault, also a locked one. `typedAt`: when the master password was last typed. */
  passkey: (number: number) => Promise<Passkey & { typedAt: number } | null>
  /** For `makePasskey` */
  passkeyUser: (number: number) => Promise<string>
  /** For the lock screen when it opens: how long the next try has to wait, in milliseconds. */
  waitFor: (number: number) => Promise<number>
  /** Asks again for the password of an open vault. Wrong ones count as they do on the lock screen. */
  checkPassword: (number: number, password: Uint8Array) => Promise<{ type: 'right' } | { type: 'wrong' | 'wait', wait: number }>
  /**
   * For one action on an entry with the extra lock, after something threw `Locked`: the worker then has its key, until
   * `closeEntry`. Wrong tries count as on the lock screen, and a passkey that is not the right one gives
   * `WrongCredential`. The passkey is asked with `lockSalt`. The key also goes when any vault locks in this page: then
   * the next call throws `Locked` again.
   */
  openEntry: (number: number, entry: string, credential: Typed | FromPasskey) => Promise<UnlockAnswer>
  closeEntry: (number: number, entry: string) => Promise<void>
  /**
   * The same for all entries: for an export without encryption, comparing, copying and moving. With `withPasskeys`,
   * which needs the password or the kit, the worker also has the passkeys of websites with their private keys: only
   * for an export as JSON.
   */
  openAll: (number: number, credential: Typed | FromPasskey, withPasskeys?: boolean) => Promise<UnlockAnswer>
  /** Whether the worker has that key now. It can go with the worker. */
  holdsAll: (number: number) => boolean
  closeAll: (number: number) => Promise<void>
  /**
   * In all pages, also if it is open "Every time". On the screen at once. If this page is visible, its worker
   * ends when what it is saving is saved, or after a second. The other vaults stay as they are.
   */
  lock: (number: number) => Promise<void>
  lockAll: () => Promise<void>
  /**
   * Called when a vault locks in this page while that is visible, to save the draft of a form with `run`: it
   * must ask for that at once, and has 300 milliseconds. Not called while anything else is being saved, nor in
   * a hidden page: that must have its draft saved already.
   */
  beforeLock: (saveDraft: (number: number) => Promise<unknown> | undefined) => void
  /** What the last locks still had to save is done. `false`: a key that opens a vault here again is still there. */
  settled: () => Promise<boolean>
  /** Of a vault on this device. A shorter `lockAfter` counts at once, a longer one from the next unlocking on. */
  settings: (number: number) => Readonly<Ref<VaultSettings>>
  /** Only while it is open. */
  changeSettings: (number: number, changes: Partial<VaultSettings>) => Promise<void>
  /** What can make y3p less careful, such as `showCodes`, only while any vault is open. */
  changeDeviceSettings: (changes: Partial<DeviceSettings>) => Promise<void>
  /**
   * If the worker ends before it answers, for example because another vault is locked, a new one finds out
   * what happened. A form is saved with `openForms`. For `saveForm` and `changePassword` this gives `null` if it
   * was saved, and throws `NotSaved` if not. A superseded password change and other uncertain outcomes throw
   * `NotKnown`. So does `newKit` if the vault was locked meanwhile: it may have a kit that nobody has seen.
   */
  run: <K extends Name>(number: number, name: K, ...args: Args<K>) => Promise<Awaited<ReturnType<Operations[K]>>>
  /**
   * Two open vaults: saves the target first, then puts in the trash only the originals that were copied.
   * Ids in hexadecimal. One that is neither `moved` nor `refused` is in both vaults now: another page saved
   * the first one in between, or the trash could not be saved. `damaged`: those of `refused` with a secret that does not
   * open. An entry with the extra lock needs `openAll` of both.
   */
  move: (from: number, to: number, ids: string[]) => Promise<{ moved: string[], refused: string[], damaged: string[], conflicts: string[], hasUnknown: boolean }>
  /**
   * With `canReplace`, makes a new database from the second copies. All that only the old one has is lost: earlier
   * copies, the drafts of forms, and what `problems` says of each vault. `Changed` if that is out of date.
   */
  replaceDatabase: () => Promise<void>
  /** For the line under the name of an open vault. `null` if it is only on this device. */
  sync: (number: number) => Readonly<Ref<SyncLine | null>>
  /** At once. `answers`: all so far, only from the page that asks, which holds the question: see `sync/question.ts`. */
  syncNow: (number: number, answers?: GivenAnswer[]) => Promise<SyncResult>
  /** The user has read what sync found out about this. */
  dismissNote: (number: number, type: SyncNote['type']) => void
  /** Only in `withPermission`. Whatever a storage refuses is a result, not an error. */
  connect: (number: number, place: NewPlace, attempt: string, typed: Typed) => Promise<SyncResult>
  /** With the server of another open vault. */
  connectLike: (number: number, other: number, attempt: string, typed: Typed) => Promise<SyncResult>
  /** Takes back only this try, and only if it has not worked. `attempt` is random. */
  giveUp: (number: number, attempt: string) => Promise<void>
  /** Gives permissions back that no vault uses. */
  release: () => void
  /** Everybody who has this vault, or access to it. Syncs first. */
  devices: (number: number) => Promise<Awaited<ReturnType<Calls['devices']>>>
  /**
   * Ends their access, merges what they had saved, and removes them. Can be called again after it was cut off.
   * `shown`: all that the user saw. What a stolen device added since then goes too.
   */
  removeDevices: (number: number, ids: string[], shown: string[]) => Promise<Awaited<ReturnType<Calls['removeDevices']>>>
  /** Takes over what these removed devices saved after they were removed. */
  trust: (number: number, ids: string[]) => Promise<SyncResult>
  /** For all devices, and with `files` also what is stored. This vault stays. */
  stopEverywhere: (number: number, files: boolean, typed: Typed) => Promise<Awaited<ReturnType<Calls['stopEverywhere']>>>
  /** The user has left the question of the last result. */
  forgetQuestion: (number: number) => void
  /** To another storage: only in `withPermission`. The other devices follow with codes from `updateCode`. */
  moveTo: (number: number, place: Parameters<Calls['moveTo']>[1], typed: Typed) => Promise<Awaited<ReturnType<Calls['moveTo']>>>
  /** Ends a try to move that has not worked. */
  stayHere: (number: number) => Promise<void>
  /** The same files with another key, or at another address of the same server. */
  changeLogin: (number: number, login: NewLogin, typed: Typed) => Promise<SyncResult>
  updateCode: (number: number, device: string | null, typed: Typed) => Promise<Awaited<ReturnType<Calls['updateCode']>>>
  /** Where a code from another device leads. */
  readUpdate: (number: number, code: Uint8Array, password: Uint8Array) => Promise<UpdatePreview>
  /** Goes there: only in `withPermission`. */
  follow: (number: number, code: Uint8Array, password: Uint8Array) => Promise<SyncResult>
  /** Ends with the storage from before, and with `files` deletes what is there. */
  leaveOld: (number: number, files: boolean, isSure?: boolean) => Promise<Awaited<ReturnType<Calls['leaveOld']>>>
  /** Only on this device: the files stay in the storage. */
  disconnect: (number: number) => Promise<void>
  /** Uploads first, and then gives a code with which another device can join. */
  pairing: (number: number, typed: Typed) => Promise<Awaited<ReturnType<Calls['pairing']>>>
  /** Ends by itself after 5 minutes, and when the computer is locked. */
  prepareJoin: (from: JoinFrom) => Promise<PreparedJoin>
}

interface SyncLine extends SyncView, SyncStatus {
  isBusy: boolean
  notes: Note[]
  /** Of the last sync of this page. */
  result: SyncResult | null
}

type JoinResult
  = | { type: 'joined', number: number, reports: Extract<Awaited<ReturnType<Calls['join']>>, { type: 'joined' }>['reports'] }
    | Exclude<Awaited<ReturnType<Calls['join']>>, { type: 'joined' }>

export interface PreparedJoin extends JoinPreview {
  /** This vault is on this device already. */
  here: number | null
  /** In `withPermission`. Until it worked, it can be called again. */
  join: (typed: Typed, device: string) => Promise<JoinResult>
  cancel: () => void
  signal: AbortSignal
}
