import type { StorageType } from '@local/ui'
import type { Storage, Vault } from '@y3p/core'
import type { Saving } from '../vault/operations'
import type { Typed } from '../vault/protocol'
import type { NewPlace } from './calls'
import type { Syncing } from './devices'
import type { Account } from './login'
import type { Place } from './place'
import type { Synced } from './run'
import type { StorageProblem } from './storage'
import { approved } from '../keys/access'
import { VaultError } from '../vault/protocol'
import { emptied, hasMore, NEWER, whole } from './devices'
import { setPlace, startSync, syncNow } from './merge'
import { noteOld } from './old'
import { accountIn, addressOf, cloudFor, isSamePlace, placeOf, storageOf, syncOf } from './place'
import { askForAccess, withUploadLock } from './run'
import { isSameBucket, testS3 } from './s3'
import { addCode, deleteVault, endAccess, findServer, newSecret, ServerRefusal, serverStorage } from './server'
import { StorageError } from './storage'

// Moving a vault to another storage, and new logins for the same one: `spec/merging.md`, section 14. Each step is
// saved, and the user can ask for it again after it was cut off.

interface Moving extends Syncing {
  /** Syncs until the storage has given back what it got. */
  readBack: () => Promise<Synced>
  readOld: NonNullable<Syncing['readOld']>
}

type ServerPlace = Extract<Place, { type: 'server' }>

export type NewLogin
  = | { type: 's3', keyId: string, secret: string }
    | { type: 'server', address: string }

export interface UpdatePreview {
  type: StorageType
  address: string
  /** Where this device has to sign in first */
  account: Account | null
  /** Only the key is new. */
  isSame: boolean
}

async function startOf({ save, signal }: Pick<Syncing, 'save' | 'signal'>) {
  const start = await save(startSync)
  signal.throwIfAborted()
  // Access that nobody has asked for yet
  if (!start || (start.place.type === 'server' && start.place.first))
    throw new VaultError('NotFound')
  return start
}

export type MoveResult
  = | Synced
  /** That is where the vault is already. */
    | { type: 'same' }
  /** Files of this vault are there already. */
    | { type: 'notEmpty' }
  /** The place where it is now does not answer as it should. */
    | { type: 'here', why: StorageProblem }

export async function move(moving: Moving, to: NewPlace | { type: 'like', like: ServerPlace }): Promise<MoveResult> {
  const { place: now, vault, sync } = await startOf(moving)
  // One after the other: only one old place is read.
  if (sync.old)
    throw new VaultError('Changed')
  let place: Place
  if (to.type === 's3') {
    // Before the test writes there.
    if (isSamePlace(now, { ...to, conditions: false }))
      return { type: 'same' }
    place = {
      ...to,
      ...await testS3(to.settings, vault),
    }
  }
  else if (to.type === 'cloud') {
    place = await cloudFor(to.account, vault, moving.signal)
    if (isSamePlace(now, place))
      return { type: 'same' }
  }
  else {
    place = {
      type: 'server',
      address: to.type === 'like'
        ? to.like.address
        : to.address,
      token: newSecret(),
      first: to.type === 'like'
        ? { type: 'vault', token: to.like.token }
        : { type: 'invite', code: to.invite },
    }
    if (isSamePlace(now, place))
      return { type: 'same' }
  }
  let last
  try {
    last = await whole(moving.sync)
  }
  catch (error) {
    moving.signal.throwIfAborted()
    if (error instanceof StorageError)
      return { type: 'here', why: error.code }
    throw error
  }
  if (last.type !== 'synced')
    return last
  if (last.unread.length)
    return { type: 'here', why: 'busy' }
  if (now.type === 's3' && place.type === 's3' && await isSameBucket(place.settings, now.settings, vault))
    return await sameFiles(moving, sync.id, place)
  // An old notice there would say to whoever follows that the vault has moved, and an old file that its device is there.
  // On our server, the vault is new, or it does not let this device in.
  if (place.type !== 'server' && (await storageOf(place, vault, moving.signal).list()).files.length)
    return { type: 'notEmpty' }
  await enter(moving, sync.id, place, true)
  let synced = await moving.readBack()
  // Now that all of it is there, this one leaves the notice in the old place, after what is new there came along.
  for (let tries = 0; tries < 4 && synced.type === 'synced' && (await startOf(moving)).sync.old?.noticeDue === 0; tries++)
    synced = await moving.sync()
  return synced
}

/** From here on, the new place counts. `isFirst`: this device takes the vault there, and still reads the old place. */
async function enter({ number, save, signal }: Pick<Syncing, 'number' | 'save' | 'signal'>, id: string, place: Place, isFirst: boolean): Promise<void> {
  await withUploadLock(number, signal, async () => {
    const entered = place.type === 'server'
      ? await letIn({ save, signal }, id, place)
      : place
    signal.throwIfAborted()
    await save(saving => switchTo(saving, id, entered, isFirst))
  })
}

