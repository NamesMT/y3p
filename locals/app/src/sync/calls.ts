import type { Answers, Report } from '@y3p/core'
import type { Typed } from '../vault/protocol'
import type { RemoveResult, StopResult } from './devices'
import type { UploadJob } from './handover'
import type { Account } from './login'
import type { GivenAnswer } from './merge'
import type { MoveResult, NewLogin, UpdatePreview } from './move'
import type { Place } from './place'
import type { Save, Synced } from './run'
import type { S3Settings } from './s3'
import type { StorageProblem } from './storage'
import { approved } from '../keys/access'
import { VaultError, wipe } from '../vault/protocol'
import { devicesOf, removeDevices, stopEverywhere } from './devices'
import { isReadBack, setPlace, startSync } from './merge'
import { changeLogin, dropNext, follow, leaveOld, move, previewOf, updateCode, wayTo } from './move'
import { accountIn, cloudFor, isSamePlace, placeOf, storageOf, syncOf } from './place'
import { syncVault, withUploadLock } from './run'
import { testS3 } from './s3'
import { newSecret, ServerRefusal, serverStorage } from './server'
import { StorageError } from './storage'

// What a page can ask its vault worker about sync. Nothing of a login leaves the worker. `typed`: what an attacker
// could use to get the next versions of a vault, or to end sync for everybody, needs the password or the kit.

/** `code`: that is not valid (any more). `taken`: the server knows this vault or device already. */
export type SyncProblem = StorageProblem | ServerRefusal['code']

export type SyncResult
  = | Synced
  /** `reports`: of what was merged before. */
    | { type: 'failed', why: SyncProblem, waitMs: number, reports?: Report[] }
  /** The page is hidden, or asked for something else. */
    | { type: 'ended' }

export type NewPlace
  = | { type: 's3', settings: S3Settings }
    | { type: 'server', address: string, invite: string }
  /** Whoever is signed in. y3p makes a folder there, or takes the one of this vault. */
    | { type: 'cloud', account: Account }

/** Whatever a storage refuses is an answer, not an error. */
export async function outcomeOf<T>(run: () => Promise<T>, signal?: AbortSignal): Promise<T | Extract<SyncResult, { type: 'failed' | 'ended' }>> {
  try {
    return await run()
  }
  catch (error) {
    if (error instanceof StorageError) {
      return {
        type: 'failed',
        why: error.code,
        waitMs: error.waitMs,
        reports: error.reports,
      }
    }
    if (error instanceof ServerRefusal) {
      return {
        type: 'failed',
        why: error.code,
        waitMs: 0,
        reports: [],
      }
    }
    if (signal?.aborted)
      return { type: 'ended' }
    throw error
  }
}

