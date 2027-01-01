import type { ErrorCode } from './error'
import type { NewDevice, Pairing, ReadyUpload, StartedUpload, Vault } from './vault'

/** Bytes that came from the core, in memory of their own. */
export type Bytes = Uint8Array<ArrayBuffer>

/** The kind of an entry. */
export type EntryType = 'code' | 'password' | 'token'

/** The fields that keep older versions. All of them are secrets. */
export type HistoryField = 'notes' | 'otp' | 'password' | 'token' | 'sitePasskey' | 'siteRecoveryCodes'

/** The hash of a one-time code. */
export type Algorithm = 'sha1' | 'sha256' | 'sha512'

/**
 * How the master password is hashed: with 64 MiB of memory, or with 32 MiB in more time.
 * `lowMemory` is only for a device that is short of memory.
 */
export type HashSetting = 'standard' | 'lowMemory'

/** A `normal` recovery kit opens the vault alone, a `strict` one together with the master password. */
export type KitKind = 'normal' | 'strict'

/** Whether the clock can be used. While it looks `wrong`, the client warns the user. */
export type ClockCheck = 'fine' | 'wrong'

/** What the client knows about its clock. */
export interface ClockReport {
  /**
   * The time of the storage now, in milliseconds since 1970, or `null` if it is not known. Only if
   * another computer gave it for this check, for example in the reply of a server: never the time of
   * a file in a local or synced folder.
   */
  storageMs: bigint | null
  /**
   * How far the clock is from its value at the last check that found it right, plus the time that
   * really passed since, in either direction. That time comes from a monotonic clock that also
   * counts sleep. `0n` without one, and before the first such check.
   */
  jumpedMs: bigint
}

/**
 * What a vault is opened with. Passwords and codes are UTF-8: see `toUtf8`.
 *
 * - `password`: the master password, with the secret key that the device keeps beside the vault. A
 *   new device that joins has it in its pairing code.
 * - `kit`: the code of a recovery kit. A strict kit also needs the master password: without it, it
 *   gives `InvalidValue`. `Core.readKit` tells the kinds apart.
 * - `sessionKey`: from `Vault.sessionKey`.
 */
export type Credential
  = | { type: 'password', password: Uint8Array, secretKey: Uint8Array | Pairing }
    | { type: 'kit', code: Uint8Array, password?: Uint8Array | null }
    | { type: 'sessionKey', key: Uint8Array }

/**
 * What the user has just typed, for a change that would help an attacker at an open vault. Never a
 * `sessionKey`: whoever has the vault open has that.
 *
 * `old`: a file of this vault that is kept because another device changed the password or the kit
 * since. Then what opened that file is enough. Otherwise only what opens this vault. The core takes
 * any earlier file: give only the one that you kept yourself, and none once the user has shown the
 * new password or kit.
 */
export interface Approval {
  credential: Exclude<Credential, { type: 'sessionKey' }>
  old?: Uint8Array | null
}

/**
 * What a device saves, always all of it in one transaction. It can be stored in IndexedDB as it is.
 *
 * Several tabs can have the same vault open. So every call that gives something to save takes what
 * is saved now, or `null` if nothing is. The client reads that in the same transaction, under a
 * lock that all tabs share. **After every save, it confirms that with `Vault.confirmSaved`**:
 * otherwise the vault does not know what is saved, and `Vault.needsSaving` stays true.
 *
 * ```ts
 * await navigator.locks.request('vault', async () => {
 *   const found = await readSaved() // `Saved`, or `null` if there is none
 *   const saved = vault.seal(found)
 *   await writeSaved(saved) // done only when the transaction is complete
 *   vault.confirmSaved(saved)
 * })
 * ```
 *
 * A new `SavedState` alone is saved in the same way, beside the file that is there:
 * `{ file: found.file, state }`.
 *
 * If a call gives `SavedVaultChanged`, another tab was faster. It changed nothing: the client
 * unlocks what is saved, and makes the change there. If saving fails, or nobody knows whether it
 * worked, the client confirms nothing. The next call with what is saved then finds out.
 */
