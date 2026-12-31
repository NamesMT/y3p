import type { Edit, EntryLock, EntrySummary, ExportedSitePasskey, HistoryField, Lock, RevealedVersion, Vault } from '@y3p/core'
import type { Source } from './entries'
import { VaultError, wipe } from './protocol'

// The keys of the extra lock: `spec/lock.md`. Only the worker has them, from the moment when the user gives the master
// password, the kit or the passkey for one action until that is over. Nothing here is ever saved or sent.

/** With its private key, only for the unencrypted JSON export */
export type ExportedPasskey = Extract<ExportedSitePasskey, { type: 'passkey' }>

/** By the id of the entry. `null` for one that cannot be used. */
export type ExportedPasskeys = Record<string, ExportedPasskey | null>

/** The keys that are held for one vault. */
export class Keys {
  #all: Lock | null = null
  #passkeys: ExportedPasskeys = {}
  /** From `#all`, made when they are needed */
  readonly #ofAll = new Map<string, EntryLock>()
  readonly #ofOne = new Map<string, EntryLock>()

  get all(): Lock | null {
    return this.#all
  }

  /** `null` without a key for this entry, which `id` names in hex. */
  entry(id: string): EntryLock | null {
    const held = this.#ofOne.get(id) ?? this.#ofAll.get(id)
    if (held || !this.#all)
      return held ?? null
    const key = this.#all.entry(Uint8Array.fromHex(id))
    this.#ofAll.set(id, key)
    return key
  }

  /** For one entry. The key for all others is wiped. */
  holdEntry(id: string, lock: Lock): void {
    try {
      const key = lock.entry(Uint8Array.fromHex(id))
      this.dropEntry(id)
      this.#ofOne.set(id, key)
    }
    finally {
      lock.wipe()
    }
  }

  forExport(id: string): ExportedPasskey | null | undefined {
    return this.#passkeys[id]
  }

  holdAll(lock: Lock, passkeys: ExportedPasskeys = {}): void {
    this.dropAll()
    this.#all = lock
    this.#passkeys = passkeys
  }

  dropEntry(id: string): void {
    this.#ofOne.get(id)?.wipe()
    this.#ofOne.delete(id)
  }

  /** Those of single entries stay, for the forms that are open. */
  dropAll(): void {
    this.#ofAll.forEach(key => key.wipe())
    this.#ofAll.clear()
    this.#all?.wipe()
    this.#all = null
    wipe(this.#passkeys)
    this.#passkeys = {}
  }

  wipe(): void {
    this.dropAll()
    this.#ofOne.forEach(key => key.wipe())
    this.#ofOne.clear()
  }
}

/** By the vault or copy that they open. A vault that is opened again gets those that are held. */
const held = new WeakMap<Source, Keys>()

export function giveKeys(source: Source, keys: Keys): void {
  held.set(source, keys)
}

/** Only the worker holds these bytes, until the user saves or leaves. */
export const passkeyForExport = (vault: Vault, id: string) => held.get(vault)?.forExport(id)

/** For a copy of the same vault, which has the same key */
export function shareKeys(source: Source, copy: Source): void {
  const keys = held.get(source)
  if (keys)
    held.set(copy, keys)
}

/** `null` if the user has not given the key for all entries. */
export const lockOf = (source: Source): Lock | null => held.get(source)?.all ?? null

/** `null` if the user has not given the key for this entry. */
export const keyOf = (source: Source, id: string): EntryLock | null => held.get(source)?.entry(id) ?? null

export function neededKey(source: Source, id: string): EntryLock {
  const key = keyOf(source, id)
  if (!key)
    throw new VaultError('Locked')
  return key
}

/** Also of an entry that only looks as if it had no lock */
export const isLocked = ({ locked, sealed }: EntrySummary): boolean => locked || sealed.length > 0

/** The versions of a secret, newest first. `Locked` if one of them needs a key that is not held. */
export function reveal(source: Source, id: string, field: HistoryField): RevealedVersion[] {
  const versions = revealSome(source, id, field)
  if (versions.some(({ locked }) => locked))
    throw new VaultError('Locked')
  return versions
}

/** The same, but those that need a key that is not held are `locked`, and `valueOf` refuses them. */
export function revealSome(source: Source, id: string, field: HistoryField): RevealedVersion[] {
  const key = keyOf(source, id)
  return key
    ? source.revealLocked(key, field)
    : source.reveal(Uint8Array.fromHex(id), field)
}

/** `Locked` if the entry has the extra lock, these edits need its key, and that is not held. */
export function editEntry(vault: Vault, id: string, edits: Edit[]): void {
  const key = keyOf(vault, id)
  if (key)
    vault.editLocked(key, edits)
  else
    vault.edit(Uint8Array.fromHex(id), edits)
}

/** Its value. `Locked` without the key that it needs, and `Damaged` if it has the extra lock and does not open. */
export function valueOf(version: RevealedVersion): string {
  if (version.locked)
    throw new VaultError('Locked')
  if (version.unreadable)
    throw new VaultError('Damaged')
  return version.value
}
