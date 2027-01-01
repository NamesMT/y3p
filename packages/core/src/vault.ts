import type * as raw from '../pkg/core.js'
import type { Instance } from './instance'
import type { EntryLock, Locks } from './lock'
import type {
  Already,
  Answer,
  Approval,
  Assertion,
  Attestation,
  Bytes,
  Ceremony,
  ChangedSince,
  ClockCheck,
  ClockReport,
  CodeWithPassword,
  Copied,
  DeviceInfo,
  Difference,
  Edit,
  EntryPick,
  EntrySummary,
  EntryType,
  ExportedSitePasskey,
  HashSetting,
  HistoryField,
  KitInfo,
  KitKind,
  LocalPurpose,
  NewEntry,
  NewKit,
  Notice,
  OldSlots,
  OneTimeCode,
  RemovedEntry,
  Report,
  RevealedVersion,
  RoundOutcome,
  Saved,
  SavedState,
  SealedForPasskey,
  SitePasskeyUser,
  Stamp,
  Storage,
  StoredFile,
  ToSave,
  UploadCheck,
  UploadNeed,
  UploadStart,
} from './types'
import { OtherCopy } from './compare'
import { Y3pError } from './error'
import { Handle, instanceOf, release, take, use } from './handle'
import {
  boolean,
  bytes,
  deviceIds,
  entryIds,
  nullable,
  optional,
  rawClock,
  rawEdits,
  rawEntryLocks,
  rawFiles,
  rawNewEntries,
  rawPicks,
  rawSaved,
  rawStorage,
  storedFile,
  uint64,
  withCeremony,
  withCredential,
  withLocks,
} from './input'
import { Lock } from './lock'
import { toUtf8 } from './text'

let endRound: (round: Round) => void

/**
 * An open vault, all of it in memory.
 *
 * A call that fails leaves it as it was. If `needsSaving()` is true afterwards, the client seals it,
 * saves the result, and confirms that. The type `Saved` shows how. Sealing can fail with `TooLarge`
 * after an edit that worked, so the client says that something is saved only once it is.
 *
 * All calls run to their end at once. The ones that hash a password take up to a second, so a page
 * makes them in a worker.
 */
export class Vault extends Handle<raw.Vault> {
  /** The rounds that still hold contents of the vault. */
  readonly #rounds = new Set<Round>()
  /** The same for other copies of it. */
  readonly #copies = new Set<OtherCopy>()

