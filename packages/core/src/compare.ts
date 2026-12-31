import type * as raw from '../pkg/core.js'
import type { Instance } from './instance'
import type { EntryLock, Locks } from './lock'
import type { Copied, EntrySummary, HistoryField, RevealedVersion } from './types'
import type { Vault } from './vault'
import { Handle, instanceOf, release, use } from './handle'
import { boolean, bytes, entryIds, nullable, withLocks } from './input'

/**
 * Another copy of an open vault, opened to look at: a backup, an earlier copy on this device, or the
 * old vault of a removed device. `Vault.openCopy` gives it, and `Core.openBackup` for a backup of any
 * vault.
 *
 * It holds secrets. `wipe` wipes it, and so does `Vault.lock` of the vault that opened it.
 */
export class OtherCopy extends Handle<raw.OtherCopy> {
  /** The copies that the vault that opened it still has to wipe. */
  readonly #open: Set<OtherCopy>

  /** @internal */
  constructor(instance: Instance, raw: raw.OtherCopy, open = new Set<OtherCopy>()) {
    super(instance, raw)
    this.#open = open.add(this)
  }

  #call<T>(run: (copy: raw.OtherCopy) => T): T {
    const copy = use(this)
    return instanceOf(this).call(() => run(copy))
  }

  /** The name of its vault. Empty if there is none. */
  name(): string {
    return this.#call(copy => copy.name())
  }

  /** All its entries by ascending id, also those in the trash and of unknown types. */
  list(): EntrySummary[] {
    return this.#call(copy => copy.list())
  }

  /**
   * Copies entries into an open vault, as `Vault.copyTo` does: for turning a backup into a separate
   * vault. `InvalidValue` for the vault that this is a copy of: `Vault.bringBack` is for that. If this
   * needs a newer version, nothing is copied, and `Copied.refused` has all of them.
   */
  copyTo(target: Vault, ids: readonly Uint8Array[] | null, trash: boolean, keepIds: boolean, locks: Locks = {}): Copied {
    const other = use(target)
    const picked = nullable(ids, entryIds)
    const withTrash = boolean(trash)
    const withIds = boolean(keepIds)
    return withLocks(instanceOf(this), locks, keys =>
      this.#call(copy => copy.copyTo(other, picked, withTrash, withIds, keys)))
  }

  /** About when it was made, by the clock of its device. `null` if that never looked right. */
  dateMs(): bigint | null {
    return this.#call(copy => copy.dateMs())
  }

  /**
   * Whether only a later version understands all of it. Then nothing can be taken, and it can hold
   * something that `Vault.compare` does not list. The client says so, and suggests updating.
   */
  needsNewerVersion(): boolean {
    return this.#call(copy => copy.needsNewerVersion())
  }

  /**
   * Whether it holds something outside of its entries that this version does not know, as
   * `Vault.hasUnknownOutsideEntries`. Also `true` if it needs a newer version. The client then says
   * that the copy can have something that `Vault.compare` does not list and `copyTo` does not copy.
   */
  hasUnknownOutsideEntries(): boolean {
    return this.#call(copy => copy.hasUnknownOutsideEntries())
  }

  /** The versions of a secret field in the copy, newest first. Those that are sealed are `locked`. */
  reveal(id: Uint8Array, field: HistoryField): RevealedVersion[] {
    bytes(id)
    return this.#call(copy => copy.reveal(id, field))
  }

  /** The same with the key of the entry, also for one that is not locked. */
  revealLocked(key: EntryLock, field: HistoryField): RevealedVersion[] {
    const entry = use(key)
    return this.#call(copy => copy.revealLocked(entry, field))
  }

  /** Wipes it from the memory of the core. Every later call gives `HandleUsed`. */
  wipe(): void {
    this.#open.delete(this)
    release(this)
  }
}