export interface Saved {
  /** The encrypted vault. */
  file: Bytes
  state: SavedState
}

/** What a device saves beside its file, because the file cannot contain it. See `Saved`. */
export interface SavedState {
  /** The fingerprint of the file that `mark` is about. */
  file: Bytes
  mark: UploadMark
  /** Whether another device removed this one. See `Vault.isRemoved`. */
  removed: boolean
  lastFinished: FinishedUpload | null
}

export type UploadMark = 'none' | 'started' | 'finished'

/** The last upload that finished, of this file or an earlier one. */
export interface FinishedUpload {
  contentDigest: Bytes
  /** The clock when it finished. */
  atMs: bigint
  /** How many uploads before it had the same contents, one after the other. */
  repeats: number
}

/**
 * A file in storage, and the device id under which it is stored.
 *
 * One over 4 MiB is not opened, and only its first bytes say how it is reported. So a client can
 * stop a download right after 4 MiB, and give what it has.
 */
export interface StoredFile {
  device: Uint8Array
  bytes: Uint8Array
}

/** Where a vault is stored, with the login for it. JavaScript cannot wipe these strings. */
export type Storage
  = | { type: 'server', address: string, deviceCode: string }
    | {
      type: 's3'
      address: string
      region: string
      bucket: string
      /** Empty without a folder. */
      folder: string
      keyId: string
      secret: string
      pathStyle: boolean
    }
  /** Without a login: each device signs in by itself. `accountName` is for people. */
    | { type: 'googleDrive', accountId: string, accountName: string, folderId: string }
  /** The same. y3p has only one folder there. */
    | { type: 'oneDrive', accountId: string, accountName: string }

/** A pairing or storage update code, and the password for it. Both are for the user to carry. */
export interface CodeWithPassword {
  code: string
  password: string
}

/** A recovery kit to print. */
export interface NewKit {
  /** 4 symbols by which people tell kits apart. */
  id: string
  kind: KitKind
  /** What the user types to use it. The vault does not keep the one of a normal kit. */
  code: string
}

/** A square code to draw, such as the QR code of a kit. */
export interface Grid {
  /** The squares on each side. */
  size: number
  /**
   * `size` × `size` squares, row by row from the top left: 1 is dark, 0 is light. Around them belongs
   * a light border of 4 squares. They are the kit itself, so the client wipes them afterwards.
   */
  dark: Bytes
}

/** What the vault knows about the kit that works now. */
export interface KitInfo {
  id: string
  kind: KitKind
  createdMs: bigint
}

/**
 * One change of an entry. `null` leaves a value empty.
 *
 * The values of the fields with a history are secrets, so they are bytes, which the client can wipe
 * afterwards. Except for the secret of a one-time code, they are UTF-8: see `toUtf8`.
 */
export type Edit
  = | { type: 'name', value: string }
    | { type: 'account', value: string | null }
    | { type: 'icon', value: string | null }
  /** 0 to 359. */
    | { type: 'iconHue', value: number | null }
    | { type: 'notes', value: Uint8Array }
    | ({ type: 'otp', /** 1 to 128 bytes, not in base32: see `Core.readSetupKey`. */ secret: Uint8Array } & OtpInfo)
    | { type: 'password', value: Uint8Array }
    | { type: 'token', value: Uint8Array }
  /** In days since 1970. */
    | { type: 'tokenExpiry', value: bigint | null }
  /** Adds a website, or changes whether its subdomains count too. See `websiteAddress`. */
    | { type: 'addWebsite', address: string, subdomains: boolean }
    | { type: 'removeWebsite', address: string }
  /** The passkey of another app. Only for a new entry, of the type `password`. */
    | ({ type: 'sitePasskey' } & SitePasskey)
  /**
   * All recovery codes that a website gave, in its order, for an entry of the type `code` or `password`.
   * Also marks those that are `used`. An empty list leaves none.
   */
    | { type: 'siteRecoveryCodes', codes: readonly SiteRecoveryCode[] }
  /** Marks one as used, by its id. Needs no `EntryLock`. */
    | { type: 'siteRecoveryCodeUsed', id: Uint8Array }