/** What is asked for is saved before: if the answer gets lost, the server knows only this token. */
async function letIn({ save, signal }: Pick<Syncing, 'save' | 'signal'>, id: string, place: ServerPlace): Promise<ServerPlace> {
  const { asked, isAgain, vault, device } = await save((saving) => {
    const { vault, found, changes } = saving
    const sync = syncNow(saving, id)
    const before = sync.next && sync.next.address === place.address
      ? placeOf(vault, sync.next) as ServerPlace
      : null
    const asked = before
      ? { ...place, token: before.token }
      : place
    changes.row = {
      sync: {
        ...sync,
        next: nextOf(vault, asked),
      },
    }
    return {
      asked,
      isAgain: before !== null,
      vault: found.vaultId.toHex(),
      device: found.deviceId.toHex(),
    }
  })
  const { first, ...entered } = asked
  const isIn = isAgain && await serverStorage(entered, vault, signal).list().then(() => true, (error) => {
    if (error instanceof StorageError && ['refused', 'gone'].includes(error.code))
      return false
    throw error
  })
  if (isIn)
    return entered
  try {
    await askForAccess(entered.address, first!, vault, { device, token: entered.token })
  }
  catch (error) {
    if (error instanceof ServerRefusal || error instanceof VaultError)
      await save(dropNext)
    throw error
  }
  return entered
}

function nextOf(vault: Vault, next: Place) {
  const { address, place } = syncOf(vault, next)
  return { address, place }
}

export function dropNext({ found, changes }: Saving): void {
  if (!found.sync?.next)
    return
  const { next, ...sync } = found.sync
  changes.row = { sync }
}

function switchTo(saving: Saving, id: string, place: Place, isFirst: boolean): void {
  const { vault, found, changes } = saving
  const { type, address, place: sealed, known, old } = syncNow(saving, id)
  const own = found.deviceId.toHex()
  changes.row = {
    sync: {
      ...syncOf(vault, place),
      old: isFirst
        ? {
            type,
            address,
            place: sealed,
            known,
            noticeDue: 0,
          }
        // Back in the place before
        : old && !isSamePlace(placeOf(vault, old), place)
          ? old
          : undefined,
      waiting: vault.devices().filter(({ removed }) => !removed).map(({ id }) => id.toHex()).filter(id => id !== own),
    },
  }
}

export async function changeLogin(moving: Moving, login: NewLogin): Promise<Synced> {
  const { place, vault, sync } = await startOf(moving)
  let changed: Place
  if (login.type === 's3' && place.type === 's3') {
    const settings = { ...place.settings, keyId: login.keyId, secret: login.secret }
    changed = {
      ...place,
      settings,
      ...await testS3(settings, vault),
    }
  }
  else if (login.type === 'server' && place.type === 'server') {
    changed = { ...place, address: login.address }
    await findServer(login.address)
    // Nobody but the same server knows the token.
    await serverStorage(changed, vault, moving.signal).list()
  }
  else {
    throw new VaultError('Changed')
  }
  return await sameFiles(moving, sync.id, changed)
}

async function sameFiles({ number, save, signal, sync }: Moving, id: string, place: Place): Promise<Synced> {
  await withUploadLock(number, signal, () => save((saving) => {
    syncNow(saving, id)
    setPlace(saving, place, true)
  }))
  return await sync()
}

export async function updateCode(moving: Moving, device: string | null, typed: Typed): Promise<{ type: 'code', code: string, password: string, ends: number | null } | Synced> {
  const { save, sync, signal } = moving
  // The others find there what this device has.
  const synced = await whole(sync)
  if (synced.type !== 'synced')
    return synced
  const { place, vault } = await startOf(moving)
  if (place.type === 'server' && !device)
    throw new VaultError('NotFound')
  const { storage, ends } = await wayTo(place, vault, device, signal)
  return {
    type: 'code',
    ...await save(saving => approved(saving, typed, approval => saving.vault.writeStorageUpdate(approval, storage))),
    ends,
  }
}

/** What a code says about the storage. `ends`: on our server, by the clock of this computer. `device`: only for this one. */
export async function wayTo(place: Place, vault: string, device: string | null, signal: AbortSignal): Promise<{ storage: Storage, ends: number | null }> {
  if (place.type !== 'server') {
    return {
      storage: { type: place.type, ...place.settings } as Storage,
      ends: null,
    }
  }
  const deviceCode = newSecret()
  const { timeMs } = await serverStorage(place, vault, signal).list()
  signal.throwIfAborted()
  return {
    ends: await addCode(place, vault, deviceCode, device) - timeMs! + Date.now(),
    storage: { type: 'server', address: place.address, deviceCode },
  }
}

function placeIn(storage: Storage): Place {
  if (storage.type === 'server') {
    return {
      type: 'server',
      address: storage.address,
      token: newSecret(),
      first: { type: 'code', code: storage.deviceCode },
    }
  }
  const { type, ...settings } = storage
  return (type === 's3'
    ? { type, settings, conditions: false }
    : { type, settings }) as Place
}

