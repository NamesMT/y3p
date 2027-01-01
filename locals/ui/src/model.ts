import type { Algorithm, EntryType, HistoryField, KitKind, OtpInfo, Website } from '@y3p/core'
import type { Lack, Reason } from '@y3p/import'
import type { Theme } from './theme'

/**
 * What the screens show and what they give back. The app makes it from the core, and nothing here holds a
 * secret, except for `Shown` and the forms. Ids are hexadecimal text in lower case, and times are in
 * milliseconds since 1970.
 */

export type Look = 'calm' | 'compact' | 'large'

export interface VaultView {
  /** This device's own number for the vault. */
  number: number
  /** `null` if it is not known while the vault is locked. */
  name: string | null
  open: boolean
  readOnly: boolean
  removed: boolean
  backup: BackupView
  /** How many entries have been in the trash for 30 days. */
  trashDue: number
  /** This was changed, and the user has not shown yet that they have the new one. Also without sync. */
  newAccess?: 'password' | 'kit' | null
  /** A fingerprint or the like unlocks it on this device. Only known while it is open. */
  hasPasskey?: boolean
  /** `null` while it is locked, and without sync */
  sync?: SyncView | null
}

/** What a list of vaults shows of one. */
export interface ListedVault extends Pick<VaultView, 'number' | 'name' | 'open'> {
  /** Only its place is there yet. */
  isOpening?: boolean
}

/** What a vault can be kept in, beside this device. */
export type StorageType = 'server' | 's3' | 'googleDrive' | 'oneDrive'

/** Where else a vault is kept, and whether all of it is there. */
export interface SyncView {
  type: StorageType
  address: string
  /** Where each device signs in by itself: the name of the account */
  account?: string | null
  state: SyncStateView
  /** When everything here and there was the same for the last time */
  at: number | null
  isBusy: boolean
  /** Another device changed these, and the user has not shown yet that they know the new ones. */
  newPassword: boolean
  newKit: boolean
  /** What sync found out and the user has not dismissed */
  notes: SyncNote[]
  /** This one. `isTaken`: another device has the same name, for example because this one was copied. */
  device: { name: string, isTaken: boolean }
  /** Another device, which was not removed, has the vault too. */
  isElsewhere: boolean
  /** The names of the devices, by their ids */
  devices: Record<string, string>
  /** Where the vault was before it moved, while files are still there */
  old: { type: StorageType, address: string } | null
  /** The ids of the devices that have saved nothing here since then */
  waiting: string[]
}

/** Somebody who has the vault, or access to it. */
export interface DeviceView {
  id: string
  /** `null`: it is not in the vault, but has access to the storage. */
  name: string | null
  isThis: boolean
  /** It was removed, but still has access. */
  isRemoved: boolean
  addedAt: number | null
  /** When it last asked the server, or saved its file on S3 */
  seenAt: number | null
  /** The id of the device whose code it used, on a y3p server */
  addedBy: string | null
  /** That one has no access any more. `known`: it is in the vault, or was removed from it. */
  lostAdder: 'known' | 'unknown' | null
  /** Whether its file still opens with a password or kit that was replaced. `null`: not known. */
  old: { password: boolean, kit: boolean } | null
}

/** What removing devices came to, by names */
export interface RemovedDevicesView {
  names: string[]
  /** They saved something after that, which was not taken over. */
  changed: string[]
  /** Their last files could not be read. */
  unread: string[]
}

/**
 * About the files of other devices, in `ids`, if not said otherwise.
 * - `missing`: not in the storage any more.
 * - `older`: replaced by an older or another one.
 * - `unreadable`: damaged. `newer`: only a newer version can read it.
 * - `removedChanged`: a removed device has saved something since.
 * - `lost`: the storage lost or damaged the file of this device, and it was uploaded again.
 * - `back`: `ids` are entries that were erased and are back, because somebody had changed them.
 */
export interface SyncNote {
  type: 'missing' | 'older' | 'unreadable' | 'newer' | 'removedChanged' | 'lost' | 'back'
  ids: string[]
}

