import type { StorageType } from '@local/ui'
import type { Bytes, Core, Pairing, Report, Storage, Vault } from '@y3p/core'
import type { Typed } from '../vault/protocol'
import type { Account } from './login'
import type { ReadFile } from './merge'
import type { Place } from './place'
import type { S3Settings } from './s3'
import { credentialOf } from '../backup/restore'
import { codeOf, VaultError } from '../vault/protocol'
import { clockWith } from '../vault/unlock'
import { driveVaults } from './drive'
import { loginOf } from './login'
import { CLOUD_ADDRESS } from './names'
import { oneDriveVaults } from './onedrive'
import { storageOf } from './place'
import { bucketAddress, s3Vaults, testS3 } from './s3'
import { findServer, join, newSecret } from './server'
import { MAX_FILE, StorageError } from './storage'

// Joining a synced vault: `spec/merging.md`, section 10. All of it stays in the memory of a worker of its own until
// the vault is saved, so that a wrong master password can be typed again without a new code.

const MOST_FILES = 64
const MOST_BYTES = 64 * 1024 * 1024

/** Where to join. Everywhere but on our server, there can be more than one vault. */
export type JoinFrom
  = | { type: 'pairing', code: Uint8Array, password: Uint8Array }
  /** With only the kit. The code comes from the command line of the server. */
    | { type: 'server', address: string, code: string }
    | { type: 's3', settings: S3Settings }
    | { type: 'cloud', account: Account }

/** What the page shows before it asks for the permission and the master password. */
export interface JoinPreview {
  storage: StorageType
  address: string
  /** Where this device has to sign in first */
  account: Account | null
  /** Not known yet if somebody has only the kit. */
  vault: string | null
}

interface Joined {
  vault: Vault
  secretKey: Bytes
  reports: Report[]
  place: Place
}

/** Which file, of those that a vault cannot be joined without. */
export class UnreadFile extends Error {
  override readonly name = 'UnreadFile'
  constructor(readonly device: string) {
    super('UnreadFile')
  }
}

/** What can be wrong with one vault and not with the others in the same place. Those that say the least come first. */
const OF_ONE = [
  'gone',
  'NotFound',
  'WrongCredential',
  'NeedsNewerVersion',
  'Damaged',
  'TooLarge',
  'ClockExhausted',
  'tooLarge',
  'notStorage',
  'UnreadFile',
] as const

/** `-1`: it is the same for all. */
function rankOf(error: unknown): number {
  const code = error instanceof UnreadFile
    ? error.name
    : codeOf(error)
  // From here on, the vault can be the one that somebody looks for.
  return Math.min(OF_ONE.findIndex(one => one === code), 3)
}

export class Joining {
  /** The id that this device will have. The server has to know it first. */
  readonly #device = crypto.getRandomValues(new Uint8Array(8))
  readonly #token = newSecret()
  readonly #pairing: Pairing | null
  readonly #storage: Storage
  /** Once the server let this device in, or the storage was tested. */
  #place: Place | null = null
  #vaults: string[]
  /** On Google Drive, the folder of each vault. */
  #folders = new Map<string, string>()

  constructor(private readonly core: Core, from: JoinFrom) {
    this.#pairing = from.type === 'pairing'
      ? core.readPairing(from.code, from.password)
      : null
    this.#storage = from.type === 'server'
      ? { type: from.type, address: from.address, deviceCode: from.code }
      : from.type === 's3'
        ? { type: from.type, ...from.settings }
        : from.type === 'cloud'
          ? {
              accountId: from.account.id,
              accountName: from.account.name,
              ...(from.account.type === 'googleDrive'
                ? { type: 'googleDrive', folderId: '' }
                : { type: 'oneDrive' }),
            }
          : this.#pairing!.storage()
    this.#vaults = this.#pairing
      ? [
          this.#pairing.vault().toHex(),
        ]
      : []
  }

  get preview(): JoinPreview {
    const storage = this.#storage
    return {
      storage: storage.type,
      // To which the requests go, for the permission.
      address: storage.type === 'server'
        ? storage.address
        : storage.type === 's3'
          ? bucketAddress(storage)
          : CLOUD_ADDRESS[storage.type],
      account: storage.type === 'googleDrive' || storage.type === 'oneDrive'
        ? { type: storage.type, id: storage.accountId, name: storage.accountName }
        : null,
      vault: this.#vaults[0] ?? null,
    }
  }