export function syncCalls(saveOf: (number: number) => Save, handOver: (job: UploadJob) => Promise<boolean>) {
  /** While a question is open. */
  const questions = new Map<number, Answers>()
  /** `isTimed`: by the timing of the page, which ends when the page is hidden. The others were asked for by the user. */
  const running = new Map<number, Map<AbortController, { isTimed: boolean }>>()

  function stop(number: number, onlyTimed: boolean): void {
    running.get(number)?.forEach(({ isTimed }, stop) => {
      if (isTimed || !onlyTimed)
        stop.abort()
    })
  }

  async function stoppable<T>(number: number, run: (signal: AbortSignal) => Promise<T>, isTimed = false) {
    const stop = new AbortController()
    const all = running.get(number) ?? new Map<AbortController, { isTimed: boolean }>()
    running.set(number, all.set(stop, { isTimed }))
    try {
      return await outcomeOf(() => run(stop.signal), stop.signal)
    }
    finally {
      all.delete(stop)
    }
  }

  function syncNow(number: number, upload: boolean, signal: AbortSignal, { onlyOthers = false, handsOver = false, old = false, given }: { onlyOthers?: boolean, handsOver?: boolean, old?: boolean, given?: GivenAnswer[] } = {}): Promise<Synced> {
    return syncVault(number, saveOf(number), {
      upload,
      onlyOthers,
      old,
      given,
      signal,
      handOver: handsOver
        ? job => handOver({ ...job, number })
        : undefined,
      answers: questions.get(number),
      keepAnswers(answers) {
        if (answers)
          questions.set(number, answers)
        else
          questions.delete(number)
      },
    })
  }

  return {
    /**
     * `upload`: also what only came from others. `onlyOthers`: the page knows that nothing else is waiting.
     * `handsOver`: the page can close before the file is sent. `answers`: only from the page that asks the
     * user: all that it was told so far, because this worker can be a new one. None in the first call.
     */
    async sync(number: number, { upload, onlyOthers, handsOver, answers }: { upload: boolean, onlyOthers?: boolean, handsOver?: boolean, answers?: GivenAnswer[] }): Promise<SyncResult> {
      return await stoppable(number, signal => syncNow(number, upload, signal, { onlyOthers, handsOver, given: answers }), true)
    },

    /** Ends what the timing of the page began, or all when the vault locks. What is being saved is still saved. */
    async stopSync(number: number, isLocking = false): Promise<void> {
      stop(number, !isLocking)
    },

    /** On our server: resolves with a new cursor once something changed. `null` for storage that cannot tell. */
    async changed(number: number, cursor: string | null): Promise<string | null | Extract<SyncResult, { type: 'failed' | 'ended' }>> {
      return await stoppable(number, async (signal) => {
        const start = await saveOf(number)(startSync)
        if (start?.place.type !== 'server' || start.place.first || start.isRemoved)
          return null
        const storage = serverStorage(start.place, start.vault, signal)
        return cursor === null
          ? (await storage.list()).cursor
          : await storage.wait(cursor, signal)
      }, true)
    },

    /** Everybody who has this vault, or access to it. */
    async devices(number: number) {
      return await stoppable(number, signal => devicesOf(syncing(number, signal)))
    },

    /** Also ends their access on our server. Can be called again after it was cut off. */
    async removeDevices(number: number, ids: string[], shown: string[] | null = null): Promise<RemoveResult | Extract<SyncResult, { type: 'failed' | 'ended' }>> {
      return await stoppable(number, signal => removeDevices(syncing(number, signal), ids, shown))
    },

    /** Takes over what these removed devices saved after they were removed. */
    async trust(number: number, ids: string[]): Promise<SyncResult> {
      return await stoppable(number, async (signal) => {
        const answers = questions.get(number) ?? await saveOf(number)(({ core }) => core.newAnswers())
        ids.forEach(id => answers.mergeRemoved(Uint8Array.fromHex(id)))
        questions.set(number, answers)
        return await syncNow(number, true, signal)
      })
    },

    /** Ends sync for all devices, and with `files` deletes what is stored. This vault stays. */
    async stopEverywhere(number: number, files: boolean, typed: Typed): Promise<StopResult | Extract<SyncResult, { type: 'failed' | 'ended' }>> {
      await check(number, typed)
      return await stoppable(number, signal => stopEverywhere(syncing(number, signal), files))
    },

    /** The user has left the question. The next round asks it anew. */
    async forgetQuestion(number: number): Promise<void> {
      questions.delete(number)
    },

    /** Connects a vault that is not synced yet, uploads it, and reads that back. `attempt`: random, see `giveUp`. */
    async connect(number: number, place: NewPlace, attempt: string, typed: Typed): Promise<SyncResult> {
      await check(number, typed)
      return await stoppable(number, async (signal) => {
        const save = saveOf(number)
        let connected: Place
        if (place.type === 's3') {
          const vault = await save(({ found }) => found.vaultId.toHex())
          connected = {
            ...place,
            ...await testS3(place.settings, vault),
          }
        }
        else if (place.type === 'cloud') {
          connected = await cloudFor(place.account, await save(({ found }) => found.vaultId.toHex()), signal)
        }
        else {
          connected = {
            type: 'server',
            address: place.address,
            token: newSecret(),
            first: { type: 'invite', code: place.invite },
          }
        }
        return await connectTo(number, connected, attempt, signal)
      })
    },

    /** The same with the server of another open vault. */
    async connectLike(number: number, other: number, attempt: string, typed: Typed): Promise<SyncResult> {
      await check(number, typed)
      return await stoppable(number, async (signal) => {
        const like = await tokenOf(other)
        return await connectTo(number, {
          ...like,
          token: newSecret(),
          first: { type: 'vault', token: like.token },
        }, attempt, signal)
      })
    },

    /** Takes back a try to connect. Nothing happens if it worked in the end, or if another page has connected the vault. */
    async giveUp(number: number, attempt: string): Promise<void> {
      stop(number, false)
      await withUploadLock(number, undefined, () => saveOf(number)((saving) => {
        if (saving.found.sync?.attempt === attempt)
          setPlace(saving, null)
      }))
    },

    /** To another storage. The other devices follow with codes from `updateCode`. */
    async moveTo(number: number, place: NewPlace | { type: 'like', other: number }, typed: Typed): Promise<SyncResult | MoveResult> {
      await check(number, typed)
      return await stoppable(number, async signal => move(syncing(number, signal), place.type === 'like'
        ? { type: 'like', like: await tokenOf(place.other) }
        : place))
    },

    /** Ends a try to move. Nothing happens if it worked in the end. */
    async stayHere(number: number): Promise<void> {
      stop(number, false)
      await withUploadLock(number, undefined, () => saveOf(number)(dropNext))
    },

    /** The same files with another key, or at another address of the same server. */
    async changeLogin(number: number, login: NewLogin, typed: Typed): Promise<SyncResult> {
      await check(number, typed)
      return await stoppable(number, signal => changeLogin(syncing(number, signal), login))
    },

    /** For the devices that are not there yet, or have the old key. On our server, for this `device` alone. */
    async updateCode(number: number, device: string | null, typed: Typed) {
      return await stoppable(number, signal => updateCode(syncing(number, signal), device, typed)).finally(() => wipe(typed))
    },

    /** Where such a code leads, for the user and the permission. */
    async readUpdate(number: number, code: Uint8Array, password: Uint8Array): Promise<UpdatePreview> {
      return await saveOf(number)(saving => previewOf(saving, code, password))
    },
    async follow(number: number, code: Uint8Array, password: Uint8Array): Promise<SyncResult> {
      return await stoppable(number, signal => follow(syncing(number, signal), code, password))
    },

    /** Reads the place that the vault has left a last time, and forgets it. With `files`, it deletes what is there. */
    async leaveOld(number: number, files: boolean, isSure = false) {
      return await stoppable(number, signal => leaveOld(syncing(number, signal), files, isSure))
    },

    /** Only on this device. The files stay in the storage. */
    async disconnect(number: number): Promise<void> {
      stop(number, false)
      await withUploadLock(number, undefined, () => saveOf(number)(saving => setPlace(saving, null)))
    },

    /**
     * A code with which another device can join, and the password for it. `ends`: on our server, in the time of
     * this computer.
     */
    async pairing(number: number, typed: Typed): Promise<{ type: 'code', code: string, password: string, ends: number | null, reports: Report[] } | SyncResult> {
      return await stoppable(number, async (signal) => {
        const save = saveOf(number)
        const synced = await syncNow(number, true, signal)
        if (synced.type !== 'synced')
          return synced
        return await withUploadLock(number, signal, async () => {
          const start = await save(startSync)
          if (!start)
            return { type: 'off' as const }
          const { place, vault, device } = start
          const own = await storageOf(place, vault, signal).get(device)
          if (!own)
            throw new StorageError('conflict')
          const { storage, ends } = await wayTo(place, vault, null, signal)
          const made = await save(saving => approved(saving, typed, approval => saving.vault.pairing(approval, own.bytes, storage)))
          return {
            type: 'code' as const,
            ...made,
            ends,
            reports: synced.reports,
          }
        })
      }).finally(() => wipe(typed))
    },
  }

  /** Before anything is sent. */
  async function check(number: number, typed: Typed): Promise<void> {
    try {
      await saveOf(number)(saving => approved(saving, typed, approval => saving.vault.approve(approval)))
    }
    finally {
      wipe(typed)
    }
  }

  /** Of another open vault on our server, for one more vault of the same person */
  async function tokenOf(other: number): Promise<Extract<Place, { type: 'server' }>> {
    const start = await saveOf(other)(startSync)
    if (start?.place.type !== 'server' || start.place.first)
      throw new VaultError('NotFound')
    return start.place
  }

  function syncing(number: number, signal: AbortSignal) {
    return {
      number,
      save: saveOf(number),
      signal,
      sync: () => syncNow(number, true, signal),
      readBack: () => readBack(number, signal),
      readOld: () => syncNow(number, true, signal, { old: true }),
    }
  }

  /** Syncs until the storage has given back what it got. */
  async function readBack(number: number, signal: AbortSignal): Promise<Synced> {
    const reports: Report[] = []
    for (let tries = 0; tries < 4; tries++) {
      // The second one reads the own file back.
      const synced = await syncNow(number, true, signal)
      if (synced.type !== 'synced')
        return synced
      reports.push(...synced.reports)
      if (await saveOf(number)(({ found }) => isReadBack(found)))
        return { ...synced, reports }
    }
    // The storage does not keep what it gets.
    throw new StorageError('busy')
  }

  async function connectTo(number: number, place: Place, attempt: string, signal: AbortSignal): Promise<Synced> {
    const save = saveOf(number)
    await withUploadLock(number, signal, () => save((saving) => {
      const { sync } = saving.found
      // This worker can go on with what another one began. An access that was asked for must stay the same one.
      if (sync && (sync.type !== place.type || sync.address !== syncOf(saving.vault, place).address))
        throw new VaultError('Changed')
      // All accounts of a service have the same address.
      if (sync && !sync.attempt && accountIn(place) && !isSamePlace(placeOf(saving.vault, sync), place))
        throw new VaultError('Changed')
      // A storage that worked before keeps its login.
      if (!sync || (sync.type !== 'server' && sync.attempt))
        setPlace(saving, place, false, attempt)
    }))
    try {
      return await readBack(number, signal)
    }
    catch (error) {
      // An invite that does not work would stay for ever. Anything else can pass, and the next sync goes on.
      if (error instanceof ServerRefusal) {
        await withUploadLock(number, undefined, () => save((saving) => {
          if (saving.found.sync?.attempt)
            setPlace(saving, null)
        }))
      }
      throw error
    }
  }
}