export function previewOf({ vault, found }: Saving, code: Uint8Array, password: Uint8Array): UpdatePreview {
  if (!found.sync)
    throw new VaultError('NotFound')
  const place = placeIn(vault.readStorageUpdate(code, password))
  return {
    type: place.type,
    address: addressOf(place),
    account: accountIn(place),
    isSame: isSamePlace(placeOf(vault, found.sync), place),
  }
}

/** To where another device has moved the vault. */
export async function follow(moving: Moving, code: Uint8Array, password: Uint8Array): Promise<Synced> {
  const { save, signal, readBack } = moving
  const { place: now, vault, sync } = await startOf(moving)
  let place = await save(({ vault }) => placeIn(vault.readStorageUpdate(code, password)))
  if (place.type === 's3') {
    place = {
      ...place,
      ...await testS3(place.settings, vault),
    }
  }
  if (isSamePlace(now, place)) {
    // This device has its own login on the server.
    if (place.type === 'server')
      return await moving.sync()
    return await sameFiles(moving, sync.id, place)
  }
  // What the others left in the old place, and what this one has not uploaded there. The device that moved reads it too.
  const before = await moving.sync().catch((error) => {
    signal.throwIfAborted()
    if (!(error instanceof StorageError))
      throw error
  })
  // The user decides first, or this device can't go on at all.
  if (before?.type === 'ask' || (before?.type === 'stopped' && before.why !== 'moved'))
    return before
  const { sync: last } = await startOf(moving)
  await enter(moving, last.id, place, false)
  return await readBack()
}

type LeaveResult
  /** `left`: files that are still there. `null`: nobody has looked. */
  = | { type: 'left', left: number | null }
  /** These devices could still have something there. */
    | { type: 'waiting' }
  /** The place did not answer a last time, or not for every file. With `isSure`, that is left behind. */
    | { type: 'unread' }
    | Exclude<Synced, { type: 'synced' | 'handed' }>

/**
 * `files`: deletes what is there. Only once all devices are in the new place, with all that they had. On S3, a file
 * that could not be merged stays: a removed device can still write there.
 */
export async function leaveOld(moving: Moving, files: boolean, isSure = false): Promise<LeaveResult> {
  const { number, save, signal, readBack, readOld } = moving
  const { sync, old, vault } = await startOf(moving)
  if (!sync.old || !old)
    return { type: 'left', left: null }
  const forget = (left: number | null) => withUploadLock(number, signal, () => save((saving) => {
    const { old, ...rest } = syncNow(saving, sync.id)
    saving.changes.row = { sync: rest }
    return { type: 'left' as const, left }
  }))
  const isWaiting = () => save(({ vault, found }) => vault.devices().some(({ id, removed }) => !removed && found.sync?.waiting?.includes(id.toHex())))
  const first = await readOld().catch((error) => {
    signal.throwIfAborted()
    if (!(error instanceof StorageError))
      throw error
    return error
  })
  const isRead = !(first instanceof StorageError)
  if (!files) {
    if (isRead && first.type !== 'synced')
      return first as LeaveResult
    return isRead || isSure
      ? await forget(null)
      : { type: 'unread' }
  }
  if (await isWaiting())
    return { type: 'waiting' }
  if (old.type === 'server') {
    try {
      if (await storageOf(old, vault, signal).unknown())
        return NEWER
    }
    catch (error) {
      // Everything was deleted before, and only the answer to that did not arrive. Or nobody lets this device in any more.
      if (error instanceof StorageError && error.code === 'refused')
        return await forget(null)
      throw error
    }
  }
  // Before others lose their access: later, nobody could say any more who somebody is that has joined there since.
  if (!isRead)
    throw first
  if (first.type !== 'synced')
    return first as LeaveResult
  if (old.type === 'server') {
    if (first.reports.some(hasMore))
      throw new StorageError('conflict')
    const stillRead = (devices: string[]) => save(saving => noteOld(saving, sync.id, 'readers', devices))
    // Now, because the answer to the request can get lost, and then once more for whoever joined in between.
    await stillRead((await serverStorage(old, vault, signal).list()).devices.map(({ device }) => device))
    await stillRead(await endAccess(old, vault, null))
  }
  const last = await whole(readOld)
  if (last.type !== 'synced')
    return last
  if (await isWaiting())
    return { type: 'waiting' }
  // Our server deletes everything at once.
  if (old.type === 'server' && last.reports.some(hasMore))
    throw new StorageError('conflict')
  const synced = await readBack()
  if (synced.type !== 'synced')
    return synced as LeaveResult
  const left = await withUploadLock(number, signal, async () => {
    const now = await startOf(moving)
    // Another page can have moved on.
    if (now.sync.id !== sync.id || !now.sync.old || !now.old)
      throw new StorageError('conflict')
    const storage = storageOf(now.old, vault, signal)
    if (now.old.type === 'server') {
      if (await storage.unknown())
        return NEWER
      await deleteVault(now.old, vault)
      return 0
    }
    return await emptied(storage, { save, device: now.device, known: now.sync.old.known }, signal, false)
  })
  return typeof left === 'number'
    ? await forget(left)
    : left
}
