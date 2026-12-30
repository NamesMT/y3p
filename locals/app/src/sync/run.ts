import type { Answers, RemovedEntry, Report } from '@y3p/core'
import type { SyncState } from '../store/second'
import type { Saving } from '../vault/operations'
import type { UploadJob } from './handover'
import type { GivenAnswer, ReadFile, Start } from './merge'
import type { Access } from './place'
import type { NewAccess, ServerLogin } from './server'
import type { VaultStorage } from './storage'
import { StoreError } from '../store/error'
import { VaultError } from '../vault/protocol'
import { LIMIT, uploadLock } from './handover'
import { sumOf } from './http'
import { finishUpload, isReadBack, mergeFiles, setPlace, startSync, startUpload } from './merge'
import { endedOld, laterOld, leaveNotice, noteOld } from './old'
import { storageOf } from './place'
import { isAsked } from './question'
import { addDevice, addVault, endAccessOfRemoved, findServer, join } from './server'
import { MAX_FILE, StorageError } from './storage'

// Rounds and uploads: `spec/sync.md`, section 5, and `spec/merging.md`, sections 7 to 9.

const HOUR = 3_600_000
const DAY = 24 * HOUR
/** Of one round. The next one takes the rest. */
const MOST_AT_ONCE = 32 * 1024 * 1024
/** Another page can be sending a file. */
const LOCK_LIMIT = 150_000

/** Runs a change of the vault on what is saved, and saves it. */
export type Save = <T>(change: (saving: Saving) => T) => Promise<T>

export type Stopped
  /** This device was removed by another one. */
  = | 'removed'
  /** With what the others have, the vault would be over a limit. */
    | 'tooLargeTogether'
  /** The vault is over 4 MiB. */
    | 'tooLarge'
  /** A file of this device is from a newer version. */
    | 'newerVersion'
  /** Another device says that the storage is another one now, or the keys. */
    | 'moved'
    | 'freshKeys'

export type Synced
  = | { type: 'off' }
  /**
   * `isUploaded`: the storage has all that is here. Otherwise it lacks only what others have uploaded already, or
   * it does not keep what it gets, and a later sync tries again. `unread`: the devices whose files could not be
   * downloaded. All others are merged. `isLost`: the storage lost the file of this device, again.
   */
    | { type: 'synced', isUploaded: boolean, reports: Report[], unread: string[], isLost: boolean }
  /** The background worker sends the file. Only the next sync knows what came of it. */
    | { type: 'handed', reports: Report[] }
  /** `entries`: none if a page asks the user already, which nobody may get ahead of. */
    | { type: 'ask', entries: RemovedEntry[], tooLarge: boolean }
    | { type: 'stopped', why: Stopped, reports: Report[] }

interface Wish {
  /** The user asked, or an edit was saved. Otherwise changes that only came from others wait. */
  upload: boolean
  /** What is not uploaded yet only came from others: known from the last sync. */
  onlyOthers?: boolean
  signal?: AbortSignal
  /** How many bytes one round reads. Only tests change it. */
  atOnce?: number
  /** Lets the background worker send the file. `false` if it did not take it. */
  handOver?: (job: Omit<UploadJob, 'number'>) => Promise<boolean>
  /**
   * Only from the page that asks the user and holds the question: see `question.ts`. All that was answered so far, for
   * every round of this sync: the first one that is complete uses the answers up. It also reads the place that the
   * vault has left, because the question can be about that.
   */
  given?: GivenAnswer[]
  /** Of the last round that asked */
  answers?: Answers | null
  /** Gives them back, or `null` once the question is over. */
  keepAnswers?: (answers: Answers | null) => void
  /** Reads the place that the vault has left now, and throws if not all of it can be merged. */
  old?: boolean
}

/** Holds the lock that rounds, uploads and changes of the storage share. */
export async function withUploadLock<T>(number: number, signal: AbortSignal | undefined, run: () => Promise<T>): Promise<T> {
  let hasLock = false
  try {
    return await navigator.locks.request(uploadLock(number), {
      signal: AbortSignal.any([
        AbortSignal.timeout(LOCK_LIMIT),
        ...signal
          ? [signal]
          : [],
      ]),
    }, () => {
      hasLock = true
      return run()
    })
  }
  catch (error) {
    if (hasLock)
      throw error
    signal?.throwIfAborted()
    throw new StoreError('Busy', { cause: error })
  }
}