/** One recovery code of a website: for signing in without the second step. Not that of a recovery kit. */
export interface SiteRecoveryCode {
  /**
   * 16 random bytes that the client makes for each new code. It keeps them as long as the text stays the
   * same. To take a mark back, it writes the list again with a new one.
   */
  id: Uint8Array
  /** UTF-8, 1 to 256 bytes. */
  text: Uint8Array
  /** Nothing takes this back from an id: `false` changes nothing. */
  used: boolean
}

/** An entry that is not in the vault yet, with its values. */
export interface NewEntry {
  kind: EntryType
  edits: readonly Edit[]
}

/** What `Vault.lookFor` says about one new entry. */
export type Already
  = | { type: 'no' }
  /**
   * The vault has the same one-time code with the same settings, the same token, or the same password
   * for the same account and websites. If there is no website, the name is the same too. The client
   * does not choose it at first. If another value differs, such as the notes, name, account, websites
   * or expiry date, the client shows that. If the entry is in the trash, it offers to restore it.
   */
    | { type: 'same', id: Bytes }
  /** Only type, name and account are the same. The client chooses it, and says so: it can be a new secret. */
    | { type: 'sameName', id: Bytes }
  /**
   * The same as an earlier one in the list, at this index. The client does not choose it at first.
   * Other values can differ, as for `same`: the client shows that.
   */
    | { type: 'repeated', index: number }
  /** It cannot be added. The client leaves it out and names it, with the reason. */
    | { type: 'invalid', error: ErrorCode }

export interface OtpInfo {
  algorithm: Algorithm
  /** 6 to 8. */
  digits: number
  /** In seconds, 1 to 300. */
  period: number
}

export interface Website {
  /** Any text: another client may have written it in another form. */
  address: string
  /** Whether its subdomains count too. Not for every address: see `coversWebsite`. */
  subdomains: boolean
}

/** What a list of entries shows. Holds no notes, one-time codes, passwords or tokens. */
export interface EntrySummary {
  id: Bytes
  /** `null` for a type that only a later version knows. */
  kind: EntryType | null
  /** Empty if there is none. */
  name: string
  account: string | null
  icon: string | null
  iconHue: number | null
  /** In days since 1970. */
  tokenExpiry: bigint | null
  websites: Website[]
  /** The date it was put in the trash, if it is there. */
  inTrash: bigint | null
  /** The fields that were changed on two devices. */
  conflicts: HistoryField[]
  /** Whether it has fields that only a later version understands. */
  hasUnknownFields: boolean
  /** Whether it has a one-time code: a password can have one too, made by a later version. */
  hasCode: boolean
  /** Whether it has a password: an entry with the passkey of a website can be without one. */
  hasPassword: boolean
  /** Whether it has recovery codes of a website. */
  hasRecoveryCodes: boolean
  /**
   * When a value of it was last written, and on which device: `Vault.devices` has its name. The date
   * is about right, not exact. `null` if it never had a value.
   */
  lastChange: { atMs: bigint, device: Bytes } | null
  /** How many bytes it takes in the vault, with its older versions. An upload has room for 4 MiB. */
  size: number
  /** Whether the user has put the extra lock on it. */
  locked: boolean
  /** Whether it is locked, and another device brought a secret that has no lock yet. */
  partlyLocked: boolean
  /**
   * The secrets in use that only `Lock` opens. Also after somebody changed the entry so that it looks
   * unlocked: the client asks for the credential by this list, never by `locked` alone.
   */
  sealed: HistoryField[]
  /** The passkey of a website, also while its private key has the extra lock. `null` if there is none. */
  sitePasskey: SitePasskeyInfo | null
}

