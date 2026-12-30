import type { OldSlots, Report } from '@y3p/core'
import type { Start } from './merge'
import type { Place } from './place'
import type { Save, Synced } from './run'
import type { ServerDevice } from './server'
import type { VaultStorage } from './storage'
import { codeOf } from '../vault/protocol'
import { sumOf } from './http'
import { setPlace, startSync } from './merge'
import { noteOld } from './old'
import { storageOf } from './place'
import { withUploadLock } from './run'
import { deleteVault, endAccess, endAccessOfRemoved, MOST_ENDINGS, noneIfGone, serverStorage } from './server'
import { StorageError } from './storage'

// Who has the vault, and ending that. Everything here was asked for by the user, and can be asked for again after it
// was cut off at any moment.

export interface DeviceInStorage {
  id: string
  /** `null`: this vault does not know the device. It has access all the same. */
  name: string | null
  isThis: boolean
  /** Another device or this one has removed it, but it still has access. */
  isRemoved: boolean
  addedAt: number | null
  /** When it last asked the server, or last saved its file on S3. */
  seenAt: number | null
  /** On our server, the device whose code it used */
  addedBy: string | null
  /**
   * That one has no access any more, so it can have come in through any other one. `known`: the vault knows it, also if
   * it was removed.
   */
  lostAdder: 'known' | 'unknown' | null
  hasFile: boolean
  /** Whether its file still opens with a password or kit that was replaced. `null`: nobody could read it. */
  old: OldSlots | null
}

export type RemoveResult
  /** `changed`: it saved something since that was not taken over. `unread`: its last file could not be read. */
  = | { type: 'removed', changed: string[], unread: string[] }
    | Exclude<Synced, { type: 'synced' | 'handed' }>

export interface Syncing {
  number: number
  save: Save
  signal: AbortSignal
  sync: () => Promise<Synced>
  /** A sync that also reads all of the place that the vault has left, or throws. */
  readOld?: () => Promise<Synced>
}

/** One round and upload. Anything that is not complete is given back. */
export async function whole(sync: () => Promise<Synced>): Promise<Exclude<Synced, { type: 'handed' }>> {
  const result = await sync()
  if (result.type === 'handed' || (result.type === 'synced' && (!result.isUploaded || result.isLost)))
    throw new StorageError('conflict')
  return result
}

async function start({ save, signal }: Syncing) {
  const now = await save(startSync)
  if (!now)
    return null
  signal.throwIfAborted()
  return {
    ...now,
    storage: storageOf(now.place, now.vault, signal),
  }
}

async function accessOf({ place, vault }: NonNullable<Awaited<ReturnType<typeof start>>>, signal: AbortSignal): Promise<ServerDevice[]> {
  return place.type === 'server'
    ? (await serverStorage(place, vault, signal).list()).devices
    : []
}

export async function devicesOf(syncing: Syncing): Promise<{ type: 'devices', devices: DeviceInStorage[] } | Synced> {
  const { save, sync, signal } = syncing
  const synced = await whole(sync)
  if (synced.type !== 'synced')
    return synced
  const now = await start(syncing)
  if (!now)
    return { type: 'off' }
  const access = new Map((await accessOf(now, signal)).map(one => [one.device, one]))
  const files = new Map((await now.storage.list()).files.map(file => [file.device, file]))
  const known = new Map((await save(({ vault }) => vault.devices())).map(one => [
    one.id.toHex(),
    one,
  ]))
  const devices: DeviceInStorage[] = []
  for (const id of new Set([
    ...known.keys(),
    ...access.keys(),
  ])) {
    const inVault = known.get(id)
    const onServer = access.get(id)
    if (inVault?.removed && !onServer)
      continue
    const file = files.get(id)
    devices.push({
      id,
      name: inVault?.name ?? null,
      isThis: id === now.device,
      isRemoved: inVault?.removed ?? false,
      addedAt: onServer?.addedMs ?? (inVault?.addedMs == null
        ? null
        : Number(inVault.addedMs)),
      seenAt: onServer?.seenMs ?? file?.savedMs ?? null,
      addedBy: onServer?.addedBy ?? null,
      lostAdder: !onServer?.addedBy || access.has(onServer.addedBy)
        ? null
        : known.has(onServer.addedBy)
          ? 'known'
          : 'unknown',
      hasFile: !!file,
      old: file
        ? await oldSlotsOf(syncing, now.storage, id)
        : null,
    })
  }
  return { type: 'devices', devices }
}

async function oldSlotsOf({ save, signal }: Syncing, storage: VaultStorage, device: string): Promise<OldSlots | null> {
  try {
    const file = await storage.get(device)
    return file && await save(({ vault }) => vault.oldSlots(file.bytes))
  }
  catch (error) {
    signal.throwIfAborted()
    if (codeOf(error) === 'CoreStopped')
      throw error
    // Sync itself says what is wrong with a file.
    return null
  }
}