/** One sync: rounds until all files are merged, and then an upload if there is something to upload. */
export async function syncVault(number: number, save: Save, wish: Wish): Promise<Synced> {
  return await withUploadLock(number, wish.signal, async () => {
    if (!wish.given && await isAsked(number))
      return { type: 'ask', entries: [], tooLarge: false }
    const sync = new Sync(save, wish)
    try {
      return await sync.run()
    }
    catch (error) {
      // What was merged is saved, and no later round says it again.
      if (error instanceof StorageError)
        error.reports = sync.reports
      throw error
    }
  })
}

function isAboutLoss({ type }: Report): boolean {
  return [
    'missing',
    'olderThanKnown',
    'differentThanKnown',
    'unreadable',
  ].includes(type)
}

/** The answer of a round that ends the sync. */
type End = Exclude<Synced, { type: 'synced' | 'handed' | 'off' }>

class Sync {
  /** Files of other devices that could not be downloaded. */
  readonly #unread = new Set<string>()
  /** What was found out in all rounds of this sync. */
  readonly reports: Report[] = []
  #start!: Start
  #storage!: VaultStorage
  #answers: Answers | null
  #lacksOwn = false
  /** Files of others are not in the list. */
  #lacksOthers = false
  /** Something came from the place that the vault has left. Nobody may have that here yet. */
  #hasOld = false
  /** The storage does not have the last file of this device. */
  #isLost = false

  constructor(private readonly save: Save, private readonly wish: Wish) {
    this.#answers = wish.answers ?? null
  }

