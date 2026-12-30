import type { Bytes, Vault } from '@y3p/core'
import type { SyncState } from '../store/second'
import type { DriveSettings } from './drive'
import type { Account } from './login'
import type { OneDriveSettings } from './onedrive'
import type { S3Settings } from './s3'
import type { VaultStorage } from './storage'
import { toUtf8 } from '@y3p/core'
import { driveStorage, newDriveFolder } from './drive'
import { loginOf } from './login'
import { CLOUD_ADDRESS } from './names'
import { newOneDriveFolder, oneDriveStorage } from './onedrive'
import { bucketAddress, s3Storage } from './s3'
import { newSecret, serverStorage } from './server'
import { StorageError } from './storage'

/** Where a vault is kept, with the login. Only the vault worker has it, or whoever connects or joins. */
export type Place
  /** `first`: the server does not know this token yet. */
  = | { type: 'server', address: string, token: string, first?: Access }
  /** `conditions`: see `testS3`. */
    | { type: 's3', settings: S3Settings, conditions: boolean }
  /** Without a login: each device signs in by itself. */
    | { type: 'googleDrive', settings: DriveSettings }
    | { type: 'oneDrive', settings: OneDriveSettings }

/** How this device gets access. It is saved before it is asked for, so that it can be asked for again. */
export type Access
  /** For a new person. */
  = | { type: 'invite', code: string }
  /** Another vault of the person with this token. */
    | { type: 'vault', token: string }
  /** A code for this device, from another one that has moved there already. */
    | { type: 'code', code: string }
  /** This device was copied and has a new id. The token is that of the old one. */
    | { type: 'copied', token: string }

const newId = (): string => crypto.getRandomValues(new Uint8Array(16)).toHex()

export function addressOf(place: Place): string {
  switch (place.type) {
    case 'server':
      return place.address
    case 's3':
      return bucketAddress(place.settings)
    case 'googleDrive':
    case 'oneDrive':
      return CLOUD_ADDRESS[place.type]
  }
}

/** Whether the files are the same ones, also with another login. */
export function isSamePlace(a: Place, b: Place): boolean {
  if (a.type === 'googleDrive' && b.type === 'googleDrive')
    return a.settings.accountId === b.settings.accountId && a.settings.folderId === b.settings.folderId
  if (a.type === 'oneDrive' && b.type === 'oneDrive')
    return a.settings.accountId === b.settings.accountId
  return a.type === b.type && addressOf(a) === addressOf(b)
    && (a.type !== 's3' || b.type !== 's3' || a.settings.folder === b.settings.folder)
}

/** For the saved row. It knows no file there yet. */
export function syncOf(vault: Vault, place: Place): SyncState {
  const plain = toUtf8(JSON.stringify(place))
  try {
    return {
      id: newId(),
      type: place.type,
      address: addressOf(place),
      place: vault.sealLocal(vault.device(), 'storage', plain),
      known: {},
    }
  }
  finally {
    plain.fill(0)
  }
}

export function placeOf(vault: Vault, { place }: Pick<SyncState, 'place'>, device = vault.device()): Place {
  const plain = vault.openLocal(device, 'storage', place)
  try {
    return JSON.parse(new TextDecoder().decode(plain)) as Place
  }
  finally {
    plain.fill(0)
  }
}

/** After this device got a new id. On our server a token is for one id, so it needs another one. */
export function forNewDevice(vault: Vault, sync: SyncState, old: Bytes): SyncState {
  const place = placeOf(vault, sync, old)
  if (place.type === 'server') {
    // One that nobody has yet is asked for with the new id.
    place.first ??= { type: 'copied', token: place.token }
    place.token = newSecret()
  }
  return {
    ...syncOf(vault, place),
    known: sync.known,
    waiting: sync.waiting,
    ahead: sync.ahead,
    old: sync.old && {
      ...sync.old,
      // Our server lets this device read there with the old login, but knows no file of the new id.
      noticeDue: sync.old.type === 'server'
        ? null
        : sync.old.noticeDue,
      place: syncOf(vault, placeOf(vault, sync.old, old)).place,
    },
  }
}

/** Makes the folder of this vault, if there is none. */
export async function cloudFor(account: Account, vault: string, signal?: AbortSignal): Promise<Place> {
  if (account.type === 'oneDrive') {
    await newOneDriveFolder(loginOf(account), vault, signal)
    return {
      type: account.type,
      settings: { accountId: account.id, accountName: account.name },
    }
  }
  const settings = await newDriveFolder(loginOf(account), vault, signal)
  if (settings.accountId !== account.id)
    throw new StorageError('account')
  return { type: 'googleDrive', settings }
}

/** Whose storage it is, where the user signs in. */
export function accountIn(place: Place): Account | null {
  return place.type === 'googleDrive' || place.type === 'oneDrive'
    ? { type: place.type, id: place.settings.accountId, name: place.settings.accountName }
    : null
}

export function storageOf(place: Place, vault: string, signal?: AbortSignal): VaultStorage {
  switch (place.type) {
    case 'server':
      return serverStorage(place, vault, signal)
    case 's3':
      return s3Storage(place.settings, vault, place.conditions, signal)
    case 'googleDrive':
      return driveStorage(place.settings, loginOf(accountIn(place)!), signal)
    case 'oneDrive':
      return oneDriveStorage(vault, loginOf(accountIn(place)!), signal)
  }
}