/** What can be read of the passkey of a website. Nothing here is secret. */
export interface SitePasskeyInfo {
  /** 1 to 1,023 bytes. */
  credentialId: Bytes
  /** 1 is ES256. This version cannot sign with others. */
  algorithm: number
  /** The domain of the website. */
  rpId: string
  /** At most 64 bytes. Empty: only the credential id finds the passkey. */
  userHandle: Bytes
  /** As the website gave it. */
  userName: string
  displayName: string
  createdMs: bigint
}

/** The passkey of a website with its private key, from another app. The client wipes the secrets afterwards. */
export interface SitePasskey {
  /** 1 to 1,023 bytes. */
  credentialId: Uint8Array
  /** 1 is ES256. */
  algorithm: number
  /** For ES256 the number alone, in 32 bytes with the most significant one first. Not PKCS#8. */
  privateKey: Uint8Array
  /** 32 bytes. `null`: it can give no `prf` values. */
  prfSecret: Uint8Array | null
  /** Whether its signature counter is the time in seconds: if it has counted before. Otherwise it is always 0. */
  countsByTime: boolean
  /** 1 to 253 bytes. */
  rpId: string
  /** At most 64 bytes. Empty: only the credential id finds the passkey. */
  userHandle: Uint8Array
  userName: string
  displayName: string
  createdMs: bigint
}

/**
 * What a website asks for, to create a passkey or to sign in. The client takes a click of the user for
 * every single one.
 */
export interface Ceremony {
  /** The client checks it with `coversRpId` or verifies a related origin. The core knows no public suffixes. */
  rpId: string
  /** 1 to 1,024 bytes. */
  challenge: Uint8Array
  /** From the browser, never from the page. */
  origin: string
  /**
   * The origin of the outermost page, if the one that asks is inside of a page of another origin.
   * Also from the browser. `null` if not.
   */
  topOrigin: string | null
  /** Only when the client verified this exact HTTPS origin in the RP’s WebAuthn document. */
  relatedOrigin?: boolean
  /**
   * The website is told that the user was verified, although they only unlocked the vault at some time
   * before. It opens nothing that has the extra lock. Defaults to false.
   */
  openVaultVerifies?: boolean
  /** Only on sign-in, from a verified backup that includes this passkey. Defaults to false. */
  backedUp?: boolean
  /** The inputs of the `prf` extension, as the page gave them. They need a `Lock` or `openVaultVerifies`. */
  prf: { first: Uint8Array, second: Uint8Array | null } | null
}

/** Whom a new passkey is for, as the website says. */
export interface SitePasskeyUser {
  /** 1 to 64 bytes. */
  userHandle: Uint8Array
  /** At most 1 KiB each. */
  userName: string
  displayName: string
}

/** What the `prf` extension gives. The client wipes it after the website got it. */
export interface PrfResults {
  first: Bytes
  second: Bytes | null
}

/** What the website gets for a new passkey. */
export interface Attestation {
  credentialId: Bytes
  /** `clientDataJSON`. */
  clientData: Bytes
  authenticatorData: Bytes
  attestationObject: Bytes
  /** `SubjectPublicKeyInfo` in DER. Its algorithm is -7, ES256. */
  publicKey: Bytes
  prf: PrfResults | null
}

/** What the website gets for a sign-in. */
export interface Assertion {
  credentialId: Bytes
  /** `clientDataJSON`. */
  clientData: Bytes
  authenticatorData: Bytes
  /** In DER. */
  signature: Bytes
  /** Empty if the passkey has none: the website then gets `null`. */
  userHandle: Bytes
  /** Also `null` if the passkey has no secret for it: one from another app. */
  prf: PrfResults | null
}

/** One entry of `Vault.exportSitePasskeys`. */
export type ExportedSitePasskey
  = | ({
    type: 'passkey'
    /** PKCS#8 in DER. */
    privateKey: Bytes
    /** 32 bytes. */
    prfSecret: Bytes | null
    /** As in `SitePasskey`. */
    countsByTime: boolean
  } & SitePasskeyInfo)
  /** Then the export is not complete, and the client says so. */
  | { type: 'failed', error: ErrorCode }