/** Adds to `ids` whom one of them let in since the user saw the list (`shown`). Whoever was on it and is not in `ids` stays. */
async function endAccessOf(place: Extract<Place, { type: 'server' }>, { vault, device: own }: Start, ids: string[], shown: string[] | null, signal: AbortSignal): Promise<void> {
  const list = async () => (await serverStorage(place, vault, signal).list()).devices
  const seen = shown ?? (await list()).map(({ device }) => device)
  let ending = [...ids]
  for (let tries = 0; ending.length; tries++) {
    if (tries >= MOST_ENDINGS)
      throw new StorageError('busy')
    for (const id of ending)
      await endAccess(place, vault, id).catch(noneIfGone)
    // A stolen one could still add others after the user saw the list. From here on it can't.
    ending = (await list()).filter(({ device, addedBy }) => device !== own && !seen.includes(device)
      && addedBy !== null && (ids.includes(addedBy) || !seen.includes(addedBy))).map(({ device }) => device)
    ids.push(...ending.filter(id => !ids.includes(id)))
  }
}

/**
 * Removes devices from the vault, and on our server ends their access before that, so that nothing new comes in
 * between. What they had uploaded until then is merged first. `shown`: all that the user saw.
 */
export async function removeDevices(syncing: Syncing, chosen: string[], shown: string[] | null = null): Promise<RemoveResult> {
  const { number, save, sync, signal, readOld } = syncing
  const ids = [...chosen]
  const now = await start(syncing)
  if (!now)
    return { type: 'off' }
  if (now.place.type === 'server')
    await endAccessOf(now.place, now, ids, shown, signal)
  // Whoever has not followed can still write in the old place. That one may be gone, and holds nothing up: later, each
  // round that reads there tries it again.
  if (now.old?.type === 'server') {
    const inVault = await save(({ vault }) => vault.devices().map(({ id, removed }) => ({
      id: id.toHex(),
      removed,
    })))
    await endAccessOfRemoved(now.old, now.vault, inVault.map(({ id, removed }) => ({ id, removed: removed || ids.includes(id) })), strangers => save(saving => noteOld(saving, now.sync.id, 'strangers', strangers)), signal).catch(ignoreStorage)
  }
  const isStranger = (id: string) => save(({ found }) => !!found.sync?.old?.strangers?.includes(id))
  const oldStorage = now.old && storageOf(now.old, now.vault, signal)
  let isOldUnread = false
  const read = async () => {
    isOldUnread = false
    return (now.old && readOld && await whole(readOld).catch((error) => {
      signal.throwIfAborted()
      ignoreStorage(error)
      isOldUnread = true
    })) || await whole(sync)
  }
  const merged = await read()
  if (merged.type !== 'synced')
    return merged
  // Not without its last file, if the storage only has a problem now.
  if (merged.unread.some(id => ids.includes(id)))
    throw new StorageError('busy')
  const unread: string[] = []
  /** What was merged, by device */
  const last = new Map<string, string>()
  for (const id of ids) {
    const device = Uint8Array.fromHex(id)
    const isKnown = await save(({ vault }) => vault.devices().some(one => !one.removed && one.id.toHex() === id))
    if (!isKnown)
      continue
    for (let tries = 0; ; tries++) {
      const isDone = await withUploadLock(number, signal, async () => {
        const here = await now.storage.get(id)
        // Nobody reads what a stranger has in the old place, so its file there can't be the last one that was merged.
        const stored = here ?? (await isStranger(id)
          ? null
          : await oldStorage?.get(id).catch(ignoreStorage)) ?? null
        signal.throwIfAborted()
        try {
          await save(({ vault }) => vault.removeDevice(device, stored?.bytes ?? null))
        }
        catch (error) {
          if (codeOf(error) === 'StorageChanged' && tries < 5)
            return false
          throw error
        }
        if (here)
          last.set(id, here.tag)
        return true
      })
      if (isDone)
        break
      const again = await read()
      if (again.type !== 'synced')
        return again
    }
    // Its last file can be there.
    if (hasUnreadable(merged.reports, id) || await isStranger(id) || (isOldUnread && now.sync.waiting?.includes(id)))
      unread.push(id)
  }
  const uploaded = await whole(sync)
  if (uploaded.type !== 'synced')
    return uploaded
  // It can have saved something in the meantime, and may never come back.
  const after = await read()
  if (after.type !== 'synced')
    return after
  const changed = after.reports.flatMap(report => report.type === 'removedDeviceChanged' && ids.includes(report.device.toHex())
    ? report.device.toHex()
    : [])
  // What came after the removal can be new, and nobody has seen it.
  unread.push(...ids.filter(id => !unread.includes(id) && !changed.includes(id)
    && (after.unread.includes(id) || hasUnreadable(after.reports, id))))
  if (now.place.type === 'server') {
    // S3 cannot refuse this if the file is another one by now. There it stays, and nobody reads it any more.
    for (const [id, tag] of last) {
      if (!changed.includes(id) && !unread.includes(id))
        await now.storage.delete(id, tag).catch(ignoreStorage)
    }
  }
  return { type: 'removed', changed, unread }
}