export type SyncStateView
  = | { type: 'synced' }
  /** All but the files of these devices */
    | { type: 'partly', unread: string[] }
  /** An edit is not there yet. */
    | { type: 'waiting' }
    | { type: 'uploading' }
  /**
   * The storage can't be used now, and y3p tries again by itself, at the time `next`. `device`: this computer has no
   * network. `unreachable`: nobody answers. `slow`: the answer does not come.
   */
    | { type: 'offline', why: 'device' | 'unreachable' | 'slow' | 'busy', next: number }
    | { type: 'paused', why: SyncPause }

/** Why sync does not go on by itself. */
export type SyncPause
  /** Many entries would go. */
  = | 'ask'
  /** Another device removed this one. */
    | 'removed'
    | 'tooLarge'
  /** Only with what the other devices have */
    | 'tooLargeTogether'
    | 'newerVersion'
  /** Another device said so. */
    | 'moved'
    | 'freshKeys'
    | SyncFailure

/** What an address answered. */
export type SyncFailure
  = | 'offline'
  /** The browser does not let y3p reach the address, or send data, any more. */
    | 'permission'
    | 'slow'
    | 'refused'
    | 'gone'
    | 'conflict'
    | 'full'
    | 'tooLarge'
    | 'busy'
    | 'notStorage'
    | 'clock'
    | 'region'
  /** Signed in to another account than that of the vault */
    | 'account'
  /** The user has to sign in again */
    | 'signIn'
  /** An invite or a code that is not valid (any more) */
    | 'code'
    | 'taken'

/** What the user types to connect S3. */
export interface S3Values {
  address: string
  region: string
  bucket: string
  folder: string
  keyId: string
  secret: string
  pathStyle: boolean
}

export type ConnectChoice
  = | { type: 'server', address: string, invite: string }
  /** The server of another vault, by its number */
    | { type: 'like', vault: number }
    | { type: 's3', settings: S3Values }
  /** The app then opens the window where the user signs in. */
    | { type: 'googleDrive' }
    | { type: 'oneDrive' }

/** For another device: only for the time that it is on the screen. */
export interface PairingView {
  code: string
  password: string
  /** When the server stops taking it. `null` if it works until the key of the storage is replaced. */
  ends: number | null
}

/** Another device of the vault, which may need an update code */
export interface FollowerView {
  id: string
  /** Empty if it has none */
  name: string
  /** It has saved nothing in the place where the vault is now. */
  isWaiting: boolean
}

/** Where to join. Everything as typed. */
export type JoinChoice
  = | { type: 'pairing', code: string, password: string }
    | { type: 'server', address: string, code: string }
    | { type: 's3', settings: S3Values }
  /** The app then opens the window where the user signs in. */
    | { type: 'googleDrive' }
    | { type: 'oneDrive' }

/** An entry that other devices removed, and that a round would remove here. */
export interface GoingView {
  entry: EntryView
  /** `erased`: for good. */
  how: 'trashed' | 'erased'
}

/** `none`: there is no saved kit with an export that it opens. */
export type BackupView
  = | { state: 'none', kitSaved: boolean }
    | { state: 'behind', entries: number, others: number, exportedAt: number }
    | { state: 'fine', exportedAt: number }
  /** No such export, but the kit opens the synced copy, which has everything. */
    | { state: 'synced', at: number }
  /** Nobody knows what it lacks: the record of that was lost with some damage that was repaired. */
    | { state: 'unknown', exportedAt: number }

/** The kit that works now. Its code is not known: of a normal kit, nobody has it but the user. */
export interface KitView {
  /** 4 symbols, printed on the kit */
  id: string
  kind: KitKind
  createdAt: number
}

/** A kit that was just made, for the only time that its code is on the screen. */
export interface NewKitView {
  id: string
  kind: KitKind
  code: string
  /** The code as a QR code, row by row: 1 is dark. As `Core.drawKit` gives it, without an edge. */
  drawing: { size: number, dark: Uint8Array }
}