  async run(): Promise<Synced> {
    if (!await this.#begin())
      return { type: 'off' }
    // For good. Nobody needs what the others save.
    if (this.#start.isRemoved)
      return { type: 'stopped', why: 'removed', reports: [] }
    const moved = await this.#visitOld()
    if (moved)
      return moved
    const { need } = this.#start
    const ofOld = this.reports.length
    const end = await this.#rounds()
    if (end)
      return end
    await this.#endOldAccess()
    const { device } = this.#start
    const own = this.reports.slice(ofOld).filter(report => report.type === 'storageWentBack' || ('device' in report && report.device.toHex() === device))
    // Nobody but this device may write over it, and it does not know what is in it.
    if (own.some(({ type }) => type === 'needsNewerVersion' || type === 'notRecognised'))
      return { type: 'stopped', why: 'newerVersion', reports: this.reports }
    this.#isLost = this.#lacksOwn || own.length > 0
    // Nothing was missing in the storage before, so what is new came from there. But not if it lost the own file:
    // then the core says when it gets it again, because it can lose it every time.
    // And not if a file of the others is gone or damaged: then nobody may have there what came from it.
    const isOnlyFromOthers = (need === 'no' || (!!this.wish.onlyOthers && !this.#hasOld)) && !this.wish.upload && !this.#isLost && !this.#lacksOthers && !this.reports.some(isAboutLoss)
    return await this.#upload(isOnlyFromOthers)
  }

  /** Looks at what is saved. Gives `false` if this vault is not synced. */
  async #begin(): Promise<boolean> {
    this.wish.signal?.throwIfAborted()
    const start = await this.save(startSync)
    // The vault may have been locked meanwhile.
    this.wish.signal?.throwIfAborted()
    if (!start)
      return false
    const { place, vault, device, sync } = start
    if (place.type === 'server' && place.first) {
      const { first, ...known } = place
      await askForAccess(place.address, first, vault, { device, token: place.token })
      await this.save((saving) => {
        // The invite is used up, so from now on this login is all there is.
        if (saving.found.sync?.id === sync.id)
          setPlace(saving, known, true)
      })
      return await this.#begin()
    }
    this.#start = start
    this.#storage = storageOf(place, vault, this.wish.signal)
    return true
  }

  /**
   * After the vault has moved: takes over what others have saved in the old place, and says there that it moved. From then
   * on, they keep what is new until they follow. So it is read again only if `wish.old` asks for that.
   */
  async #visitOld(): Promise<End | null> {
    const { old } = this.#start.sync
    // The popup can close at any moment.
    if (!old || this.wish.handOver)
      return null
    const now = Date.now()
    // Not before the new place has everything.
    const isDue = ({ sync, need }: Start) => !!sync.old && sync.old.noticeDue !== null
      && (sync.old.noticeDue <= now || sync.old.noticeDue > now + HOUR) && need === 'no' && isReadBack({ sync })
    if (!this.wish.old && !this.wish.given && !isDue(this.#start))
      return null
    try {
      const end = await this.#oldRounds()
      if (end)
        return end
      const { sync, old: place, vault, device } = this.#start
      if (isDue(this.#start)) {
        await leaveNotice(this.save, sync.id, storageOf(place!, vault, this.wish.signal), device)
        await this.#begin()
      }
    }
    catch (error) {
      this.wish.signal?.throwIfAborted()
      if (this.wish.old || !(error instanceof StorageError))
        throw error
      // The new place does not wait for the old one.
      await this.save(saving => laterOld(saving, this.#start.sync.id, now + HOUR, error.code === 'refused' || error.code === 'gone'))
      await this.#begin()
    }
    return null
  }

  /**
   * Another device can have removed one, and only this one can end its access to the old server. Until then, whoever has
   * that device can add others there, and those who have not followed take over what these save.
   */
  async #endOldAccess(): Promise<void> {
    const { sync, old } = this.#start
    if (!sync.old || old?.type !== 'server' || this.wish.handOver)
      return
    const { ended = [], endDue = 0 } = sync.old
    const now = Date.now()
    const inVault = await this.#inVault()
    const removed = inVault.flatMap(({ id, removed }) => removed
      ? id
      : [])
    if (removed.every(id => ended.includes(id)) || (endDue > now && endDue <= now + HOUR))
      return
    let isOver = true
    try {
      await this.#endAccess(old)
    }
    catch (error) {
      this.wish.signal?.throwIfAborted()
      if (!(error instanceof StorageError))
        throw error
      // Nobody lets this device in any more.
      isOver = error.code === 'refused'
    }
    await this.save(saving => endedOld(saving, sync.id, isOver
      ? removed
      : null, now + HOUR))
    await this.#begin()
  }

  async #endAccess(old: ServerLogin): Promise<string[]> {
    const { sync, vault } = this.#start
    const allowed = await endAccessOfRemoved(old, vault, await this.#inVault(), strangers => this.save(saving => noteOld(saving, sync.id, 'strangers', strangers)), this.wish.signal)
    await this.#begin()
    return allowed
  }

  #inVault() {
    return this.save(({ vault }) => vault.devices().map(({ id, removed }) => ({
      id: id.toHex(),
      removed,
    })))
  }

  async #oldRounds(): Promise<End | null> {
    const seen = new Map<string, string>()
    const gone = new Set<string>()
    const unread = new Set<string>()
    for (let again = 0; ; again++) {
      // Whoever removed them, and also if that failed before.
      const allowed = this.#start.old?.type === 'server'
        ? await this.#endAccess(this.#start.old)
        : null
      const inVault = await this.#inVault()
      const { sync, old, vault, device } = this.#start
      const storage = storageOf(old!, vault, this.wish.signal)
      // Who has no access any more, and is not in the vault: a removed device can have let it in.
      const isReadable = (id: string) => !sync.old!.strangers?.includes(id)
        && (!allowed || allowed.includes(id) || !!sync.old!.readers?.includes(id) || inVault.some(one => one.id === id))
      const list = (await storage.list()).files.filter(({ device }) => isReadable(device))
      const { files, isWhole } = await this.#read(list.filter(file => file.device !== device), seen, gone, {
        storage,
        known: sync.old!.known,
        unread,
      })
      // Only a copy of this device can have saved one that this vault does not know. If it is of a later version, the
      // round says so.
      const own = list.some(file => file.device === device)
        ? await storage.get(device)
        : null
      if (own && await this.save(({ vault }) => vault.checkBeforeUpload(own.bytes).type !== 'continue')) {
        files.push({
          device: Uint8Array.fromHex(device),
          ...own,
        })
      }
      if (files.length) {
        const merged = await this.#merge(files, null, null)
        this.reports.push(...merged.reports)
        this.#hasOld = true
        const end = this.#endOf(merged)
        if (end)
          return end
        await this.#begin()
        if (merged.type === 'newDevice')
          continue
      }
      if (isWhole)
        break
      if (again >= 20 + list.length)
        throw new StorageError('busy')
    }
    // The notice waits for them: whoever has seen it uploads nothing more there.
    if (unread.size)
      throw new StorageError('conflict')
    return null
  }

  /** One round. The answers to its question are kept for the next one. */
  async #merge(files: ReadFile[], listed: string[] | null, ownFile: string | null, ahead: number | null = null): Promise<ReturnType<typeof mergeFiles>> {
    const answers = this.#answers
    let merged
    try {
      merged = await this.save(saving => mergeFiles(saving, this.#start.sync.id, files, listed, answers, this.wish.given ?? [], ownFile, ahead))
    }
    catch (error) {
      // The round has used them up. The next one asks again.
      if (answers)
        this.wish.keepAnswers?.(null)
      throw error
    }
    this.#answers = merged.answers
    this.wish.keepAnswers?.(merged.answers)
    return merged
  }

  /** Rounds until every file was read. */
  async #rounds(): Promise<End | null> {
    /** The tag in the list of each file that was read. So each is read once, whatever the storage says about it. */
    const seen = new Map<string, string>()
    /** Listed, but not there. That can be a coincidence, but only once. */
    const gone = new Set<string>()
    this.#unread.clear()
    /** Only the round that notices it says so. */
    let lost: Report | undefined
    for (let again = 0; ; again++) {
      const list = await this.#storage.list()
      const ahead = list.timeMs === null
        ? null
        : list.timeMs - Date.now()
      this.#lacksOwn = !list.files.some(({ device }) => device === this.#start.device)
      const { files, isWhole } = await this.#read(list.files, seen, gone)
      const own = files.find(({ device }) => device.toHex() === this.#start.device)
      const ownFile = own
        ? await sumOf(own.bytes)
        : null
      const merged = await this.#merge(files, list.files.map(({ device }) => device), ownFile, ahead)
      const missing = merged.reports.filter(report => report.type === 'missing')
      const ofThis = (report: Report) => 'device' in report && report.device.toHex() === this.#start.device
      lost = missing.find(ofThis) ?? lost
      this.reports.push(...merged.reports.filter(({ type }) => type !== 'missing'))
      // Only the last round knows what is missing: a file that is not read yet can say that its device was removed.
      if (isWhole) {
        if (lost && this.#lacksOwn && ofThis(lost))
          this.reports.push(lost)
        this.#lacksOthers = missing.some(report => !ofThis(report))
        if (!this.#unread.size)
          this.reports.push(...missing.filter(report => !ofThis(report)))
      }
      const end = this.#endOf(merged)
      if (end)
        return end
      // Also after a new id: the storage may need to know it first.
      await this.#begin()
      if (isWhole && merged.type !== 'newDevice')
        return null
      // Each round reads one file or more. Only files that change all the time would keep this going for ever.
      if (again >= 20 + list.files.length)
        throw new StorageError('busy')
    }
  }

  #endOf(merged: ReturnType<typeof mergeFiles>): End | null {
    const reports = this.reports
    if (merged.type === 'ask')
      return { type: 'ask', entries: merged.entries, tooLarge: merged.tooLarge }
    if (merged.type === 'removed')
      return { type: 'stopped', why: 'removed', reports }
    if (merged.type === 'refused')
      return { type: 'stopped', why: 'tooLargeTogether', reports }
    const kinds = merged.reports.flatMap(report => report.type === 'moved'
      ? report.kind
      : [])
    if (!kinds.length)
      return null
    return {
      type: 'stopped',
      why: kinds.includes(2n)
        ? 'freshKeys'
        : 'moved',
      reports,
    }
  }

  /** Downloads what is not merged yet: the own file first, then those that waited longest. */
  async #read(listed: { device: string, size: number, tag: string }[], seen: Map<string, string>, gone: Set<string>, { storage, known, unread } = {
    storage: this.#storage,
    known: this.#start.sync.known,
    unread: this.#unread,
  }): Promise<{ files: ReadFile[], isWhole: boolean }> {
    const { device: own } = this.#start
    const now = Date.now()
    const wanted = listed
      .filter(({ device, tag }) => seen.get(device) !== tag && !unread.has(device) && !isKnown(known, device, tag, now))
      .sort((a, b) => Number(b.device === own) - Number(a.device === own)
        || (known[a.device]?.at ?? 0) - (known[b.device]?.at ?? 0))
    const files: ReadFile[] = []
    let isWhole = true
    let size = 0
    for (const { device, size: expected, tag } of wanted) {
      if (files.length && size + Math.min(expected, MAX_FILE) > (this.wish.atOnce ?? MOST_AT_ONCE)) {
        isWhole = false
        break
      }
      let file
      try {
        file = await storage.get(device)
      }
      catch (error) {
        this.wish.signal?.throwIfAborted()
        if (device === own || !(error instanceof StorageError))
          throw error
        // The others do not wait for it. If the storage as a whole has a problem, the upload says so.
        unread.add(device)
        continue
      }
      if (file) {
        size += file.bytes.length
        seen.set(device, tag)
        files.push({
          device: Uint8Array.fromHex(device),
          bytes: file.bytes,
          // Some services give none. This one never says that a file is the same in the list, but later in `emptied`.
          tag: file.tag || await sumOf(file.bytes),
        })
      }
      else {
        // It went after the list was made, or the storage always says so.
        if (!gone.has(device))
          isWhole = false
        else if (device !== own)
          unread.add(device)
        gone.add(device)
      }
    }
    return { files, isWhole }
  }

  async #upload(isOnlyFromOthers: boolean): Promise<Synced> {
    const done = (isUploaded: boolean): Synced => ({
      type: 'synced',
      isUploaded,
      reports: this.reports,
      unread: [...this.#unread],
      isLost: !isUploaded && this.#isLost,
    })
    const stop = (why: Stopped): Synced => ({ type: 'stopped', why, reports: this.reports })
    if (this.#start.need === 'no')
      return done(true)
    if (isOnlyFromOthers)
      return done(false)
    for (let tries = 0; tries < 5; tries++) {
      const { sync, device } = this.#start
      const stored = await this.#storage.get(device)
      const started = await this.save(saving => startUpload(saving, sync.id, stored?.bytes ?? null, this.wish.upload))
      switch (started.type) {
        case 'no':
          return done(true)
        case 'later':
          return done(false)
        case 'tooLarge':
        case 'removed':
        case 'newerVersion':
          return stop(started.type)
        case 'again':
          continue
        case 'roundFirst': {
          const end = await this.#rounds()
          if (end)
            return end
          continue
        }
      }
      this.wish.signal?.throwIfAborted()
      const expected = stored
        ? { tag: stored.tag }
        : 'none'
      try {
        if (this.wish.handOver) {
          const put = await this.#storage.preparePut(device, started.file, expected)
          this.wish.signal?.throwIfAborted()
          const isTaken = !!put && await this.wish.handOver({
            fingerprint: started.fingerprint,
            sync: sync.id,
            put,
            until: Date.now() + LIMIT,
          })
          if (isTaken)
            return { type: 'handed', reports: this.reports }
        }
        await this.#storage.put(device, started.file, expected)
      }
      catch (error) {
        // A copy of this device was faster, or the answer to an earlier try got lost.
        if (error instanceof StorageError && error.code === 'conflict')
          continue
        throw error
      }
      await this.save(saving => finishUpload(saving, sync.id, started.upload))
      return done(true)
    }
    throw new StorageError('busy')
  }
}

export async function askForAccess(address: string, first: Access, vault: string, access: NewAccess): Promise<void> {
  // Somebody typed the address, and the code is a secret.
  if (first.type === 'invite' || first.type === 'code')
    await findServer(address)
  if (first.type === 'invite')
    await join(address, first.code, access, vault)
  else if (first.type === 'code')
    await joinWithCode(address, first.code, access, vault)
  else if (first.type === 'vault')
    await addVault({ address, token: first.token }, vault, access)
  else
    await addDevice({ address, token: first.token }, vault, access)
}

/** A code says by itself for which vault it is. */
async function joinWithCode(address: string, code: string, access: NewAccess, vault: string): Promise<void> {
  if (await join(address, code, access, null) !== vault)
    throw new VaultError('WrongPlace')
}

/** A day later it is read again, whatever the storage says. */
function isKnown(files: SyncState['known'], device: string, tag: string, now: number): boolean {
  const known = files[device]
  return !!known && !!tag && known.tag === tag && known.at <= now && now - known.at < DAY
}