/** What a file says about itself. Anybody can write that: a hint until the file was opened. */
export interface FileIds {
  vault: Bytes
  device: Bytes
  /** How many files the device had made, with this one. */
  sequence: bigint
}

/** What the vault has and a backup lacks: see `Vault.changedSince`. */
export interface ChangedSince {
  /**
   * The ids of new entries, of those that were in the trash in the backup, of those with a new
   * one-time code, password, token or note, and of changed ones that only a later version understands
   * in full: that can be a secret too.
   */
  important: Bytes[]
  /** How many other entries were changed. */
  others: number
}

/** What a device tells the others in the storage that it leaves: see `Vault.sealNotice`. */
export type Notice = 'storageMoved' | 'freshKeys'

/** Which slots of a file are other ones than in the vault: see `Vault.oldSlots`. */
export interface OldSlots {
  password: boolean
  kit: boolean
}

/** What a local secret is for: the login for the storage, or a form that was not saved yet. */
export type LocalPurpose = 'storage' | 'draft'

/** A place in the order of all changes: a tick, and the device that made it. */
export interface Stamp {
  tick: bigint
  device: Bytes
}

/** One version of a secret field. */
export interface RevealedVersion {
  /** Picks this version in `Vault.chooseVersion`. */
  stamp: Stamp
  /**
   * The text, or the secret of a one-time code in base32. Recovery codes are one per line. JavaScript
   * cannot wipe it. Empty for a passkey: nothing shows its private key.
   */
  value: string
  /** Only of a one-time code. */
  otp: OtpInfo | null
  /** Only of a passkey of a website. */
  sitePasskey: SitePasskeyInfo | null
  /** Only of recovery codes of a website. An earlier version also has the marks of now. */
  recoveryCodes: { id: Bytes, text: string, used: boolean }[] | null
  /** Whether it is the newest version, the one in use. */
  current: boolean
  /** Whether it is one of the versions that were changed on two devices. */
  conflicting: boolean
  /**
   * Whether it has the extra lock and does not open, although the key is right, or is a passkey or
   * a list of recovery codes that cannot be used. Then `value` is empty.
   */
  unreadable: boolean
  /** Whether it has the extra lock and nobody gave the key. Then `value` is empty. */
  locked: boolean
}

/** An entry of another copy of the vault that is not the same here. See `Vault.compare`. */
export interface Difference {
  id: Bytes
  /** As the copy has it. */
  there: EntrySummary
  here: Here
  /**
   * Only for an entry that is here. Empty if the only difference is that it is in the trash here, or
   * something that this version does not understand. If the entry is in the trash of the copy
   * (`there.inTrash`), it has only the secrets with a value that this vault does not have: the client
   * says that they would be lost with the copy.
   */
  fields: DifferentField[]
  /**
   * `false` if the entry has a type or fields that only a later version understands. It can only be
   * shown, and the client says so.
   */
  canTake: boolean
}

/** What the vault has of an entry in another copy. `missing`: it never had it. */
export type Here = 'live' | 'inTrash' | 'erased' | 'missing'

/** A field that differs. It has no secret: `OtherCopy.reveal` and `Vault.reveal` show those. */
export interface DifferentField {
  field: FieldName
  /** The value of the copy is this earlier version here: see `Vault.reveal`. */
  inHistory: Stamp | null
  /**
   * Which version of the copy this is about, in `OtherCopy.reveal`: its current one, or another one
   * that nothing replaced there and that this vault does not have. `null` for a field without a
   * history.
   */
  version: Stamp | null
}

/** A field of an entry, or one of its websites. */
export type FieldName
  = | { type: 'name' }
    | { type: 'account' }
    | { type: 'icon' }
    | { type: 'iconHue' }
    | { type: 'tokenExpiry' }
  /** Codes that are marked as used in the copy and not here. Taking recovery codes takes these too. */
    | { type: 'usedRecoveryCodes' }
    | { type: 'website', address: string }
    | { type: 'secret', field: HistoryField }