export interface EntryView {
  id: string
  /** `null` for a type that only a later version knows. */
  kind: EntryType | null
  name: string
  account: string | null
  icon: string | null
  hue: number | null
  websites: Website[]
  /** In days since 1970. */
  expiresOn: number | null
  inTrashSince: number | null
  conflicts: HistoryField[]
  canEdit: boolean
  /** A password that also has a one-time code. Only a later version makes them. */
  codeBeside?: boolean
  /** Of a one-time code, in seconds. */
  period: number | null
  changed: { at: number, device: string } | null
  /** It has the extra lock: only the password, the kit or the passkey opens its secrets, once for each action. */
  locked: boolean
  /** It has, but another device brought a secret that has none. */
  partlyLocked: boolean
  /** Another device locked it, and this one still has its secrets without the lock beside the vault. */
  unsealedHere?: boolean
  /** The secrets in use that need the key, also in an entry that does not look locked */
  sealed: HistoryField[]
  /** What can be read of its passkey for a website, also while the entry is locked */
  sitePasskey?: SitePasskeyView | null
  /** An entry with a site passkey can also have a password. */
  hasPassword?: boolean
  /** It has recovery codes of a website. */
  hasRecoveryCodes?: boolean
}

export interface SitePasskeyView {
  /** This and the user handle in base64url without `=` */
  credentialId: string
  userHandle: string
  /** The website that it is for: a host such as `example.com` */
  rpId: string
  /** As the website gave them when the passkey was made */
  userName: string
  displayName: string
  createdAt: number
  /** Made by another app with an algorithm that this version cannot use */
  isUnknown?: boolean
}

/** An open vault that can take a new website passkey. */
export interface PasskeyOffer {
  vault: VaultView
  companion: EntryView | null
  /** The user has shown for this request who they are. */
  isConfirmed?: boolean
}

/** A passkey that a website can take now. */
export interface FittingPasskey {
  /** As in `PasskeyOffer` */
  isConfirmed?: boolean
  vault: number
  /** Only if several vaults are open */
  vaultName: string | null
  entry: EntryView
}

/** A secret that is on the screen. It was fetched for that, and is hidden again after a while: see `waits`. */
/** `otp` is there with the setup key of a one-time code. */
export type Shown = { code: string, until: number } | { text: string, otp?: OtpInfo | null, /** Only of recovery codes: `text` has one per line. */ codes?: RecoveryCodeView[] }

/** A code that a website gave for signing in without the second step */
export interface RecoveryCodeView {
  id: string
  text: string
  used: boolean
}

/**
 * `withCtrl`: Ctrl was held, or Command on a Mac, which means something only while an entry is chosen for a page.
 * `again`: after copying failed, so it is only to copy.
 */
export type CopyHow = 'withCtrl' | 'again'

/** What just happened to an entry, and is known to be true. The list says it at the entry until the app takes it away. */
export type Outcome = { id: string } & (
  /** `until` is when a one-time code changes. */
  | { type: 'copied', until: number | null }
  | { type: 'copyFailed' }
  /** On the website with this address */
  | { type: 'filled', address: string }
  /** A new entry, in the vault with this name. The list chooses it, if it shows entries of this kind. */
  | { type: 'saved', vault: string }
)

/** What the popup has to say above the list. */
export type PopupProblem
  /** Filling stopped before anything was filled. */
  = | { type: 'pageChanged' }
  /** Nobody knows whether something was filled. */
    | { type: 'noAnswer' }
    | { type: 'noField' }
  /** The entry has neither the account nor the password that the page asks for. */
    | { type: 'nothingForPage' }
  /** A page that Chrome keeps extensions out of */
    | { type: 'closedPage' }
  /** An address with `http` */
    | { type: 'notSecure' }
  /** The login is in a frame of another website. */
    | { type: 'otherPart', address: string }
  /** The popup opened by itself, and Chrome gave it no access to the page. */
    | { type: 'noAccess' }
    | { type: 'notCleared' }
    | { type: 'noSecondCopy' }
  /** Or with the old kit, or it still has what was erased */
    | { type: 'oldPasswordOpens' }
  /** As long as the vault is in a place that Chrome may empty */
    | { type: 'mayBeRemoved' }
  /** Its key could not be kept, so it is open for 5 minutes in this page alone. */
    | { type: 'onlyHere' }
  /** Then codes are wrong too. */
    | { type: 'wrongClock' }
  /** The last change has a date in the future: the clock is wrong now, or it was then. */
    | { type: 'savedLater' }
  /** Until one of the two has another name, or is removed */
    | { type: 'sameName', name: string }
  /** A secret of this entry with the extra lock does not open, although the key is right. */
    | { type: 'unreadable', field: HistoryField, name: string }