  #call<T>(run: (vault: raw.Vault) => T): T {
    const vault = use(this)
    return instanceOf(this).call(() => run(vault))
  }

  /** `login`: what `run` consumes. It is made last, because nobody frees it if something before `run` fails. */
  #approved<T, L = undefined>({ credential, old }: Approval, run: (vault: raw.Vault, credential: raw.Credential, old: Uint8Array | undefined, login: L) => T, login?: () => L): T {
    const file = optional(old, bytes)
    return withCredential(instanceOf(this), credential, (made) => {
      use(this)
      const given = login?.() as L
      return this.#call(vault => run(vault, made, file, given))
    })
  }

  // The vault as a whole.

  /**
   * Wipes the keys and all contents from the memory of the core, also those in rounds that are not
   * over, and in other copies of the vault. Every later call gives `HandleUsed`. Not a `Lock` or an
   * `EntryLock`: the client wipes these.
   */
  lock(): void {
    const vault = take(this)
    this.#rounds.forEach(round => round.wipe())
    this.#copies.forEach(copy => copy.wipe())
    instanceOf(this).call(() => vault.lock())
  }

  id(): Bytes {
    return this.#call(vault => vault.id())
  }

  /** The id that this device has now. */
  device(): Bytes {
    return this.#call(vault => vault.device())
  }

  /**
   * The key that opens the vault without a password, for `chrome.storage.session`: it is only in
   * memory there, and web pages cannot read it. Never save it anywhere else.
   */
  sessionKey(): Bytes {
    return this.#call(vault => vault.sessionKey())
  }

  /**
   * Encrypts the key of the vault with the 32 secret bytes that a passkey gives (the `prf` extension of
   * WebAuthn), and that of its locked entries with those for a second input, `lockSecret`. So unlocking
   * the vault never gives the second one: the client asks the passkey for it only when the user opens a
   * locked entry. `InvalidValue` if the two are equal.
   *
   * The client deletes both when the master password changes. Hashes once if a password approves it.
   */
  sealForPasskey(approval: Approval, secret: Uint8Array, lockSecret: Uint8Array): SealedForPasskey {
    bytes(secret)
    bytes(lockSecret)
    return this.#approved(approval, (vault, credential, old) =>
      vault.sealForPasskey(credential, old, secret, lockSecret))
  }

  /**
   * The secret key, which the device keeps beside the vault: unlocking with the master password
   * needs it. It is calculated from the vault key, so it never changes.
   */
  secretKey(): Bytes {
    return this.#call(vault => vault.secretKey())
  }

  /** Whether the file needs a later version. Then every change, seal and upload gives `ReadOnly`. */
  isReadOnly(): boolean {
    return this.#call(vault => vault.isReadOnly())
  }

  /**
   * Whether the vault holds something outside of its entries that this version does not know: in its
   * settings, in the record of a device, or in a collection of a later version. Also `true` if it is
   * read-only, because something can have been left out then.
   *
   * `copyTo`, `compare` and an export have none of it. So the client then never says that everything was
   * copied or that this vault is not needed any more, and an export is not complete.
   */
  hasUnknownOutsideEntries(): boolean {
    return this.#call(vault => vault.hasUnknownOutsideEntries())
  }

  /** Whether something changed since the vault was unlocked or last known to be saved. */
  needsSaving(): boolean {
    return this.#call(vault => vault.needsSaving())
  }

  /**
   * Makes the next file of this device. `saved` is what is saved now, or `null` if nothing is yet.
   * The client saves the result in its place, in the same transaction, and then calls
   * `confirmSaved`: see `Saved`. After any error, what was saved before stays valid.
   */
  seal(saved: Saved | null): Saved {
    const vault = use(this)
    const instance = instanceOf(this)
    const found = optional(saved, saved => rawSaved(instance, saved))
    return instance.call(() => vault.seal(found))
  }

  /**
   * The same, with a notice for the devices that still use the storage that this one leaves: their
   * next round reports `moved`. The client saves this file, marks its upload as started, and uploads
   * it to the old storage. `uploadFinished` gives `null` for it, because another storage counts now.
   *
   * Only this file has the notice. `needsSaving` is true afterwards: the client saves the vault again
   * once the notice was uploaded, and before any other upload. `ReadOnly` for a removed device.
   */
  sealNotice(saved: Saved | null, notice: Notice): Saved {
    const vault = use(this)
    const instance = instanceOf(this)
    const found = optional(saved, saved => rawSaved(instance, saved))
    return instance.call(() => vault.sealNotice(found, notice))
  }

  /** The client has saved this in place of what was saved before. */
  confirmSaved(saved: Saved): void {
    const vault = use(this)
    const instance = instanceOf(this)
    const found = rawSaved(instance, saved)
    instance.call(() => vault.confirmSaved(found))
  }

  /** The result of the last check of the clock. */
  clock(): ClockCheck {
    return this.#call(vault => vault.clock())
  }

  /** Looks at the clock again: when the time of the storage becomes known, and when the clock jumped. */
  checkClock(clock: ClockReport): ClockCheck {
    const vault = use(this)
    const instance = instanceOf(this)
    const report = rawClock(instance, clock)
    return instance.call(() => vault.checkClock(report))
  }

  /** The name of the vault. Empty if there is none. */
  name(): string {
    return this.#call(vault => vault.name())
  }

  /** At most 1 KiB, otherwise `TooLarge`. */
  renameVault(name: string): void {
    const text = toUtf8(name)
    this.#call(vault => vault.renameVault(text))
  }

  /**
   * Only checks what the user typed, before something that the core has no part in, such as another
   * storage. `WrongCredential` if it is wrong.
   */
  approve(approval: Approval): void {
    this.#approved(approval, (vault, credential, old) => vault.approve(credential, old))
  }

  /**
   * Changes the master password. The secret key stays. `WrongCredential` if the approval is wrong.
   * Hashes twice, because the new password is tried, and once more if a password approves it.
   *
   * Earlier copies on this device still open with the old one: see `rewriteCopy`.
   */
  changePassword(approval: Approval, password: Uint8Array, setting: HashSetting): void {
    bytes(password)
    this.#approved(approval, (vault, credential, old) => vault.changePassword(credential, old, password, setting))
  }

  /**
   * Makes a new recovery kit. The normal kit before it stops working. `WrongCredential` if the
   * approval is wrong.
   *
   * The client shows it only after it has confirmed that the vault is saved: before that, it opens
   * nothing. If the user did not confirm having it, the client makes a new one.
   *
   * Earlier copies on this device still open with the old one: see `rewriteCopy`.
   */
  newKit(approval: Approval, kind: KitKind): NewKit {
    return this.#approved(approval, (vault, credential, old) => vault.newKit(credential, old, kind))
  }

  // Entries with the extra lock. An open vault does not have the key for their secrets.

  /**
   * The key of the locked entries, for one action of the user. `WrongCredential` if the approval is
   * wrong. Hashes once if it is a password. The client calls `Lock.wipe` right after the action.
   */
  openLock(approval: Approval): Lock {
    const lock = this.#approved(approval, (vault, credential, old) => vault.openLock(credential, old))
    return new Lock(instanceOf(this), lock)
  }

  /**
   * The same, with what the passkey gave for the second input, and the `lock` of `sealForPasskey`.
   * `WrongCredential` for another passkey.
   */
  openLockWithPasskey(lockSecret: Uint8Array, sealed: Uint8Array): Lock {
    bytes(lockSecret)
    bytes(sealed)
    const lock = this.#call(vault => vault.openLockWithPasskey(lockSecret, sealed))
    return new Lock(instanceOf(this), lock)
  }

  /**
   * Puts the extra lock on an entry: its secrets, also the earlier ones, are encrypted once more. On
   * one that is locked already, it only does that with what another device has brought since.
   *
   * The client then calls `sealCopy` for every earlier copy that this device keeps, and deals with the
   * drafts of the entry. It says that backups, other devices that have not synced and storage can still
   * have the secrets without the lock. `NotAllowedForType` for an unknown type.
   */
  lockEntry(key: EntryLock): void {
    const entry = use(key)
    this.#call(vault => vault.lockEntry(entry))
  }

  /**
   * Takes the extra lock off for good. The secrets in use are plain again, as new versions, and the
   * earlier ones stay as they are. `NotAllowedForType` if there is no lock, and while a secret was
   * changed on two devices: the user picks a version first. `NeedsNewerVersion` while that is so in a
   * secret that this version does not know: only a newer y3p can end it, and the client says so.
   */
  unlockEntry(key: EntryLock): void {
    const entry = use(key)
    this.#call(vault => vault.unlockEntry(entry))
  }

  /** As `edit`, where that gives `Locked`: a new secret or another website for a locked entry. */
  editLocked(key: EntryLock, edits: readonly Edit[]): void {
    const vault = use(this)
    const entry = use(key)
    const instance = instanceOf(this)
    const all = rawEdits(instance, edits)
    instance.call(() => vault.editLocked(entry, all))
  }

  /** As `chooseVersion`, where that gives `Locked`. */
  chooseVersionLocked(key: EntryLock, field: HistoryField, pick: Stamp): void {
    const entry = use(key)
    const tick = uint64(pick.tick)
    const device = bytes(pick.device)
    this.#call(vault => vault.chooseVersionLocked(entry, field, tick, device))
  }

  /**
   * As `reveal`, also for sealed versions. One that does not open is `unreadable`, and the others are
   * there all the same.
   */
  revealLocked(key: EntryLock, field: HistoryField): RevealedVersion[] {
    const entry = use(key)
    return this.#call(vault => vault.revealLocked(entry, field))
  }

  /** As `code`, also for a sealed one. */
  codeLocked(key: EntryLock): OneTimeCode {
    const entry = use(key)
    return this.#call(vault => vault.codeLocked(entry))
  }

  /**
   * Encrypts the secrets of locked entries in an earlier copy of this vault too, or gives `null` if there
   * is nothing to do. The result is only for `openCopy`, as that of `rewriteCopy`.
   *
   * **If this fails, the client keeps the copy as it is**: it can be the only file that the user can still
   * open. It says that the copy has the secrets without the extra lock, and offers to delete it. That
   * includes `NeedsNewerVersion`, for a copy that this version cannot write again.
   */
  sealCopy(keys: readonly EntryLock[], file: Uint8Array): Bytes | null {
    bytes(file)
    const all = rawEntryLocks(instanceOf(this), keys)
    return this.#call(vault => vault.sealCopy(all, file))
  }

  /** The kit that works now, or `null` if there is none. */
  kit(): KitInfo | null {
    return this.#call(vault => vault.kit())
  }

  // Entries.

  /** Adds an entry with these values, and gives its id. */
  addEntry(kind: EntryType, edits: readonly Edit[]): Bytes {
    const vault = use(this)
    const instance = instanceOf(this)
    const all = rawEdits(instance, edits)
    return instance.call(() => vault.addEntry(kind, all))
  }

  /**
   * Says for each of these entries, for example from the file of another app, whether the vault has it
   * already, or whether it cannot be added. Changes nothing. The client shows that before it calls
   * `addEntries` with what the user chose.
   *
   * `ReadOnly` if this vault takes no edits. A value that has another type than TypeScript says, or text
   * that is not valid Unicode, is a mistake of the client: it gives `InvalidValue` for the whole list.
   */
  lookFor(entries: readonly NewEntry[]): Already[] {
    const vault = use(this)
    const instance = instanceOf(this)
    const all = rawNewEntries(instance, entries)
    return instance.call(() => vault.lookFor(all))
  }

  /**
   * Adds these entries in one change, all of them or none, and gives their ids in the same order. One
   * that the vault has already is added again, so the client calls `lookFor` first, and leaves out what
   * is `invalid`. Then `TooLarge` means that the file of the vault would be over 3 MiB: an upload has
   * room for 4. The client can wipe the secrets in the list afterwards.
   */
  addEntries(entries: readonly NewEntry[]): Bytes[] {
    const vault = use(this)
    const instance = instanceOf(this)
    const all = rawNewEntries(instance, entries)
    return instance.call(() => vault.addEntries(all))
  }

  /**
   * Writes these values of an entry, all of them or none. The client gives only what the user
   * changed: each one replaces what another device wrote in the meantime. An empty list gives
   * `InvalidValue`, and so do two edits of the same field or website.
   *
   * `Locked` for a new secret, another website or a wider one, if the entry has the extra lock:
   * `editLocked` does it.
   */
  edit(id: Uint8Array, edits: readonly Edit[]): void {
    const vault = use(this)
    const instance = instanceOf(this)
    bytes(id)
    const all = rawEdits(instance, edits)
    instance.call(() => vault.edit(id, all))
  }

  /**
   * Writes the value of the version `pick` again, as the newest one. Picking the current version
   * ends a conflict. `Locked` if the entry has the extra lock and this version has not.
   */
  chooseVersion(id: Uint8Array, field: HistoryField, pick: Stamp): void {
    bytes(id)
    const tick = uint64(pick.tick)
    const device = bytes(pick.device)
    this.#call(vault => vault.chooseVersion(id, field, tick, device))
  }

  /** Clears all replaced versions of a field for good. */
  clearHistory(id: Uint8Array, field: HistoryField): void {
    bytes(id)
    this.#call(vault => vault.clearHistory(id, field))
  }

  /** Puts an entry in the trash. */
  trash(id: Uint8Array): void {
    bytes(id)
    this.#call(vault => vault.trash(id))
  }

  /** Takes an entry out of the trash. */
  restore(id: Uint8Array): void {
    bytes(id)
    this.#call(vault => vault.restore(id))
  }

  /** Erases an entry that is in the trash, because the user wants it. */
  erase(id: Uint8Array): void {
    bytes(id)
    this.#call(vault => vault.erase(id))
  }

  /** All entries by ascending id, also those in the trash and of unknown types. */
  list(): EntrySummary[] {
    return this.#call(vault => vault.list())
  }

  /**
   * The versions of a secret field, newest first. Also of an entry in the trash. Those that are
   * sealed are `locked`, and `revealLocked` shows them: also earlier ones after the lock was taken off.
   */
  reveal(id: Uint8Array, field: HistoryField): RevealedVersion[] {
    bytes(id)
    return this.#call(vault => vault.reveal(id, field))
  }

  /** The one-time code of an entry now. `NotFound` if it is in the trash, and `Locked` if it is sealed. */
  code(id: Uint8Array): OneTimeCode {
    bytes(id)
    return this.#call(vault => vault.code(id))
  }

  // Passkeys of websites.

  /**
   * Makes a passkey for a website, always in a new entry of the type `password`. `edits` are the other
   * values of that entry: its name, account, icon and website. A passkey that the vault has for the
   * same account stays. **The client saves the vault before the website gets the answer.**
   *
   * `lock` only if the user has shown for this very request who they are. With it, or with
   * `openVaultVerifies`, the website is told that the user was verified. `Locked` without both if there
   * are inputs for `prf`. The new entry has no extra lock.
   *
   * `InvalidValue` if the RP ID and the origins do not fit, or a length is wrong.
   */
  createSitePasskey(edits: readonly Edit[], ceremony: Ceremony, user: SitePasskeyUser, lock?: Lock | null): { entry: Bytes, attestation: Attestation } {
    const vault = use(this)
    const instance = instanceOf(this)
    const userHandle = bytes(user.userHandle)
    const userName = toUtf8(user.userName)
    const displayName = toUtf8(user.displayName)
    return withLocks(instance, { here: lock }, locks => withCeremony(instance, ceremony, (request) => {
      const all = rawEdits(instance, edits)
      return instance.call(() => vault.createSitePasskey(all, request, userHandle, userName, displayName, locks))
    }))
  }

  /**
   * Signs in to a website with the passkey of an entry. Changes nothing, so it also works in a vault
   * that is read-only.
   *
   * `lock` as in `createSitePasskey`. `Locked` without one if the entry has the extra lock, or if there
   * are inputs for `prf` and no `openVaultVerifies`. `NotFound` if the entry has no passkey for this RP ID, or is in the trash.
   * `NeedsNewerVersion` for another algorithm than ES256. `InvalidContents` if the passkey cannot be
   * used, for example because somebody has changed what is readable of it.
   */
  signIn(entry: Uint8Array, ceremony: Ceremony, lock?: Lock | null): Assertion {
    bytes(entry)
    const vault = use(this)
    const instance = instanceOf(this)
    return withLocks(instance, { here: lock }, locks => withCeremony(instance, ceremony, request =>
      instance.call(() => vault.signIn(entry, request, locks))))
  }

  /**
   * The passkeys of these entries with their private keys, in the same order, for the export without
   * encryption. Nothing else gives those. Also from the trash, and from a vault that is read-only.
   * `WrongCredential` if the approval is wrong. Hashes once if a password approves it.
   *
   * The client wipes all of them as soon as the file is written.
   */
  exportSitePasskeys(approval: Approval, ids: readonly Uint8Array[]): ExportedSitePasskey[] {
    const entries = entryIds(ids)
    return this.#approved(approval, (vault, credential, old) => vault.exportSitePasskeys(credential, old, entries))
  }

  // Another copy of the vault.

  /**
   * Opens another copy of this vault to look at: a backup, an earlier copy on this device, or the old
   * vault of a removed device. It needs no password, also if the file is from before a new password or
   * kit. Changes nothing. `WrongPlace` for a file of another vault.
   *
   * The client calls `OtherCopy.wipe` when the user is done with it.
   */
  openCopy(file: Uint8Array): OtherCopy {
    bytes(file)
    return new OtherCopy(instanceOf(this), this.#call(vault => vault.openCopy(file)), this.#copies)
  }

  /**
   * This open vault as something that another one can be compared with: the old vault of this device,
   * after everything was copied into a new vault with other keys, and this device joined that one. The
   * client calls it on the old vault, and `compare` and `bringBack` on the new one.
   *
   * The client calls `OtherCopy.wipe` when the user is done with it. Locking the old vault wipes it too.
   */
  asCopy(): OtherCopy {
    return new OtherCopy(instanceOf(this), this.#call(vault => vault.asCopy()), this.#copies)
  }

  /**
   * Whether a file of this vault still opens with a master password or kit that was replaced here. The
   * client asks this of every file that a round has merged, and names the devices. `WrongPlace` for a
   * file of another vault.
   */
  oldSlots(file: Uint8Array): OldSlots {
    bytes(file)
    return this.#call(vault => vault.oldSlots(file))
  }

  /**
   * The entries of the copy that are not the same here, without secrets. Entries that only this vault
   * has are not listed.
   *
   * The client also tells the user what is not in this list, if they miss something:
   *
   * - another name, account, icon, expiry or website of an entry that is in the trash of the copy and
   *   is here too: of such an entry, only secrets that this vault does not have are listed;
   * - secrets that were replaced in the copy already: `OtherCopy.reveal` has them;
   * - what only a later version understands, if `OtherCopy.hasUnknownOutsideEntries`.
   *
   * `Locked` if a side has sealed values and `locks` no key for it. That an entry is locked is no
   * difference.
   */
  compare(copy: OtherCopy, locks: Locks = {}): Difference[] {
    const other = use(copy)
    return withLocks(instanceOf(this), locks, keys => this.#call(vault => vault.compare(other, keys)))
  }

  /**
   * Writes what the user picked as new edits, all or nothing. An entry that is in the trash or erased
   * here comes back.
   *
   * A secret that is replaced here stays as an earlier version. **A name, account, icon, expiry or
   * website has none**: so the client shows both values before. If `there.conflicts` of an entry is
   * not empty, it says that the newer value is in use now, and the other one an earlier version.
   *
   * What does not differ any more gives `NotFound`, for example after a change in another tab: the
   * client compares again. `NotAllowedForType` if `Difference.canTake` is `false`. `TooLarge` if the
   * vault would not fit into a file any more, or if more than 10 versions of one secret would be
   * written to an entry that is here, because then the one in use would be lost: the user picks less.
   *
   * What comes back into a locked entry is locked, and so is an entry that is locked in the copy.
   */
  bringBack(copy: OtherCopy, picks: readonly EntryPick[], locks: Locks = {}): void {
    const vault = use(this)
    const other = use(copy)
    const instance = instanceOf(this)
    withLocks(instance, locks, (keys) => {
      const all = rawPicks(instance, picks)
      instance.call(() => vault.bringBack(other, all, keys))
    })
  }

  /**
   * Writes an earlier copy of this vault again, so that it opens with the password and kit that the
   * vault has now, and not with the ones before.
   *
   * **After `changePassword` or `newKit`, the client does this for every copy that this device keeps**,
   * and saves them in the transaction that saves the vault. A copy for which it fails is deleted,
   * because the old password or kit still opens it: the client says so. Backups that left the device
   * stay as they are, so it also says that these still open with the old ones.
   *
   * **After a round with the report `passwordChanged` or `kitChanged`, it does the same**, but only when
   * the new password or kit has worked here, or the user has set another one. Until then, the saved file
   * from before the round stays as it is: it is the way back in for a user who does not know the new one.
   *
   * **The result is only for `openCopy`.** It is never exported, uploaded, merged, or saved as the
   * vault: other devices would take it for the file of a copied device.
   */
  rewriteCopy(file: Uint8Array): Bytes {
    bytes(file)
    return this.#call(vault => vault.rewriteCopy(file))
  }

  /**
   * What is in a file of this vault, for `changedSince`. The client makes it of the file that the user
   * got as a backup, once it knows that this worked, and saves it on this device. It has no names and
   * no secrets, but it says how many entries there are, and when each device last changed one.
   */
  markOf(file: Uint8Array): Bytes {
    bytes(file)
    return this.#call(vault => vault.markOf(file))
  }

  /**
   * What this vault has now that the file of this mark did not have. Entries in the trash and erased
   * ones do not count, because the backup lacks nothing of them. Neither do names of the vault and its
   * devices, or a new password or kit: the client remembers itself with which ones the backup opens.
   *
   * **After `asNewDevice` (see `ToSave`), the mark is no longer right**: a new secret of the other copy of
   * this device could be missing here. The client deletes the mark when it saves the vault with the new
   * id. Until the next backup, it says that it does not know how far the last one is behind.
   *
   * `NeedsNewerVersion` if a later version made the mark, and `InvalidValue` if it is none. Then the
   * client says that it does not know how far the backup is behind.
   */
  changedSince(mark: Uint8Array): ChangedSince {
    bytes(mark)
    return this.#call(vault => vault.changedSince(mark))
  }

  // Another vault.

  /**
   * Copies entries into another open vault: those with these ids, or all with `null`. They get new ids.
   * With `keepIds` they keep theirs: for copying everything into a new vault with new keys, so that the
   * two can be compared later (`asCopy`).
   * `trash` says whether entries in the trash go too. There they stay in the trash, with their date.
   * All of them are copied or none, except for those that this version does not understand: the client
   * names what is in `Copied.refused`, and says what is in `Copied.conflicts`. If this vault
   * `hasUnknownOutsideEntries`, it also says that something is only here, and to keep this vault.
   *
   * This vault does not change, and only the target needs saving. **To move entries, the client first
   * saves the target and confirms that.** Only then does it put the entries in the trash here: those in
   * `Copied.entries` that are not in the trash already (`trash` gives `NotFound` for those), never
   * `refused`. If that gives `SavedVaultChanged`, another tab may have changed one of them after it was
   * copied. The client then looks at the entry again before it goes on.
   *
   * Of each secret, at most 11 versions go along: first those that nothing replaced, then the newest.
   *
   * Locked entries stay locked, with the key of the target: so they need `locks` of both vaults, or the
   * call gives `Locked`. One with a secret that does not open is in `Copied.refused`.
   *
   * `ReadOnly` if the target takes no edits. `InvalidValue` if both are the same vault, also if one is
   * a restored backup, for an empty list, for the same id twice, or if the target knows an id that is
   * kept. `NotAllowedForType` for a given
   * entry in the trash if `trash` is `false`. `TooLarge` if the target would not fit into a file.
   */
  copyTo(target: Vault, ids: readonly Uint8Array[] | null, trash: boolean, keepIds: boolean, locks: Locks = {}): Copied {
    const vault = use(this)
    const other = use(target)
    // The core cannot take the same object twice, and would stop.
    if (vault === other)
      throw new Y3pError('InvalidValue')
    const picked = nullable(ids, entryIds)
    const withTrash = boolean(trash)
    const withIds = boolean(keepIds)
    const instance = instanceOf(this)
    return withLocks(instance, locks, keys =>
      instance.call(() => vault.copyTo(other, picked, withTrash, withIds, keys)))
  }

  // Devices.

  /** All devices in the vault, also removed ones, by ascending id. */
  devices(): DeviceInfo[] {
    return this.#call(vault => vault.devices())
  }

  /** Renames this device. At most 1 KiB, otherwise `TooLarge`. */
  renameDevice(name: string): void {
    const text = toUtf8(name)
    this.#call(vault => vault.renameDevice(text))
  }

  /**
   * Marks another device as removed.
   *
   * `stored` is the file of that device, which the client has just read from storage, or `null` if
   * storage says that there is none. If the download failed, the client tries again later.
   * `StorageChanged` if this vault does not have what is in the file: first the client runs a round
   * with it. If that is not complete, it does not remove the device. A file that cannot be read does
   * not stop the removal: then the client warns that the latest changes of that device may be missing.
   *
   * What the device uploads after that is not merged any more, and perhaps the device never comes
   * back. So after this vault is uploaded, the client reads storage once more, and runs a round. If
   * that reports `removedDeviceChanged`, it asks the user (`Answers.mergeRemoved`).
   * It does not remove the device again for that: then removals in that file would count.
   */
  removeDevice(device: Uint8Array, stored: Uint8Array | null): void {
    bytes(device)
    const file = storedFile(stored)
    this.#call(vault => vault.removeDevice(device, file))
  }

  /**
   * Whether another device removed this one. Then this vault is only shown and exported: every edit
   * gives `ReadOnly`, but what was edited before can still be saved. The client offers to join as a
   * new device (`Core.join`), beside this vault.
   */
  isRemoved(): boolean {
    return this.#call(vault => vault.isRemoved())
  }

  /**
   * Encrypts something that only this device may keep, to save it beside the vault: the login for its
   * storage, or what the user typed into a form and has not saved. `device` is the id that this device
   * has now. When it gets a new one, the client opens each with the old id, and seals it with the new
   * one: see `ToSave`.
   */
  sealLocal(device: Uint8Array, purpose: LocalPurpose, plain: Uint8Array): Bytes {
    bytes(device)
    bytes(plain)
    return this.#call(vault => vault.sealLocal(device, purpose, plain))
  }

  /**
   * The reverse of `sealLocal`. Anything else, and any other vault, device or purpose, gives
   * `Damaged`.
   */
  openLocal(device: Uint8Array, purpose: LocalPurpose, sealed: Uint8Array): Bytes {
    bytes(device)
    bytes(sealed)
    return this.#call(vault => vault.openLocal(device, purpose, sealed))
  }

  // Rounds.

  /**
   * Prepares merging the files that the client read from storage, and changes nothing in the vault.
   * Then the client calls `finishRound` or `stopRound`, always one of them. If it cannot, it calls
   * `Round.wipe`.
   *
   * `files` has at most one file for each device. If downloading one fails, it is left out.
   * `listed` are all devices that have a file in storage, also those whose file is left out, or
   * `null` if the client does not know them.
   *
   * The client holds the upload lock from reading storage until the result is saved. When a round
   * asks, or waits because another one has asked, the client lets go of the lock, and starts again
   * from reading storage: see `Answers`. The round takes the answers, also if this fails.
   */
  prepareRound(files: readonly StoredFile[], listed: readonly Uint8Array[] | null, answers?: Answers | null): Round {
    const vault = use(this)
    const instance = instanceOf(this)
    const ids = optional(listed, deviceIds)
    const all = rawFiles(instance, files)
    const given = optional(answers, take)
    return new Round(instance, instance.call(() => vault.prepareRound(all, ids, given)), this.#rounds)
  }

  /**
   * Applies a round. If it is complete, this merges the files. In every other case it does the same
   * as `stopRound`. `saved` is what is saved now: see `Saved`.
   *
   * `InvalidValue` if the vault changed since the round was prepared. After that, and after
   * `SavedVaultChanged`, the round is over too: the client prepares it again, with the answers from
   * `Round.takeAnswers`.
   */
  finishRound(round: Round, saved: Saved | null): ToSave {
    return this.#applyRound(round, saved, 'finishRound')
  }

  /**
   * Applies only what a round leaves behind when it does not get to its end: that this device was
   * removed, and what the round found out about its uploads.
   *
   * For a round that asks and one that was refused, and for a complete one that has to wait because
   * another round of this vault has an open question. The errors are those of `finishRound`.
   */
  stopRound(round: Round, saved: Saved | null): ToSave {
    return this.#applyRound(round, saved, 'stopRound')
  }

  #applyRound(round: Round, saved: Saved | null, how: 'finishRound' | 'stopRound'): ToSave {
    const vault = use(this)
    const instance = instanceOf(this)
    const prepared = use(round)
    const found = optional(saved, saved => rawSaved(instance, saved))
    try {
      return instance.call(() => vault[how](prepared, found))
    }
    finally {
      endRound(round)
    }
  }

  // Uploads. The client holds the upload lock from reading its own file in storage until the upload
  // is marked as finished.

  /** Whether the contents differ from the last upload that finished. */
  needsUpload(): UploadNeed {
    return this.#call(vault => vault.needsUpload())
  }

  /**
   * Step 1 of an upload: looks at this device's own file, which the client has just read from
   * storage again. `null` if storage says that there is none. If the download failed, the client
   * does not call this, because nobody knows what the upload would overwrite.
   */
  checkBeforeUpload(stored: Uint8Array | null): UploadCheck {
    const file = storedFile(stored)
    const check = this.#call(vault => vault.checkBeforeUpload(file))
    return check.type === 'continue'
      ? {
          type: check.type,
          ready: new ReadyUpload(instanceOf(this), check.ready),
        }
      : check
  }

  /**
   * Step 2 of an upload, *started*: right before the client uploads the saved file. Uses up
   * `ready`, also if this fails.
   */
  uploadStarted(saved: Saved, ready: ReadyUpload): UploadStart {
    const vault = use(this)
    const instance = instanceOf(this)
    const checked = take(ready)
    const found = rawSaved(instance, saved)
    const start = instance.call(() => vault.uploadStarted(found, checked))
    if (start.type !== 'upload')
      return start
    return {
      ...start,
      upload: new StartedUpload(instance, start.upload),
    }
  }

  /**
   * Step 4 of an upload, *finished*: storage has the file now. Gives the state to save beside it, or
   * `null` if another file was saved meanwhile. Then nothing changed, and that one still needs an
   * upload.
   *
   * After `SavedVaultChanged`, the client unlocks what is saved, and calls this on that vault with
   * the same `upload`.
   */
  uploadFinished(saved: Saved, upload: StartedUpload): SavedState | null {
    const vault = use(this)
    const instance = instanceOf(this)
    const started = use(upload)
    const found = rawSaved(instance, saved)
    return instance.call(() => vault.uploadFinished(found, started))
  }

  /**
   * Marks the saved file as started, because the user gets a copy of it: a backup. The client saves
   * the state in the same transaction, before it gives the copy away. The copy has only what is
   * saved. For a vault that is locked or read-only there is `Core.exported`.
   */
  exportStarted(saved: Saved): SavedState {
    const vault = use(this)
    const instance = instanceOf(this)
    const found = rawSaved(instance, saved)
    return instance.call(() => vault.exportStarted(found))
  }

  // Codes for other devices.

  /**
   * Makes a pairing code, with which a new device can join, and the password for it. The client
   * uploads first if that is needed, then reads the file of this device from storage again:
   * `stored`. `StorageChanged` if that is not the file whose upload finished last, and
   * `WrongCredential` if the approval is wrong.
   */
  pairing(approval: Approval, stored: Uint8Array, storage: Storage): CodeWithPassword {
    const instance = instanceOf(this)
    bytes(stored)
    return this.#approved(approval, (vault, credential, old, login) => vault.pairing(credential, old, stored, login), () => rawStorage(instance, storage))
  }

  /**
   * Makes a code that tells the other devices of the user about a new login for the storage. Only
   * this vault can read it. `WrongCredential` if the approval is wrong.
   */
  writeStorageUpdate(approval: Approval, storage: Storage): CodeWithPassword {
    const instance = instanceOf(this)
    return this.#approved(approval, (vault, credential, old, login) => vault.writeStorageUpdate(credential, old, login), () => rawStorage(instance, storage))
  }

  /**
   * Reads a storage update code for this vault. One for another vault gives `WrongCredential`, as a
   * wrong password does.
   */
  readStorageUpdate(code: Uint8Array, password: Uint8Array): Storage {
    bytes(code)
    bytes(password)
    return this.#call(vault => vault.readStorageUpdate(code, password))
  }
}

/**
 * A prepared round, for the vault that it was prepared from. It has all contents of the merged vault,
 * and stays in memory until the first of these:
 *
 * - `Vault.finishRound` or `Vault.stopRound`, also if they refuse it. Its reports, outcome and answers
 *   can still be read, but it cannot be applied again.
 * - `wipe`, or `Vault.lock`.
 */
export class Round extends Handle<raw.Round> {
  /** The rounds of its vault that still hold contents. */
  readonly #open: Set<Round>
  /** What can still be read when it is over. */
  #left: { reports: Report[], outcome: RoundOutcome, answers: Answers | null } | undefined

  static {
    endRound = round => round.#end()
  }

  /** @internal */
  constructor(instance: Instance, raw: raw.Round, open: Set<Round>) {
    super(instance, raw)
    this.#open = open.add(this)
  }

  #call<T>(run: (round: raw.Round) => T): T {
    const round = use(this)
    return instanceOf(this).call(() => run(round))
  }

  /**
   * What the user should know, each once, in an order that has no meaning. The client shows it after
   * `Vault.finishRound` or `Vault.stopRound`: what the round would change is not in it any more if the
   * round was stopped or refused.
   */
  reports(): Report[] {
    return this.#left?.reports ?? this.#call(round => round.reports())
  }

  outcome(): RoundOutcome {
    return this.#left?.outcome ?? this.#call(round => round.outcome())
  }

  /**
   * Gives back the answers that this round was prepared with, for the next one. Only once, and only
   * if the outcome is `ask` or `tooLargeToKeep`, if `stopRound` stopped a complete round, or if that
   * call or `finishRound` gave an error. Otherwise this is `null`, because the question is over.
   */
  takeAnswers(): Answers | null {
    if (this.#left) {
      const { answers } = this.#left
      this.#left.answers = null
      return answers
    }
    const answers = this.#call(round => round.takeAnswers())
    return answers
      ? new Answers(instanceOf(this), answers)
      : null
  }

  /** Wipes a round that the client neither finishes nor stops. Every later call gives `HandleUsed`. */
  wipe(): void {
    this.#open.delete(this)
    this.#left = undefined
    release(this)
  }

  /** The vault finished, stopped or refused it. */
  #end(): void {
    if (instanceOf(this).hasStopped)
      return
    const left = {
      reports: this.reports(),
      outcome: this.outcome(),
      answers: this.takeAnswers(),
    }
    this.wipe()
    this.#left = left
  }
}