/** What the user wants back from a `Difference`. */
export interface EntryPick {
  /** `Difference.id`. */
  id: Uint8Array
  /**
   * Some of `Difference.fields`, or `null` for the whole entry: the only way for one that is erased
   * or missing here. An empty list is only for an entry in the trash, and only takes it out.
   */
  fields: readonly Pick<DifferentField, 'field' | 'version'>[] | null
}

/** What `Vault.copyTo` did. All ids are those in the vault that the entries came from, except `to`. */
export interface Copied {
  /** Each entry that was copied: its id there, and its new id in the target. */
  entries: { from: Bytes, to: Bytes }[]
  /**
   * Entries that were **not** copied: only a later version understands them, or they are locked and a
   * secret does not open. The client names them, and does not put them in the trash.
   */
  refused: Bytes[]
  /**
   * Copied entries that had been changed on two devices. In the target, the newest value is in use,
   * and the others are earlier versions. The client says so.
   */
  conflicts: Bytes[]
}

/** What a client saves beside the vault, on this device only. Without the passkey neither opens. */
export interface SealedForPasskey {
  /** For `Core.openWithPasskey` */
  key: Bytes
  /** For `Vault.openLockWithPasskey` */
  lock: Bytes
}

export interface OneTimeCode {
  code: string
  /** For how many seconds it is still valid: 1 to `period`. */
  validSeconds: number
  /** How many seconds each code of this entry is valid. */
  period: number
}

/** A device in the vault. */
export interface DeviceInfo {
  id: Bytes
  /** Empty if there is none. */
  name: string
  /** The clock of that device when it started. */
  addedMs: bigint | null
  removed: boolean
  /** Whether it is this one. */
  this: boolean
}

/** Something about a round that the user should know. `device` is the one that the file is of. */
export type Report
  /** The file is damaged, does not belong there, or cannot be read for another reason. */
  = | { type: 'unreadable', device: Bytes }
  /** The file says that it is of another format version or type. The client suggests updating. */
    | { type: 'notRecognised', device: Bytes }
  /** The file is genuine, but only a later version can read it. */
    | { type: 'needsNewerVersion', device: Bytes }
  /** Storage gave an older file than someone has seen. It is merged all the same. */
    | { type: 'olderThanKnown', device: Bytes }
  /** Another file with the same sequence is known. It is merged all the same. */
    | { type: 'differentThanKnown', device: Bytes }
  /** A known file is no longer in storage. */
    | { type: 'missing', device: Bytes }
  /** The file of this device in storage is an older one. */
    | { type: 'storageWentBack' }
  /** Another device removed this one. */
    | { type: 'removedHere' }
  /** Joining only: no file has the slots that the pairing code names. */
    | { type: 'slotsNotExpected' }
  /** A device says that storage moved (kind 1) or that it made fresh keys (2). */
    | { type: 'moved', device: Bytes, kind: bigint, dateMs: bigint }
  /**
   * A removed device has a file in storage that is newer than its removal, and that this vault does
   * not know. It was left out, and it can have changes that nobody else has. The client asks the user.
   * If the user trusts that device, the next round merges the file: see `Answers.mergeRemoved`. For a
   * stolen device, the answer is fresh keys. The client does not delete the file without asking.
   */
    | { type: 'removedDeviceChanged', device: Bytes }
  /**
   * The round brought another master password, which `device` set. The old one does not open the vault
   * any more, unless they are the same. The date is about right, not exact.
   *
   * The client shows this while the vault is still unlocked. It asks for the new password, or offers
   * to set another one: `Vault.changePassword` takes the old one too, with the saved file from before
   * the round. The client keeps that file until one of these has worked. Then it writes its earlier copies again:
   * see `Vault.rewriteCopy`.
   */
    | { type: 'passwordChanged', device: Bytes, dateMs: bigint }
  /** The same for the recovery kit. Strict kits still open the vault, with the current password. */
    | { type: 'kitChanged', device: Bytes, dateMs: bigint }
  /**
   * An entry that was erased is back, because somebody had changed it whom the erasing device had not
   * heard of. Not given for an entry that only left the trash: the client sees that in the list.
   */
    | { type: 'entryCameBack', id: Bytes }