/** When to ask for the password again. The numbers are minutes. */
export type LockAfter = 'everyTime' | 5 | 30 | 60 | 240 | 1440

export interface Problem {
  text: string
  action?: string
}

/** What a form holds, as typed. The app turns it into the core's edits. */
export interface FormValues {
  name: string
  account: string
  secret: string
  algorithm: Algorithm
  digits: number
  period: number
  websites: Website[]
  expiresOn: number | null
  icon: string | null
  hue: number | null
  notes: string
  /** Of a website, one per line */
  recoveryCodes: string
}

/** What the user changed. A key that is absent is unchanged. */
export interface FormChanges extends Partial<FormValues> {
  /**
   * Generated passwords that were copied in this edit, the oldest first, without the one in `secret`. A website
   * may have one of them, so the app saves them as earlier versions, before the final one: the one in `secret`,
   * or the saved one again if that is unchanged. At most 9, so that this makes no more than 10.
   */
  copied?: string[]
  /**
   * Whether the one in `secret` was copied. Absent if it was not generated. If it is true and the user keeps the
   * saved password instead (`ChangedElsewhere`), the app adds the one in `secret` to the end of `copied`.
   */
  secretCopied?: boolean
}

/** One line of the comparison page, without secrets. */
export interface DifferenceView {
  id: string
  there: EntryView
  here: 'live' | 'inTrash' | 'erased' | 'missing'
  /** As this vault has it, or `null` if it is erased or missing. With `there`, it has both values of a field without a history. */
  now: EntryView | null
  fields: DifferentFieldView[]
  canTake: boolean
}

export interface DifferentFieldView {
  /** Names it among those of the entry, in what the page gives back. */
  key: string
  /** Which value of the two entries it is. One of `HistoryField` is a secret, and the page asks for it. */
  field: 'name' | 'account' | 'icon' | 'hue' | 'expiresOn' | 'website' | 'usedRecoveryCodes' | HistoryField
  /** Which of several with the same `field` it is, from 1, or 0 if it is the only one. */
  number: number
  /** Only of a website */
  address?: string
  /** The value of the copy is an earlier version here. */
  inHistory: boolean
  thereAt: number | null
  hereAt: number | null
}

/** An earlier state of a vault, on this device. */
export interface EarlierCopyView {
  id: string
  savedAt: number
  before: 'restore' | 'import' | 'damage' | null
  /** `false` if Chrome cannot read it any more. */
  readable: boolean
}

/** Why a vault does not open as usual. Nothing is saved until the user has chosen. */
export type StoreProblemView
  /** `copyNewer`: the database went back. `copyDifferent`: both were changed. `olderThanMark`: a save is in neither. */
  = | {
    state: 'copyNewer' | 'copyDifferent' | 'olderThanMark'
    /** When each was saved */
    database: number
    copy: number | null
    /** Which credentials may differ between the two saves. */
    oldKey: 'password' | 'kit' | 'both' | null
  }
  | {
    state: 'missing'
    /** `isLast`: it has the last save that y3p knows of. */
    copy: { savedAt: number, isLast: boolean } | null
    exported: { at: number, kitId: string | null } | null
    /** Without a second copy: when the newest earlier copy was saved that can be read. */
    earlier: number | null
    /** There is something of it that cannot be read now. */
    isDamaged: boolean
  }
  /** Of all vaults on this device: the database gave no answer, or is from a newer version of y3p. */
  | { state: 'busy' | 'newerDatabase' }
  /**
   * The database does not open, and the second copies can be shown if `canRead`. `canReplace`: also not after a new
   * start of Chrome, so the user can have a new one made. The rest are names of vaults: without a second copy, with one
   * from before the last change, and those that open with an old password or kit as long as the database is there.
   */
  | { state: 'noDatabase', canRead: boolean, canReplace: boolean, notShown: string[], lacksLast: string[], oldAccess: string[] }
  /** `canRead`: the second copy can be shown. `lacksLast`: that is from before the last save. */
  | { state: 'diskFull', canRead: boolean, lacksLast?: boolean }

