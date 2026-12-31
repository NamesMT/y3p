import type * as raw from '../pkg/core.js'
import type { Bytes } from './types'
import { Handle, instanceOf, release, use } from './handle'
import { bytes } from './input'

/**
 * The key of the extra lock of a vault, which opens all its locked entries. `Vault.openLock` gives it
 * after the user has shown the master password, the kit or the passkey, for one action.
 *
 * **The client calls `wipe` when that action is over, and before it locks the vault**: `Vault.lock` does
 * not know it. It works for every `Vault` with the same id and the same vault key.
 */
export class Lock extends Handle<raw.Lock> {
  /** The key of one entry alone. It works on after this one is wiped. */
  entry(id: Uint8Array): EntryLock {
    bytes(id)
    const lock = use(this)
    const instance = instanceOf(this)
    return new EntryLock(instance, instance.call(() => lock.entry(id)))
  }

  /** Wipes it from the memory of the core. Every later call gives `HandleUsed`. */
  wipe(): void {
    release(this)
  }
}

/**
 * The key of one locked entry, for a form that the user has open. It opens nothing of other entries.
 *
 * **The client calls `wipe` when the form is closed, and before it locks the vault**, as for `Lock`.
 */
export class EntryLock extends Handle<raw.EntryLock> {
  /**
   * Encrypts what the user typed into the entry and has not saved. The client seals the result with
   * `Vault.sealLocal` before it stores it.
   */
  sealDraft(plain: Uint8Array): Bytes {
    bytes(plain)
    const key = use(this)
    return instanceOf(this).call(() => key.sealDraft(plain))
  }

  /** The reverse of `sealDraft`. `Damaged` for anything else, and for the draft of another entry. */
  openDraft(sealed: Uint8Array): Bytes {
    bytes(sealed)
    const key = use(this)
    return instanceOf(this).call(() => key.openDraft(sealed))
  }

  /** Wipes it from the memory of the core. Every later call gives `HandleUsed`. */
  wipe(): void {
    release(this)
  }
}

/**
 * The keys for a call that looks into two vaults, or two copies of one. Only a side with sealed values
 * needs one, or with locked entries that something is written to: otherwise the call gives `Locked`.
 */
export interface Locks {
  /** Of the vault or copy on which the method is called. */
  here?: Lock | null
  /**
   * Of the other one. For what `Vault.openCopy` opened it is the same. A file that was opened with its own
   * password can be a forged one with the id of this vault, so its key never fits here: `WrongPlace`.
   */
  there?: Lock | null
}