/** What a round would do to an entry that is visible before it. */
export type EntryRemoval = 'trashed' | 'erased'

/** An entry that a round would remove. The vault still shows it. */
export interface RemovedEntry {
  id: Bytes
  removal: EntryRemoval
}

/** `accept`: the entries are removed. `keep`: they stay visible, on all devices. */
export type Answer = 'accept' | 'keep'

/** What a round leads to. */
export type RoundOutcome
  /** Every file that counts is merged. */
  = | { type: 'complete' }
  /** Another device removed this one. Nothing is merged. */
    | { type: 'removed' }
  /** The round would remove many entries at once: the client asks about these. See `Answers`. */
    | { type: 'ask', entries: RemovedEntry[] }
  /**
   * With the entries that the user wants to keep, the vault would be too large. The client shows
   * these again, and the user can accept their removal instead.
   */
    | { type: 'tooLargeToKeep', entries: RemovedEntry[] }
  /** `TooLarge` if the merged vault would be over a limit. Others are possible too. */
    | { type: 'refused', error: ErrorCode }

/** What the client has to save after a round, in one transaction. See `Saved`. */
export type ToSave
  = | { type: 'nothing' }
  /** This state, beside the file that is saved already. */
    | { type: 'state', state: SavedState }
  /** A new file: the client seals the vault and saves the result. */
    | { type: 'file' }
  /**
   * The same, and this device was copied, so it has a new id now. In the same transaction, the
   * client moves its local secrets from the old id to the new one: see `Vault.sealLocal`. It also
   * deletes the mark of its last backup: see `Vault.changedSince`.
   * Afterwards it gets access to storage for the new id. No later round says this again.
   */
    | { type: 'asNewDevice', old: Bytes, new: Bytes }

/** Whether this device needs to upload its saved file. */
export type UploadNeed
  /** Storage has these contents already. */
  = | { type: 'no' }
    | { type: 'now' }
  /**
   * Storage did not return what it was given. An automatic upload waits until the clock reaches this
   * time. If the user asks for a sync or a pairing code, there is no wait.
   */
    | { type: 'after', atMs: bigint }
  /** The vault has changes that are not saved yet. The client saves it and asks again. */
    | { type: 'saveFirst' }
  /** The saved file is over 4 MiB. */
    | { type: 'tooLarge' }
  /** This device was removed. It can only export, or join as a new device. */
    | { type: 'removed' }

/** What to do about an upload, by what storage has as the file of this device. */
export type UploadCheck
  /** Go on with `Vault.uploadStarted`. */
  = | { type: 'continue', ready: ReadyUpload }
  /**
   * This device does not know the file. First run a round with it and with all others in storage. If
   * it is not complete, the upload stops. Otherwise save what it gives, and check again: a round
   * that found nothing new is not needed twice.
   */
    | { type: 'roundFirst' }
  /**
   * Stop: the file says that it is of another format version or type, or it is one of ours but over
   * 4 MiB. Uploading would overwrite something that this version cannot read.
   */
    | { type: 'notRecognised' }
  /** The same, for a genuine file that only a later version can read. */
    | { type: 'needsNewerVersion' }

/** The result of `Vault.uploadStarted`. */
export type UploadStart
  /**
   * The client saves this state beside the file, in the same transaction, and confirms that. If that
   * works, it uploads the file, and calls `Vault.uploadFinished`.
   */
  = | { type: 'upload', state: SavedState, upload: StartedUpload }
  /** Another file is saved since the check. Nothing changed. The upload starts again, with that one. */
    | { type: 'otherFile' }
  /** This device was removed. Nothing changed, and the upload stops. */
    | { type: 'removed' }

/** A backup that was opened. */
export type Restored
  /** On a new device. */
  = | ({ type: 'new' } & NewDevice)
  /** The file needs a later version, so it is only shown. There is nothing to save. */
    | { type: 'readOnly', vault: Vault }