/**
 * What the user has answered so far. The client starts a round without answers, except if the one
 * before it reported that a removed device has changed: then it gets new ones from
 * `Core.newAnswers`. When the round asks, the client takes them from it, adds the new answer, reads
 * storage again, and prepares the round with them. If the user gives up, it drops them. They hold only
 * ids, and nothing wipes them: they stay in memory until the browser collects them as garbage.
 *
 * Meanwhile every other round of this vault waits when it is prepared, for example in another tab:
 * the client gives it to `Vault.stopRound`, and starts again when the question is gone.
 */
export class Answers extends Handle<raw.Answers> {
  /** Adds the answer for the entries that were shown. It replaces an earlier one for the same entry. */
  add(shown: readonly RemovedEntry[], answer: Answer): void {
    const answers = use(this)
    shown.forEach(({ id }) => bytes(id))
    instanceOf(this).call(() => {
      shown.forEach(({ id, removal }) => answers.add(id, removal, answer))
    })
  }

  /**
   * Merges the file of this device although it is newer than the removal of the device: the answer to
   * the report `removedDeviceChanged`, if the user trusts the device.
   */
  mergeRemoved(device: Uint8Array): void {
    const answers = use(this)
    bytes(device)
    instanceOf(this).call(() => answers.mergeRemoved(device))
  }
}