/** A confirmed save can lose the reply with the deletion count. */
export type KeysSaved = KeysChanged | { deleted: null, oldCopyLeft: boolean }

/** What a new password or kit did to the copies on this device. */
export interface KeysChanged {
  /** Earlier copies that could not be written again, and were deleted. */
  deleted: number
  /** One could neither be written again nor deleted. */
  oldCopyLeft: boolean
}

/** The last export of a vault, and who can still open that file. */
export interface LastBackupView {
  at: number
  /** The only kit that opens it. `null`: only the vault on this computer does. */
  kit: string | null
  /**
   * Why it may be of no help even with that kit: it was made of an empty vault, the user never confirmed the kit,
   * or a later export may have replaced the file and failed.
   */
  doubt: 'empty' | 'kitNotSaved' | 'notSure' | null
}

export interface RemovedVaultView {
  number: number
  name: string | null
  removedAt: number
  changedAt: number | null
  /** `null` if it was never exported */
  lastBackup: LastBackupView | null
  /** It was restored since, so it can only be compared. */
  inUse: boolean
  /** Chrome could not delete an old database yet, which may have it too. */
  oldKept?: boolean
}

/** The settings of a vault. They can be changed only while it is open. */
export interface VaultSettings {
  lockAfter: LockAfter
  /** On a website: when it was asleep. */
  lockWithComputer: boolean
  /** Only on a website: when the page was hidden for some minutes. */
  lockWhenHidden?: boolean
  showName: boolean
}

/** The settings of this device, except for the look. */
export interface DeviceSettings {
  showCodes: boolean
  rememberWebsites: boolean
  fillFromMenu: boolean
  /** In seconds, or `null` for never */
  clearAfter: 15 | 30 | 60 | null
  /** In milliseconds: how long the buttons of a question about a passkey for a website ignore clicks */
  buttonDelay: 0 | 250 | 500 | 1000 | 2000
  /** In seconds: how long a secret stays on the screen */
  hideAfter: 10 | 30 | 60 | 120
  /** In days: when whoever unlocks with a passkey has to type the master password again. `null` for never */
  passwordReminder: 1 | 7 | 30 | 90 | null
}

/** How everything looks. `themeOf` makes the theme of it. */
export interface LookChoice {
  look: Look
  mode: 'light' | 'dark' | 'system'
  /** From the colour controls, or from a theme file, or `null` for the colours of the look */
  colours: { ground: number, accent: number, strength: number } | Theme | null
}

/** One line of an import's list. */
export interface ImportRow {
  /** Its place in the import, counted from 0. It stays the same when another password opens more entries. */
  index: number
  /** Empty if it has none. */
  name: string
  account: string | null
  already: 'no' | 'same' | 'sameName' | 'repeated' | 'invalid'
  /** The name of the entry that it is the same as, in the vault or in this import. */
  withEntry: string | null
  /** Whether that entry is in the trash. */
  inTrash?: boolean
  /** At first. The user can change it. */
  chosen: boolean
  /** Why it cannot be imported. */
  reason: ImportReason | null
  /** Those that it gets, in their written form. */
  websites: string[]
  /** What this one has and the entry that it is the same as does not. It stays behind if it is not chosen. */
  differs: ('account' | 'notes' | 'websites' | 'expiry' | 'recoveryCodes' | 'earlier')[]
  /** Websites that a vault cannot take. */
  leftOut: string[]
  /** It was in the trash of the vault that the file is from. */
  trashed?: boolean
  /** It was archived in the app that the file is from. */
  archived?: boolean
  /** Without one it is a code. */
  kind?: EntryType
  /** Only for logins with a readable passkey. */
  passkey?: 'only' | 'withPassword'
  /** How many of its earlier versions a vault does not keep. */
  lostVersions?: number
  /** What else of it a vault cannot hold. */
  lacks?: readonly Lack[]
}

