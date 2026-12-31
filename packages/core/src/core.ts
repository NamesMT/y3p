import type { Instance } from './instance'
import type {
  Bytes,
  ClockReport,
  Credential,
  FileIds,
  Grid,
  HashSetting,
  KitKind,
  NewKit,
  Restored,
  Saved,
  SavedState,
  StoredFile,
} from './types'
import type { NewDevice } from './vault'
import * as raw from '../pkg/core.js'
import { OtherCopy } from './compare'
import { Handle, release, use } from './handle'
import { bytes, deviceIds, nullable, optional, rawClock, rawFiles, rawSaved, withCredential } from './input'
import { loadInstance } from './instance'
import { Lock } from './lock'
import { toUtf8 } from './text'
import { Answers, Pairing, Vault } from './vault'

/** What the user chooses for a new vault. */
export interface NewVault {
  /** The master password: at least 4 characters, in UTF-8. See `toUtf8`. */
  password: Uint8Array
  setting: HashSetting
  vaultName: string
  deviceName: string
  /** The recovery kit to make, or `null` for none. */
  kit: KitKind | null
  clock: ClockReport
}

export interface Unlock {
  /** What is saved for this device. */
  saved: Saved
  /** The ids under which the client found it. */
  vaultId: Uint8Array
  deviceId: Uint8Array
  credential: Credential
  clock: ClockReport
}

/** What a new device needs to join a synced vault. */
export interface Join {
  vaultId: Uint8Array
  /**
   * The id that this device will have, if the client had to tell the storage before: 8 random bytes.
   * `null` for a new one. `InvalidValue` if it is known in the vault or in storage.
   */
  deviceId: Uint8Array | null
  /** Every file in storage that could be downloaded, at most one for each device. */
  files: readonly StoredFile[]
  /** The devices that have a file in storage, or `null` if the client does not know them. */
  listed: readonly Uint8Array[] | null
  credential: Credential
  deviceName: string
  /**
   * If the user has a pairing code. It must be for the same vault. Joining uses it up, also one
   * that is only the `secretKey` of the credential. After an error it can be used again.
   */
  pairing: Pairing | null
  clock: ClockReport
}

export interface OpenBackup {
  file: Uint8Array
  credential: Credential
}

export interface RestoreBackup {
  file: Uint8Array
  credential: Credential
  deviceName: string
  clock: ClockReport
}

export interface OpenWithPasskey {
  vaultId: Uint8Array
  /** The 32 bytes that the passkey gave */
  secret: Uint8Array
  sealed: Uint8Array
}

/** The vault core, ready to use. Get it with `loadCore`. */
export class Core {
  readonly #instance: Instance

  /** @internal */
  constructor(instance: Instance) {
    this.#instance = instance
  }