function hasUnreadable(reports: Report[], id: string): boolean {
  return reports.some(report => ['unreadable', 'notRecognised', 'needsNewerVersion'].includes(report.type)
    && 'device' in report && report.device.toHex() === id)
}

/** The file only takes up space, or nobody reads there any more. */
function ignoreStorage(error: unknown): void {
  if (!(error instanceof StorageError))
    throw error
}

/** What stopping everywhere came to. `left`: files that the storage still has. */
export type StopResult
  = | { type: 'stoppedAll', left: number }
    | Exclude<Synced, { type: 'synced' | 'handed' }>

/** Our server deletes everything at once, also what only a later version knows. */
export const NEWER = { type: 'stopped' as const, why: 'newerVersion' as const, reports: [] }

/** Ends sync for all devices, and with `files` deletes what is stored. Only this vault stays, with all that is there. */
export async function stopEverywhere(syncing: Syncing, files: boolean): Promise<StopResult> {
  const { number, save, sync, signal } = syncing
  const before = await start(syncing)
  if (!before)
    return { type: 'off' }
  const { place, vault, storage } = before
  const done = (left: number) => save((saving) => {
    setPlace(saving, null)
    return { type: 'stoppedAll' as const, left }
  })
  // First: nobody can upload after the last round.
  if (place.type === 'server') {
    try {
      // Before the others lose anything
      if (files && await storage.unknown())
        return NEWER
      await endAccess(place, vault, null)
    }
    catch (error) {
      // The server has deleted everything, also this login, and only its answer did not arrive.
      if (before.sync.isDeleting && error instanceof StorageError && error.code === 'refused')
        return await withUploadLock(number, signal, () => done(0))
      throw error
    }
  }
  const last = await whole(sync)
  if (last.type !== 'synced')
    return last
  // What this vault does not have would be gone.
  if (files && (last.unread.length || last.reports.some(hasMore)))
    throw new StorageError('conflict')
  return await withUploadLock(number, signal, async () => {
    if (!files)
      return await done(0)
    const now = await start(syncing)
    if (now?.sync.id !== before.sync.id)
      throw new StorageError('conflict')
    if (place.type !== 'server')
      return await done(await emptied(storage, { save, device: now.device, known: now.sync.known }, signal))
    if (await storage.unknown())
      return NEWER
    await save(({ found, changes }) => changes.row = {
      sync: { ...found.sync!, isDeleting: true },
    })
    await deleteVault(place, vault)
    return await done(0)
  })
}

/** A file has something that was not taken over. */
export function hasMore({ type }: Report): boolean {
  return [
    'unreadable',
    'notRecognised',
    'needsNewerVersion',
    'removedDeviceChanged',
    'moved',
  ].includes(type)
}

/**
 * Deletes only what was merged: S3 itself deletes whatever is there, so this looks again before each file. The own
 * one goes last. Gives how many are still there: also what came in between, and what this version does not know.
 * `isStrict`: deletes nothing more once there is something that was not merged. Otherwise only that stays.
 */
export async function emptied(storage: VaultStorage, { save, known, device: own }: { save: Save, known: Start['sync']['known'], device: string }, signal: AbortSignal, isStrict = true): Promise<number> {
  const first = (await storage.list()).files
  // Some services give no tags.
  if (isStrict && !first.every(({ device, tag }) => device === own || (known[device] && (!tag || known[device].tag === tag))))
    throw new StorageError('conflict')
  for (const { device } of first.sort((a, b) => Number(a.device === own) - Number(b.device === own))) {
    const file = await storage.get(device)
    signal.throwIfAborted()
    if (!file)
      continue
    // A copy of this device can have saved its own there.
    const isMerged = device === own
      ? await save(({ vault }) => vault.checkBeforeUpload(file.bytes).type === 'continue')
      : known[device]?.tag === (file.tag || await sumOf(file.bytes))
    if (isMerged)
      await storage.delete(device, file.tag)
    else if (isStrict)
      throw new StorageError('conflict')
  }
  await storage.tidy?.()
  return (await storage.list()).files.length + await storage.unknown()
}