/** An earlier or current version of a secret field, without the secret. */
export interface VersionView {
  id: string
  at: number | null
  device: string | null
  /** Only of a one-time code. */
  otp: OtpInfo | null
  /** Only for a readable version of a website passkey. */
  sitePasskey?: Pick<SitePasskeyView, 'rpId' | 'userName' | 'displayName'>
  /** Whether it is the newest one, which is in use. */
  current: boolean
  /** Whether it is one of those that were changed on two devices. */
  conflicting: boolean
  /** Whether it goes for good when another version is written. Only the last ones are kept. */
  goesNext: boolean
  /** It does not open with the right key, or the passkey is unreadable. */
  unreadable: boolean
  /** It has the extra lock: showing it needs the key. Earlier ones keep it after the lock was taken off. */
  locked: boolean
}

/** The one on the screen */
export interface ShownVersion {
  field: HistoryField
  id: string
  text: string
  /** Of recovery codes, in place of `text` */
  codes?: RecoveryCodeView[]
}

/** Those of one field, the newest first */
export interface VersionsView {
  field: HistoryField
  versions: VersionView[]
}

/** Changes that a form left behind when it could not ask, for example because the vault locked. */
export interface DraftView {
  id: string
  /** `null` if it is damaged. */
  kind: EntryType | null
  /** Empty if it has none yet. */
  name: string
  isNew: boolean
  /** Which one it edits. `null` for a new entry, and if it is damaged. */
  entry: string | null
  at: number | null
  /** `false` if it is damaged. Then it can only be deleted. */
  opens: boolean
}

/** A field of a form that was also changed elsewhere, after the form was opened. */
export type ChangedField = {
  [K in keyof FormValues]: { key: K, mine: FormValues[K], theirs: FormValues[K] }
}[keyof FormValues]

export type ImportSource = 'google' | '2fas' | 'authenticator' | 'bitwarden' | 'codes' | 'passwords' | 'y3p'
/** Those that begin with a file, and not with the camera */
export type FileSource = Exclude<ImportSource, 'google' | 'codes'>

/** The QR codes of one Google Authenticator export. */
export interface ImportParts {
  /** The numbers of those that were read, counted from 1. */
  scanned: readonly number[]
  /** As the code says it, up to 2,147,483,647: never loop over it. */
  count: number
}

/**
 * Why an entry of an import is refused. `password`: it may need another password. `secretInText`: as `secret`, but
 * in the text file of authenticator.cc, which cannot say that a key is hexadecimal.
 */
export type ImportReason = Reason | 'password' | 'secretInText'

/** Why a picture, a link or a file gave nothing. */
export type ReadProblem
  /** No QR code in the picture. */
  = | 'nothing'
  /** Chrome allows no picture of this page. */
    | 'noAccess'
  /** A QR code with something else in it. */
    | 'notSetup'
    | 'notLink'
    | 'kit'
    | 'notKit'
  /** A QR code that was read before. */
    | 'repeated'
    | 'otherExport'
    | 'notPicture'
    | 'notBackup'
    | 'newer'
  /** Bitwarden encrypted it for one account. */
    | 'onlyForAccount'
    | 'damaged'
    | 'tooLarge'
    | 'slow'
    | 'failed'
  /** A login code that a vault cannot hold, such as one that counts uses. */
    | 'unsupported'
  /** No full page took the picture. */
    | 'noPage'
  /** For the form of one code: a Google Authenticator export */
    | 'export'

export type CameraState = 'off' | 'asking' | 'on' | 'refused' | 'none' | 'inUse' | 'stopped'

/** One of several QR codes in a picture. */
export interface FoundCode {
  name: string
  account: string | null
  /** For a part of a Google Authenticator export, which has no name. */
  part: { number: number, count: number } | null
  /** Why it cannot be chosen. */
  problem: ReadProblem | null
}

/** In whole pixels of a picture. */
export interface Box {
  x: number
  y: number
  width: number
  height: number
}