  /**
   * Makes a new vault. It exists only in memory: the client seals and saves it once, also with
   * entries that are added before that. Gives the recovery kit to print, if one was wanted: the
   * client shows it only after it has confirmed that the vault is saved, because before that it opens
   * nothing. The client also saves `Vault.secretKey`.
   *
   * Hashes the password twice, because it tries it.
   */
  createVault(options: NewVault): { vault: Vault, kit: NewKit | null } {
    const { setting } = options
    const password = bytes(options.password)
    const vaultName = toUtf8(options.vaultName)
    const deviceName = toUtf8(options.deviceName)
    const kind = options.kit ?? undefined
    const clock = rawClock(this.#instance, options.clock)
    const { vault, kit } = this.#instance.call(() =>
      raw.Vault.create(password, setting, vaultName, deviceName, kind, clock))
    return {
      vault: new Vault(this.#instance, vault),
      kit,
    }
  }

  /**
   * Opens the saved vault of this device.
   *
   * A file for a later version opens read-only, if this one can show it.
   */
  unlock(options: Unlock): Vault {
    const vaultId = bytes(options.vaultId)
    const deviceId = bytes(options.deviceId)
    const instance = this.#instance
    return withCredential(instance, options.credential, (credential) => {
      const clock = rawClock(instance, options.clock)
      const saved = rawSaved(instance, options.saved)
      return new Vault(instance, instance.call(() =>
        raw.Vault.unlock(saved, vaultId, deviceId, credential, clock)))
    })
  }

  /**
   * Joins a synced vault as a new device. See `NewDevice` for what to do with it.
   *
   * `WrongCredential` also if the credential opens only an older file: the master password or the kit
   * was changed since. `StorageChanged` if nothing opens and no file fits the pairing code: the
   * credential can be right. Hashes the password at most 17 times.
   *
   * With a `sessionKey` as the credential, nobody has typed a password or a kit, so no report says
   * that they were changed. The client then does what the report `passwordChanged` says.
   */
  join(options: Join): NewDevice {
    const vaultId = bytes(options.vaultId)
    const deviceId = nullable(options.deviceId, bytes)
    const deviceName = toUtf8(options.deviceName)
    const listed = optional(options.listed, deviceIds)
    const pairing = optional(options.pairing, use)
    const instance = this.#instance
    const { vault, ...rest } = withCredential(instance, options.credential, (credential) => {
      const clock = rawClock(instance, options.clock)
      const files = rawFiles(instance, options.files)
      return instance.call(() =>
        raw.Vault.join(vaultId, deviceId, files, listed, credential, deviceName, pairing?.share(), clock))
    })
    if (options.pairing)
      release(options.pairing)
    if (options.credential.type === 'password' && options.credential.secretKey instanceof Handle)
      release(options.credential.secretKey)
    return {
      ...rest,
      vault: new Vault(instance, vault),
    }
  }

  /**
   * Opens a backup to look at, of any vault. This makes no new device and saves nothing, so it also
   * works for a backup that `restoreBackup` refuses with `TooLarge`, and after a restored vault could
   * not be sealed. The errors are otherwise the same.
   *
   * The client shows its entries (`OtherCopy.list` and `reveal`), and copies those that the user picks
   * into another vault (`OtherCopy.copyTo`). If the vault of the backup is open, it can compare the two
   * (`Vault.compare`), as after `Vault.openCopy`, which needs no credential.
   *
   * The client calls `OtherCopy.wipe` when the user is done with it: no vault does that.
   */
  openBackup(options: OpenBackup): OtherCopy {
    const file = bytes(options.file)
    const instance = this.#instance
    return withCredential(instance, options.credential, credential =>
      new OtherCopy(instance, instance.call(() => raw.OtherCopy.open(file, credential))))
  }

  /**
   * The key of the locked entries in a file of any vault, such as a backup that is only shown. For an open
   * vault, `Vault.openLock` does it. `WrongCredential` for a `sessionKey`.
   */
  openLock(options: OpenBackup): Lock {
    const file = bytes(options.file)
    const instance = this.#instance
    return withCredential(instance, options.credential, credential =>
      new Lock(instance, instance.call(() => raw.openLockOf(file, credential))))
  }

  /**
   * Restores a backup on a device that does not have the vault. See `NewDevice` for what to do with the
   * result.
   *
   * **If the vault is there, also that of a removed device, the client never saves the result.** The
   * user picks values from the backup instead (`Vault.openCopy`), or turns it into a separate vault
   * (`openBackup` and `OtherCopy.copyTo`).
   *
   * `TooLarge` if no file has room for the new device too, and the same when the result is sealed for
   * the first time. The client then shows the backup with `openBackup`.
   */
  restoreBackup(options: RestoreBackup): Restored {
    const file = bytes(options.file)
    const deviceName = toUtf8(options.deviceName)
    const instance = this.#instance
    const restored = withCredential(instance, options.credential, (credential) => {
      const clock = rawClock(instance, options.clock)
      return instance.call(() => raw.Vault.restoreBackup(file, credential, deviceName, clock))
    })
    return {
      ...restored,
      vault: new Vault(instance, restored.vault),
    }
  }

  /** Checks a kit code that the user typed, and gives its kind. `TypingMistake` if it is wrong. */
  readKit(code: Uint8Array): KitKind {
    bytes(code)
    return this.#instance.call(() => raw.kitKind(code))
  }

  /**
   * Draws a kit code as a QR code, which holds only that code. The client shows it only together with
   * the kit, dark on light with a border, and says not to scan it with other apps, because some send
   * what they read to a search engine. `TypingMistake` if the code is wrong.
   */
  drawKit(code: Uint8Array): Grid {
    bytes(code)
    return this.#instance.call(() => raw.drawKit(code))
  }

  /**
   * Reads the setup key of a one-time code as websites show it, for the `secret` of an edit: base32
   * in any case, with or without spaces, hyphens and `=`. `TypingMistake` if it has another character
   * or cannot have this length, `InvalidValue` if it is empty or over 128 bytes. The client wipes
   * the result afterwards.
   */
  readSetupKey(text: Uint8Array): Bytes {
    bytes(text)
    return this.#instance.call(() => raw.setupKey(text))
  }

  /**
   * The reverse of `Vault.sealForPasskey`. Gives the `sessionKey` that opens the vault. `WrongCredential`
   * if it was sealed for another passkey or another vault.
   */
  openWithPasskey(options: OpenWithPasskey): Bytes {
    const vaultId = bytes(options.vaultId)
    const secret = bytes(options.secret)
    const sealed = bytes(options.sealed)
    return this.#instance.call(() => raw.openWithPasskey(vaultId, secret, sealed))
  }

  /**
   * Says of which vault and device a file is, without opening it: for example whether a backup is of
   * a vault that this device has. Anybody can write that into a file, so it is only a hint until the
   * file was opened. The client decides nothing by it that cannot be undone.
   */
  readIds(file: Uint8Array): FileIds {
    bytes(file)
    return this.#instance.call(() => raw.fileIds(file))
  }

  /**
   * Reads a pairing code, on the device that wants to join. What is in it stays in memory until
   * `join` succeeds with it, or `Pairing.wipe`: no vault wipes it.
   */
  readPairing(code: Uint8Array, password: Uint8Array): Pairing {
    bytes(code)
    bytes(password)
    return new Pairing(this.#instance, this.#instance.call(() => raw.Pairing.read(code, password)))
  }

  /** No answers yet, for a round that the client starts with one: see `Answers.mergeRemoved`. */
  newAnswers(): Answers {
    return new Answers(this.#instance, this.#instance.call(() => raw.Answers.create()))
  }

  /**
   * The state to save beside this file before the user gets a copy of it, a backup. The client saves
   * it in the transaction in which it read `saved`.
   *
   * Only for a vault that is locked or open read-only. An open one has to know it too:
   * `Vault.exportStarted`.
   */
  exported(saved: Saved): SavedState {
    const found = rawSaved(this.#instance, saved)
    return this.#instance.call(() => raw.exported(found))
  }
}

/**
 * Loads the core. All calls share one, until it stops with `CoreStopped`: then this gives a new one.
 *
 * Await it inside of a function: Chrome refuses a service worker with `await` at the top level.
 */
export async function loadCore(): Promise<Core> {
  return new Core(await loadInstance())
}