/**
 * Shows that the own file in storage was looked at, for one upload of the file that was saved then.
 * Only `Vault.checkBeforeUpload` gives it.
 *
 * Like the other two handles of an upload, it holds only the fingerprint of that file. So nothing
 * wipes it, and it stays in memory until the browser collects it as garbage.
 */
export class ReadyUpload extends Handle<raw.ReadyUpload> {
  declare protected readonly brand: 'ReadyUpload'
}

/** An upload that was marked as started. */
export class StartedUpload extends Handle<raw.StartedUpload> {
  declare protected readonly brand: 'StartedUpload'
}

/**
 * What a new device needs to join a vault, except the master password. The secret key in it does not
 * leave the core: give this as the `secretKey` of a credential.
 *
 * It holds that key and the login for the storage, and belongs to no vault. It stays in memory until
 * `Core.join` succeeds with it, which uses it up, or until `wipe`. So the client reads the login
 * before it joins, and calls `wipe` if the user gives up.
 */
export class Pairing extends Handle<raw.Pairing> {
  #call<T>(run: (pairing: raw.Pairing) => T): T {
    const pairing = use(this)
    return instanceOf(this).call(() => run(pairing))
  }

  /** The id of the vault. */
  vault(): Bytes {
    return this.#call(pairing => pairing.vault())
  }

  /** Where its files are. */
  storage(): Storage {
    return this.#call(pairing => pairing.storage())
  }

  /** Wipes it from the memory of the core. Every later call gives `HandleUsed`. */
  wipe(): void {
    release(this)
  }
}

/**
 * A vault on a new device. It exists only in memory: as after `Core.createVault`, the client reads
 * what is saved in its place, calls `Vault.seal` with that, saves the result together with the
 * secret key, and calls `Vault.confirmSaved`. Only then does it say that it worked.
 *
 * Nothing may be saved there yet. If another tab was faster, `seal` gives `SavedVaultChanged`, and
 * the client locks this vault and opens the one of that tab instead.
 */
export interface NewDevice {
  vault: Vault
  /** `Vault.secretKey`, which the device needs for every later unlock with the master password. */
  secretKey: Bytes
  reports: Report[]
  /**
   * The devices that were removed in the backup. A backup takes these removals back, and only a round
   * with storage can bring them again. So the client names these devices once the vault is restored.
   * Empty after joining.
   */
  notRemoved: Bytes[]
}