  /** Nothing is saved yet. After an error, this can be called again with something else typed. */
  async join(typed: Typed, deviceName: string, signal?: AbortSignal): Promise<Joined> {
    const found = await this.#connect()
    let last: unknown = new StorageError('gone')
    // Only somebody with the kit alone can have to try more than one.
    for (const vault of this.#vaults) {
      const place = this.#placeOf(found, vault)
      try {
        return this.#open(vault, await readAll(place, vault, signal), typed, deviceName, place)
      }
      catch (error) {
        if (rankOf(error) < 0)
          throw error
        if (rankOf(error) > rankOf(last))
          last = error
      }
    }
    throw last
  }

  async #connect(): Promise<Place> {
    if (this.#place)
      return this.#place
    const storage = this.#storage
    if (storage.type === 'server') {
      const { address, deviceCode } = storage
      const access = {
        device: this.#device.toHex(),
        token: this.#token,
      }
      await findServer(address)
      const vault = await join(address, deviceCode, access, null)
      if (this.#pairing && vault !== this.#vaults[0])
        throw new VaultError('WrongPlace')
      this.#vaults = [vault]
      return this.#place = { type: 'server', address, token: this.#token }
    }
    if (storage.type === 'oneDrive') {
      const { type, ...settings } = storage
      if (!this.#pairing)
        this.#vaults = await oneDriveVaults(loginOf({ type, id: settings.accountId, name: settings.accountName }))
      if (!this.#vaults.length)
        throw new StorageError('gone')
      return this.#place = { type, settings }
    }
    if (storage.type === 'googleDrive') {
      const { type, ...settings } = storage
      if (!this.#pairing) {
        const vaults = await driveVaults(loginOf({ type, id: settings.accountId, name: settings.accountName }))
        this.#folders = new Map(vaults.map(({ vault, folderId }) => [vault, folderId]))
        this.#vaults = [
          ...this.#folders.keys(),
        ]
        if (!this.#vaults.length)
          throw new StorageError('gone')
      }
      return this.#place = { type, settings }
    }
    const { type, ...settings } = storage
    if (!this.#pairing)
      this.#vaults = (await s3Vaults(settings)).vaults
    const [vault] = this.#vaults
    if (!vault)
      throw new StorageError('gone')
    return this.#place = {
      type,
      settings,
      ...await testS3(settings, vault),
    }
  }

  #placeOf(place: Place, vault: string): Place {
    const folderId = this.#folders.get(vault)
    return place.type === 'googleDrive' && folderId
      ? {
          ...place,
          settings: { ...place.settings, folderId },
        }
      : place
  }

  #open(vault: string, { files, listed, ahead }: Awaited<ReturnType<typeof readAll>>, typed: Typed, deviceName: string, place: Place): Joined {
    const credential = 'kit' in typed
      ? credentialOf(typed)
      : { type: 'password' as const, password: typed.password, secretKey: this.#pairing ?? never() }
    const joined = this.core.join({
      vaultId: Uint8Array.fromHex(vault),
      deviceId: this.#device,
      files,
      listed,
      credential,
      deviceName,
      pairing: this.#pairing,
      clock: clockWith(ahead),
    })
    return { ...joined, place }
  }

  wipe(): void {
    try {
      this.#pairing?.wipe()
    }
    catch {
      // Joining used it up.
    }
  }
}

/** A master password alone opens nothing. */
function never(): never {
  throw new VaultError('KitRequired')
}

/** Every file, or none: what one of them has could be missing for good. */
async function readAll(place: Place, vault: string, signal?: AbortSignal): Promise<{ files: ReadFile[], listed: Uint8Array[], ahead: number | null }> {
  const storage = storageOf(place, vault, signal)
  const { files: found, timeMs } = await storage.list()
  const ahead = timeMs === null
    ? null
    : timeMs - Date.now()
  if (!found.length)
    throw new StorageError('gone')
  if (found.length > MOST_FILES)
    throw new StorageError('tooLarge')
  const files: ReadFile[] = []
  let size = 0
  for (const { device } of found) {
    const file = await storage.get(device)
    if (!file)
      throw new UnreadFile(device)
    if (file.bytes.length > MAX_FILE) {
      // A later version may allow more: see section 7 of `spec/merging.md`.
      throw new TextDecoder().decode(file.bytes.subarray(0, 4)) === 'Y3PV'
        ? new VaultError('NeedsNewerVersion')
        : new UnreadFile(device)
    }
    size += file.bytes.length
    if (size > MOST_BYTES)
      throw new StorageError('tooLarge')
    files.push({
      device: Uint8Array.fromHex(device),
      ...file,
    })
  }
  return {
    files,
    listed: found.map(({ device }) => Uint8Array.fromHex(device)),
    ahead,
  }
}
