import type { BackupView, LockAfter, VaultView } from '@local/ui'
import type { RestoreTarget, Settled } from '../backup/restore'
import type { Kept } from '../session/keys'
import type { KeptSettings } from '../settings'
import type { Problem } from '../store/compare'
import type { Place } from '../store/database'
import type { Choice, DatabaseState, Loss } from '../store/save'
import type { Heard, Note } from '../sync/notes'
import type { SyncState, SyncStatus } from '../sync/timing'
import type { BackupResult, Name, TakeResult, UnlockAnswer, UnlockResult, VaultProblem, Vaults } from './client-types'
import type { FormState } from './forms'
import type { Proof } from './operations'
import type { Announced, Asked, FromPasskey, Given, Need, NoStore, Said, Seen, SeenOpen, SyncView, Typed, VaultErrorCode } from './protocol'
import type { Calls } from './serve'
import { computed, ref, shallowReactive } from 'vue'
import { platform } from '../platform'
import { isOfThisPage, MINUTE, openName, OWN_TIME, ownName, readKept, readTimes, removeKey, writeKey } from '../session/keys'
import { hasSlept, lockEverywhere, locksOf, lockWithComputer, sayAsleep } from '../session/locking'
import { readTries, waitAfter, writeTries } from '../session/tries'
import { deviceSettings, readSettings, settingsNumber, VAULT_SETTINGS, writeSettings } from '../settings'
import { keepHasSitePasskeys } from '../site-passkeys/known'
import { isSamePlace } from '../store/database'
import { grouped } from '../sync/notes'
import { SyncPages } from '../sync/pages'
import { releasePermissions } from '../sync/permission'
import { accountKey, forgetLogin, sealLoginsWith } from '../sync/saved-logins'
import { beginDatabase, databaseOpened, databaseState, endErasing, endOldDatabase, erasingNumbers, forgetNumber, forgottenNumbers, lastNumber, markedNumbers, readMark, stopDatabase, useDatabase, writeMark } from './marks'
import { bytesIn, closed, codeOf, isDrafting, isShow, VaultError, wipe } from './protocol'

export type { BackupResult, PreparedJoin, UnlockResult, VaultProblem, Vaults } from './client-types'

interface Call {
  name: keyof Calls
  args: unknown[]
  /** Of a change whose answer can be found out later. */
  proof?: Proof
  resolve: (result: any) => void
  reject: (error: unknown) => void
  /** Resolves when it has an answer, whatever that is. */
  ended: Promise<unknown>
}

function readsCopy(name: Name): boolean {
  return name === 'compare' || name === 'earlierCopies' || name === 'revealCopy'
}

/** Whether the answer has something of the vault, or a kit for it, which nobody may get after a lock. */
function gives(name: Name): boolean {
  return isShow(name) || readsCopy(name) || name === 'startForm' || name === 'showInForm' || name === 'openDraft' || name === 'listDrafts' || name === 'newKit'
}

/** Whether a call saves the vault. */
function isChange({ name, args }: Call): boolean {
  const operation = args[1] as Name
  return name === 'move' || name === 'copyToNew' || (name === 'run' && !isShow(operation) && !isDrafting(operation) && !readsCopy(operation))
}

/** What the screens show of sync: nothing of the last result, which has parts that no screen can take. */
function syncViewOf({ type, address, account, newPassword, newKit, devices, old, waiting, device, others }: SyncView, { state, at, isBusy, notes }: SyncStatus & { isBusy: boolean, notes: Note[] }): VaultView['sync'] {
  return {
    type,
    address,
    account: account?.name || null,
    newPassword,
    newKit,
    state,
    at,
    isBusy,
    notes: grouped(notes),
    device: {
      name: devices[device] ?? '',
      isTaken: others.some(id => devices[id]?.trim() === devices[device]?.trim()),
    },
    isElsewhere: others.length > 0,
    devices,
    old: old && { type: old.type, address: old.address },
    waiting,
  }
}

/** What this vault only got from others is in their files, so an own one without that lacks nothing. */
function backupOf({ backup, sync }: SeenOpen, state: SyncState | null): BackupView {
  return backup.state !== 'fine' && sync && sync.copyAt !== null && state?.type === 'synced'
    ? { state: 'synced', at: sync.copyAt }
    : backup
}

/** A vault worker, and what it was asked. */
class Line {
  readonly #worker = platform.startWorker('vault')
  readonly #calls = new Map<number, Call>()
  #last = 0
  #isBroken = false

  constructor() {
    this.#worker.onmessage = ({ data, ports }: MessageEvent<Said>) => this.#hear(data, ports)
    // The worker catches everything itself, so it did not even start.
    this.#worker.onerror = () => {
      this.#isBroken = true
      this.end().forEach(({ reject }) => reject(new VaultError('Unknown')))
    }
  }

  /** Everything but answers. */
  onSeen: (said: Extract<Said, { type: 'seen' | 'gone' }>) => void = () => {}
  /** The worker has no key of the extra lock any more. */
  onStopped: () => void = () => {}
  /** What was handed over is done. */
  onUploaded: (number: number) => void = () => {}

  #hear(said: Said, [port]: readonly MessagePort[]): void {
    switch (said.type) {
      case 'answer':
        this.#take(said.id)?.resolve(said.result)
        break
      case 'error':
        if (said.code === 'CoreStopped')
          this.onStopped()
        this.#take(said.id)?.reject(new VaultError(said.code))
        break
      case 'need':
        answer(said.need, this.onUploaded).then(value => ({ value }), () => null).then((given: Given) => port!.postMessage(given))
        break
      case 'mark':
        // A mark that is behind does no harm, and the next opening writes it again.
        writeMark(said.number, said.mark).catch(() => {})
        break
      default:
        this.onSeen(said)
    }
  }

  #take(id: number): Call | undefined {
    const call = this.#calls.get(id)
    this.#calls.delete(id)
    return call
  }

  send(call: Call, transfer: Transferable[] = []): void {
    if (this.#isBroken)
      return call.reject(new VaultError('Unknown'))
    const id = ++this.#last
    this.#calls.set(id, call)
    this.#worker.postMessage({
      id,
      name: call.name,
      args: call.args,
    } satisfies Asked, transfer)
  }

  call<K extends keyof Calls>(name: K, args: Parameters<Calls[K]>, { proof, transfer }: { proof?: Proof, transfer?: Transferable[] } = {}): Promise<Awaited<ReturnType<Calls[K]>>> {
    const { promise, resolve, reject } = Promise.withResolvers<any>()
    this.send({
      name,
      args,
      proof,
      resolve,
      reject,
      ended: promise.catch(() => {}),
    }, transfer)
    return promise
  }

  /** What is being saved now, until all of it has an answer. */
  saving(): Promise<unknown> | undefined {
    const changes = [
      ...this.#calls.values(),
    ].filter(isChange)
    return changes.length
      ? Promise.all(changes.map(({ ended }) => ended))
      : undefined
  }

  /** Ends the worker, and gives the calls that it did not answer. */
  end(): Call[] {
    this.#worker.onmessage = null
    this.#worker.terminate()
    const calls = [
      ...this.#calls.values(),
    ]
    this.#calls.clear()
    return calls
  }
}

async function answer(need: Need, uploaded: (number: number) => void): Promise<unknown> {
  switch (need.need) {
    case 'mark':
      return await readMark(need.number)
    case 'marked':
      return await markedNumbers()
    case 'forgotten':
      return await forgottenNumbers()
    case 'forget': {
      const channel = new BroadcastChannel('y3p')
      try {
        await lockEverywhere(channel, need.number)
        return await forgetNumber(need.number, need.erase)
      }
      finally {
        channel.close()
      }
    }
    case 'erased':
      return await endErasing(need.number)
    case 'lastNumber':
      return await lastNumber()
    case 'database':
      return await databaseState()
    case 'databaseOpened':
      return await databaseOpened()
    case 'stopDatabase':
      return await stopDatabase(need.place)
    case 'beginDatabase':
      return await beginDatabase()
    case 'useDatabase':
      return await useDatabase(need.place)
    case 'endOldDatabase':
      return await endOldDatabase()
    case 'upload':
      return await platform.handOver!(need.job, () => uploaded(need.job.number))
    case 'login':
      // Loaded only then: few vaults need it, and the popup opens faster without it.
      return await (await import('../sync/sign-in')).loginFor(need.account, need.ended)
    case 'maySend':
      return await platform.permissions.maySend?.() ?? true
  }
}

/** A call for a worker of its own, which takes the bytes and ends after it. */
async function once<K extends 'key' | 'create' | 'takeSecondCopy' | 'keepDatabase' | 'forget' | 'removeVault' | 'putBack' | 'doubtExport' | 'deleteForGood' | 'erase' | 'copyToNew' | 'replaceDatabase'>(name: K, ...args: Parameters<Calls[K]>): Promise<Awaited<ReturnType<Calls[K]>>> {
  const line = new Line()
  try {
    return await line.call(name, args, {
      transfer: bytesIn(args).map(({ buffer }) => buffer as ArrayBuffer),
    })
  }
  finally {
    line.end()
  }
}

/** A vault that this page has open. */
interface Hold {
  /** Until a new password follows a normal kit, which approves it. `next`: the interval to start then, or `saved` for that in the settings. */
  recovery?: { next: LockAfter | 'saved', kit: Uint8Array }
  key: Uint8Array
  until: number
  /**
   * Its value in `platform.session`. If that goes, the vault locks. `null` if there is none, because it
   * could not be written: then the vault is open in this page alone, and no alarm knows of it.
   */
  value: string | null
  /** On a website: `locksOf` when it was opened. */
  locks?: number
}

/** On a website, in milliseconds: how long the page may be hidden, or its timers may stand still. */
const AWAY = 5 * MINUTE
/** How often it looks. A browser can make that a minute in a hidden page. */
const LOOK = 10_000

/** For what Chrome itself refuses. */
function vaultError(cause: unknown): VaultError {
  return cause instanceof VaultError
    ? cause
    : new VaultError(codeOf(cause), { cause })
}

function fail(cause: unknown): never {
  throw vaultError(cause)
}

const pause = (ms: number) => new Promise(resolve => setTimeout(resolve, ms))

/** One per page. Keeps the session keys of the vaults that this page has open. */
export function openVaults(): Vaults {
  const channel = new BroadcastChannel('y3p')
  let previewing: { until: number, cancel: () => void } | undefined
  const lookups = new Set<{ credential?: Typed }>()

  function cancelBackups(): void {
    for (const { credential } of lookups)
      wipe(credential)
    lookups.clear()
    previewing?.cancel()
  }

  /**
   * A worker for a backup or a vault to join, before it is on this device. Only one at a time, and for 5 minutes. A
   * call `saves` that is cut off can have saved the vault.
   */
  function startPreview(saves: (keyof Calls)[]) {
    previewing?.cancel()
    const worker = new Line()
    const closed = new AbortController()
    const timer = setTimeout(cancel, OWN_TIME)
    function cancel() {
      clearTimeout(timer)
      closed.abort()
      if (previewing?.cancel === cancel)
        previewing = undefined
      worker.end().forEach(({ name, reject }) => reject(new VaultError(saves.includes(name)
        ? 'NotKnown'
        : 'NotOpen')))
    }
    previewing = { until: Date.now() + OWN_TIME, cancel }
    return { worker, cancel, signal: closed.signal }
  }

  const forgotten = new Set<number>()
  const held = new Map<number, Hold>()
  /** The vaults for which the worker has the key of all entries with the extra lock. It goes with the worker, or when the core stops. */
  const withAll = new Set<number>()
  /** When the last wrong password was typed in this page, or it was opened, by its own clock. */
  const lastWrong = new Map<number, number>()
  const settings = shallowReactive(new Map<number, KeptSettings>())
  const seen = shallowReactive(new Map<number, Seen>())
  const isReady = ref(false)
  /** While this page starts: the vaults whose keys are here. `null` until all others were looked at. */
  const starting = ref<number[] | null>(null)
  /** Why only the second copies are shown */
  const noStore = ref<NoStore | null>(null)
  const stopped = ref<DatabaseState['stopped']>(null)
  /** Where the database was when this page opened */
  let firstPlace: Place | undefined
  const notStarted = ref<VaultErrorCode>()

  const newLine = (): Line => {
    const line = new Line()
    line.onUploaded = uploaded
    line.onStopped = () => withAll.clear()
    line.onSeen = (said) => {
      if (said.type === 'gone') {
        seen.delete(said.number)
        forget(said.number)
        return
      }
      const { number, copyFor, problem, open } = said.seen
      if (forgotten.has(number))
        return
      if (problem)
        forget(number)
      noStore.value = copyFor
      const before = seen.get(number)
      // The worker can still have a vault that was just locked.
      seen.set(number, held.has(number)
        ? said.seen
        : { ...said.seen, open: null })
      // Once, when it becomes so. A reload waits for it.
      if (platform.isWebsite && ((said.seen.removed && !before?.removed) || (open && !open.sync?.account && (!before?.open || before.open.sync?.account))))
        follow(forgetLogin(number))
      if (open && held.has(number)) {
        void keepName(number, open.name)
        // Nothing asks there.
        if (!platform.isWebsite)
          void keepHasSitePasskeys(number, open.entries.some(({ sitePasskey, inTrashSince }) => sitePasskey && inTrashSince === null)).catch(() => {})
      }
    }
    return line
  }
  let line = newLine()
  /** What a new worker still has to open. */
  let reopening = new Map<number, Promise<void>>()
  if (platform.isWebsite) {
    sealLoginsWith({
      vaults: account => [
        ...seen.values(),
      ].flatMap(({ number, open }) =>
        open?.sync?.account && accountKey(open.sync.account) === accountKey(account)
          ? [
              { number, device: open.sync.device },
            ]
          : []),
      isOver: (number, account) => {
        const now = seen.get(number)
        if (!now || now.removed)
          return true
        // A locked vault does not say.
        const used = now.open?.sync?.account
        return !!now.open && !(used && accountKey(used) === accountKey(account))
      },
      seal: async (number, plain) => {
        await reopening.get(number)
        return await line.call('sealLogin', [number, plain])
      },
      open: async (number, sealed) => {
        await reopening.get(number)
        return await line.call('openLogin', [number, sealed])
      },
    })
  }

  /** Takes the key of this page, and the shared one too. */
  function forget(number: number): void {
    if (letGo(number))
      void removeKey(number)
  }

  /** Gives what this page had, without the key. */
  function letGo(number: number): Hold | undefined {
    const hold = held.get(number)
    hold?.key.fill(0)
    hold?.recovery?.kit.fill(0)
    held.delete(number)
    return hold
  }

  /**
   * Ends the worker. A new one opens the other vaults again, and gets what the old one did not answer. What
   * is on the screen stays there meanwhile.
   */
  function restart({ isSecondTry = false } = {}): Promise<void> {
    const calls = line.end()
    withAll.clear()
    line = newLine()
    const told = isSecondTry
      ? line.call('tryAgain', [])
      : Promise.resolve()
    const opened = new Map([...held].map(([number, hold]) => [
      number,
      open(number, hold).catch(() => {}),
    ]))
    reopening = opened
    calls.forEach(call => callAgain(call, opened))
    return told
  }

  async function isReplaced(): Promise<boolean> {
    return !firstPlace || !isSamePlace((await databaseState()).place, firstPlace)
  }

  function callAgain(call: Call, opened: Map<number, Promise<void>>): void {
    const { name, args, proof, resolve, reject } = call
    const numbers = name === 'copyToNew'
      ? [(args as Parameters<Calls['copyToNew']>)[0].number]
      : args.slice(0, name === 'move'
        ? 2
        : 1) as number[]
    if (isChange(call)) {
      // `null`: not known.
      const isSaved: Promise<boolean | null> = proof
        ? line.call('decide', [numbers[0]!, proof]).then(async isSaved =>
            // A new database has no drafts, so that one is gone says nothing.
            'draft' in proof && await isReplaced()
              ? null
              : isSaved)
        // The user hears it when the lists are right again.
        : Promise.all(numbers.map(number => opened.get(number))).then(() => null)
      follow(isSaved)
      isSaved.catch(() => null).then((isSaved) => {
        // The ended worker may not have come to it.
        if (isSaved !== false)
          numbers.forEach(saved => channel.postMessage({ saved } satisfies Announced))
        if (isSaved) {
          resolve(null)
        }
        else {
          reject(new VaultError(isSaved === false
            ? 'NotSaved'
            : 'NotKnown'))
        }
      })
    }
    // The key of a vault that was locked is wiped, also if it is open again.
    else if (name === 'open' && held.get(numbers[0]!)?.key !== args[1]) {
      reject(new VaultError('NotOpen'))
    }
    // These do not wait for the vault themselves.
    else if (name === 'sealLogin' || name === 'openLogin') {
      void Promise.resolve(opened.get(numbers[0]!)).then(() => line.send(call))
    }
    else {
      line.send(call)
    }
  }

  let trying: Promise<void> | undefined
  /** After `CannotOpen` in one worker, a second one tries again. If that fails too, it has only the second copies. */
  function tryAgain(): Promise<void> {
    return trying ??= restart({ isSecondTry: true }).finally(() => trying = undefined)
  }

  /** Asks the worker of this page. */
  async function askWith<K extends keyof Calls>(name: K, args: Parameters<Calls[K]>, proof?: Proof): Promise<Awaited<ReturnType<Calls[K]>>> {
    try {
      return await line.call(name, args, { proof })
    }
    catch (error) {
      if (codeOf(error) !== 'CannotOpen')
        throw error
      // The database was not open, so nothing was done.
      await tryAgain()
      return await line.call(name, args, { proof })
    }
  }
  function ask<K extends keyof Calls>(name: K, ...args: Parameters<Calls[K]>): Promise<Awaited<ReturnType<Calls[K]>>> {
    return askWith(name, args)
  }

  /** Shows a vault that is locked, or opened already. If nobody can tell its state now, it is a locked one. */
  async function look(number: number, id?: string): Promise<void> {
    try {
      await ask('look', number, id)
    }
    catch {
      if (!seen.has(number)) {
        seen.set(number, closed(number))
      }
    }
  }

  function hide(number: number): void {
    const known = seen.get(number)
    if (known)
      seen.set(number, { ...known, open: null })
  }

  async function open(number: number, hold: Hold): Promise<void> {
    if (held.get(number) !== hold)
      letGo(number)
    if (platform.isWebsite)
      hold.locks ??= locksOf(number)
    held.set(number, hold)
    try {
      await ask('open', number, hold.key)
    }
    catch (error) {
      if (held.get(number) === hold) {
        // Not taken from the other pages: the reason may be only here, or pass.
        letGo(number)
        hide(number)
        await look(number)
      }
      throw error
    }
    if (held.get(number) !== hold)
      throw new VaultError('NotOpen')
  }

  /** For a vault that was just unlocked: only this page has it, until its key is kept. */
  function alone(key: Uint8Array): Hold {
    setTimeout(lockDue, OWN_TIME + 100)
    return {
      key,
      until: Date.now() + OWN_TIME,
      value: null,
    }
  }

  /** In milliseconds, from the start of this page or its last wrong password on. */
  function waitLeft(number: number, tries: number): number {
    const since = performance.now() - (lastWrong.get(number) ?? 0)
    return Math.ceil(Math.max(0, waitAfter(tries) - since))
  }

  /** A try with a password or kit for an open vault. Wrong ones count as they do on the lock screen. Wipes it. */
  async function counted(number: number, given: Typed | FromPasskey, check: () => Promise<unknown>): Promise<UnlockAnswer> {
    const hasPassword = 'password' in given && !!given.password
    try {
      checkOpen(number)
      const before = held.get(number)
      // Nobody can guess what a passkey gives.
      if ('passkey' in given) {
        await check()
      }
      else {
        const tries = await readTries(number)
        const wait = waitLeft(number, tries)
        if (wait)
          return { type: 'wait', tries, wait }
        // Before the check, as when unlocking
        await writeTries(number, tries + 1)
        try {
          await check()
        }
        catch (error) {
          if (['WrongCredential', 'PasswordTooShort'].includes(codeOf(error))) {
            lastWrong.set(number, performance.now())
            return {
              type: 'wrong',
              tries: tries + 1,
              wait: waitAfter(tries + 1),
            }
          }
          await writeTries(number, tries)
          throw vaultError(error)
        }
        await writeTries(number, 0)
        if (hasPassword)
          await noteTyped(number)
      }
      if (held.get(number) !== before)
        throw new VaultError('NotOpen')
      return { type: 'right' }
    }
    finally {
      wipe(given)
    }
  }

  /** Lets the other pages open it too, or keeps the time of "Every time". */
  async function keep(number: number, hold: Hold, lockAfter?: LockAfter): Promise<void> {
    // Recovery can reuse a number before this page has heard of its latest settings.
    lockAfter ??= (await policy(number)).lockAfter
    if (held.get(number) !== hold)
      throw new VaultError('NotOpen')
    let kept
    try {
      kept = await writeKey(number, hold.key, lockAfter)
    }
    catch (cause) {
      throw new VaultError(held.get(number) === hold
        ? 'OnlyHere'
        : 'NotOpen', { cause })
    }
    if (held.get(number) !== hold) {
      // It was let go meanwhile, perhaps without a lock that takes the key.
      if (!held.has(number))
        await removeKey(number)
      throw new VaultError('NotOpen')
    }
    Object.assign(hold, { value: kept.name, until: kept.until })
  }

  /** A shorter time counts at once, and a longer one from the next unlocking on. */
  async function shorten(number: number, lockAfter: LockAfter): Promise<void> {
    const hold = held.get(number)
    const isOwn = lockAfter === 'everyTime'
    if (hold?.value !== openName(number) || (!isOwn && Date.now() + lockAfter * MINUTE >= hold.until))
      return
    try {
      if (isOwn) {
        // Without this, it would lock here too. The other pages lock, and first: a key that is there is for all.
        Object.assign(hold, { value: null, until: Date.now() + OWN_TIME })
        setTimeout(lockDue, OWN_TIME + 100)
        channel.postMessage({ shorten: number, until: 0 } satisfies Announced)
        await platform.session.remove(openName(number))
      }
      await keep(number, hold, lockAfter)
      if (!isOwn)
        channel.postMessage({ shorten: number, until: hold.until } satisfies Announced)
    }
    catch {
      // Not longer than the user wants
      await lock(number)
    }
  }

  // Locking.

  /** Counts, so that nothing goes on with what it has read before a vault was locked. */
  let locks = 0
  /** The count at the last lock of each vault, also of one that this page did not have open. */
  const lastLock = shallowReactive(new Map<number, number>())
  /** The count when the computer was last locked. */
  let lastComputerLock = 0
  const waits = new Set<Promise<unknown>>()
  /** What must end before the page may load again, beside `waits`. */
  const unfinished = new Set<Promise<unknown>>()
  function follow(promise: Promise<unknown>): void {
    unfinished.add(promise)
    promise.catch(() => {}).finally(() => unfinished.delete(promise))
  }
  let saveDraft: Parameters<Vaults['beforeLock']>[0] = () => undefined

  /** What the worker may still do before a visible page ends it: a save that is running, or else the draft. */
  function lastWork(number: number): Promise<unknown> {
    const saving = line.saving()
    return saving
      ? Promise.race([
          saving,
          pause(1000),
        ])
      : Promise.race([
          // No mistake in it may keep the vault open.
          Promise.try(saveDraft, number).catch(() => {}),
          pause(300),
        ])
  }

  /**
   * Locks a vault in this page, whatever the others do. A frozen page gets no answer and no timer, but what
   * runs here at once still works. So a page that is not visible ends its worker at once.
   */
  function lockHere(number: number, isLeaving = false): boolean {
    lastLock.set(number, ++locks)
    const hold = held.get(number)
    // Saving the draft looks whether something has to be locked, and must not come here again.
    if (!hold || hold.until === Infinity)
      return false
    // The worker may still save, but nobody uses the login of the storage any more.
    void line.call('stopSync', [number, true]).catch(() => {})
    hold.until = Infinity
    const wait = document.visibilityState === 'visible' && !isLeaving
      ? lastWork(number)
      : undefined
    const { value } = letGo(number)!
    // On a website, nobody else has the key, and a clock that goes back would make it valid again.
    if (platform.isWebsite)
      follow(removeKey(number))
    else if (value === ownName(number))
      follow(platform.session.remove(value))
    hide(number)
    if (!wait) {
      void restart()
      return true
    }
    waits.add(wait)
    void wait.then(() => {
      waits.delete(wait)
      // The last one of several that lock at once ends it for all.
      if (!waits.size)
        void restart()
    })
    return true
  }

  /** Also lock screens and vaults that already have a key but are still opening. */
  function numbersHere(): Set<number> {
    return new Set([
      ...seen.keys(),
      ...held.keys(),
    ])
  }

  function lockForComputer(): void {
    cancelBackups()
    lastComputerLock = ++locks
    for (const number of numbersHere()) {
      if ((settings.get(number) ?? VAULT_SETTINGS).lockWithComputer && lockHere(number))
        follow(removeKey(number))
    }
  }

  /** Each page compares for itself: the time of "Every time" is not that of the others. */
  function lockDue(): void {
    for (const [number, { until }] of [...held]) {
      if (until <= Date.now())
        lockHere(number)
    }
    // Its timer stands still while the computer sleeps.
    if (previewing && previewing.until <= Date.now())
      previewing.cancel()
    if (platform.isWebsite)
      lockAway()
  }

  let hiddenAt = document.visibilityState === 'hidden'
    ? Date.now()
    : null
  let lookedAt = Date.now()
  /**
   * For a website, where nobody else looks: after the computer was asleep, while the user is away, and what another
   * page has locked. Only in this page. At once, so that one that wakes shows nothing before.
   */
  function lockAway(): void {
    const now = Date.now()
    const isLong = (since: number) => Math.abs(now - since) >= AWAY
    // The browser can also have stopped a hidden page. Nobody can tell that from a computer that was asleep.
    const wasAsleep = isLong(lookedAt)
    const isHidden = hiddenAt !== null && isLong(hiddenAt)
    lookedAt = now
    if (wasAsleep) {
      lockForComputer()
      sayAsleep()
    }
    for (const [number, { locks }] of [...held]) {
      if (locks !== locksOf(number) || (isHidden && (settings.get(number) ?? VAULT_SETTINGS).lockWhenHidden))
        lockHere(number)
    }
  }

  async function lock(number: number): Promise<void> {
    lockHere(number)
    const locking = lockEverywhere(channel, number)
    follow(locking)
    await locking.catch(fail)
  }

  function checkOpen(number: number): void {
    lockDue()
    if (!held.has(number))
      throw new VaultError('NotOpen')
  }

  async function lockIfSlept(): Promise<void> {
    lockDue()
    if (!platform.isWebsite && await hasSlept())
      await lockWithComputer(lock)
  }

  /** Locks what another page has locked, and opens what another one has unlocked. `opening` hears first which these are. */
  async function compare(opening?: (numbers: number[]) => Promise<void>): Promise<void> {
    lockDue()
    let known: [number, Hold][]
    let kept: Kept[] | undefined
    let before
    do {
      kept?.forEach(({ key }) => key?.fill(0))
      before = locks
      known = [...held].filter(([, { value }]) => value !== null)
      kept = await readKept()
    } while (before !== locks)
    const now = Date.now()
    const valid = new Map(kept.filter(({ until }) => until > now).map(value => [value.name, value]))
    kept.filter(({ name }) => !valid.has(name)).forEach(({ key }) => key?.fill(0))

    for (const [number, hold] of known) {
      const value = valid.get(hold.value!)
      if (value)
        hold.until = value.until
      else if (held.get(number) === hold)
        lockHere(number)
    }
    const looking = opening?.([
      ...valid.values(),
    ].flatMap(({ number, key }) => key
      ? number
      : []))
    await Promise.all([
      ...valid.values(),
    ].map(async ({ name, number, until, key }) => {
      if (!key)
        return
      const hold = held.get(number)
      if (!hold) {
        await open(number, { key, until, value: name }).catch(() => {})
        return
      }
      key.fill(0)
      if (hold.value !== name) {
        // "Every time" ends here, because every page may have it now.
        Object.assign(hold, { value: name, until })
        await platform.session.remove(ownName(number))
      }
    }))
    await looking
  }

  // Sync: only of vaults that can be changed here.
  const syncing = new SyncPages({
    wanted: () => new Map([
      ...seen.values(),
    ].flatMap(({ number, removed, problem, copyFor, open }) =>
      open?.sync && !removed && !problem && !copyFor && !open.readOnly
        ? [
            [number, open.sync] as const,
          ]
        : [])),
    sync: (number, wish) => ask('sync', number, wish),
    changed: (number, cursor) => ask('changed', number, cursor),
    stop: number => void ask('stopSync', number).catch(() => {}),
  })

  // Before anything is read, so that no change in between is missed.
  channel.onmessage = ({ data }: MessageEvent<Announced>) => {
    if ('saved' in data) {
      void look(data.saved, data.id)
      if (!data.isSync)
        syncing.edited(data.saved)
    }
    else if ('shorten' in data) {
      const hold = held.get(data.shorten)
      if (hold?.value === openName(data.shorten)) {
        hold.until = Math.min(hold.until, data.until)
        lockDue()
      }
    }
    else if ('check' in data) {
      lockDue()
    }
    else if ('computer' in data) {
      lockForComputer()
    }
    // The page that locks may have ended before it could remove the key.
    else if (lockHere(data.lock)) {
      follow(removeKey(data.lock))
    }
  }
  platform.session.watch((changes) => {
    if (isReady.value && Object.keys(changes).some(isOfThisPage))
      compare().catch(() => {})
    if (changes.stopped) {
      stopped.value = changes.stopped.newValue as DatabaseState['stopped'] | undefined ?? null
      // The database opens, or there is a new one.
      if (isReady.value && !stopped.value)
        readAgain().catch(() => {})
    }
  })
  platform.local.watch((changes) => {
    if (changes.forgotten?.newValue)
      hideForgotten(changes.forgotten.newValue as number[])
    // A computer lock can arrive before another read finishes, even in a frozen page.
    for (const [key, { newValue }] of Object.entries(changes)) {
      const number = settingsNumber(key)
      if (number !== null) {
        settings.set(number, {
          ...VAULT_SETTINGS,
          ...newValue as KeptSettings,
        })
      }
    }
  })
  document.addEventListener('visibilitychange', () => {
    const isVisible = document.visibilityState === 'visible'
    if (isVisible)
      lockDue()
    hiddenAt = isVisible
      ? null
      : Date.now()
    if (isVisible && isReady.value)
      lockIfSlept().then(() => compare()).then(readAgain).catch(() => {})
  })
  if (platform.isWebsite)
    setInterval(lockDue, LOOK)
  // Chrome can keep a page for its back button.
  addEventListener('pagehide', () => {
    cancelBackups()
    for (const [number, { value }] of [...held]) {
      if (platform.isWebsite || value !== openName(number))
        lockHere(number, true)
    }
  })

  // Settings.

  function policy(number: number): Promise<KeptSettings> {
    // A failed read must never turn a page-only key into a shared one.
    return readSettings(number).catch(() => ({ ...VAULT_SETTINGS, lockAfter: 'everyTime' }))
  }

  async function loadSettings(number: number): Promise<void> {
    const before = settings.get(number)
    const found = await policy(number)
    if (settings.get(number) === before)
      settings.set(number, found)
  }

  async function change(number: number, change: (now: KeptSettings) => KeptSettings): Promise<void> {
    settings.set(number, await writeSettings(number, change).catch(fail))
  }

  /** The user knows the master password now. */
  async function noteTyped(number: number): Promise<void> {
    await change(number, now => ({
      ...now,
      typedAt: Date.now(),
    })).catch(() => {})
  }

  /** The name that a locked vault shows, if the user wants that. */
  async function keepName(number: number, name: string): Promise<void> {
    const { showName, name: kept } = settings.get(number) ?? VAULT_SETTINGS
    if (showName && kept !== name) {
      await change(number, now => ({
        ...now,
        name: now.showName
          ? name
          : null,
      })).catch(() => {})
    }
  }

  function hideForgotten(numbers: number[]): void {
    for (const number of numbers) {
      if (forgotten.has(number))
        continue
      forgotten.add(number)
      seen.delete(number)
      settings.delete(number)
      lockHere(number)
    }
  }

  /** All vaults of this device. */
  async function readNumbers(): Promise<number[]> {
    const found = await ask('numbers')
    if (found.copyFor === 'NoDatabase')
      stopped.value = (await databaseState()).stopped
    noStore.value = found.copyFor
    const numbers = new Set([
      ...found.numbers,
      ...await markedNumbers(),
    ])
    hideForgotten(await forgottenNumbers())
    forgotten.forEach(number => numbers.delete(number))
    await Promise.all([...numbers].map(loadSettings))
    return [...numbers]
  }

  /** Another page may have closed before it could announce what it saved. */
  async function readAgain(): Promise<void> {
    await Promise.all((await readNumbers()).map(number => look(number)))
  }

  async function start(): Promise<void> {
    await lockIfSlept()
    firstPlace = (await databaseState()).place
    const numbers = await readNumbers()
    // The others are only read, which is fast. So they are not kept waiting, and the page knows early what it has.
    await compare(async (opening) => {
      const others = numbers.filter(number => !opening.includes(number))
      await Promise.all(others.map(number => look(number)))
      starting.value = numbers.filter(number => opening.includes(number))
    })
    await Promise.all(numbers.filter(number => !seen.has(number)).map(number => look(number)))
    isReady.value = true
    // What changed until now
    await compare()
    // Those whose page was closed in between
    for (const number of await erasingNumbers())
      await once('erase', number).then(release).catch(() => {})
  }
  start().catch(error => notStarted.value = codeOf(error))

  const inOrder = computed(() => [
    ...seen.values(),
  ].sort((a, b) => a.number - b.number))

  function problemOf(number: number): Problem {
    const problem = seen.get(number)?.problem
    if (!problem || problem === 'notShown')
      throw new VaultError('Changed')
    return problem
  }

  /** `source`: the vault that its entries are from. Whoever locks that does not want them open here. */
  async function openNew({ number, key }: { number: number, key: Uint8Array }, locksBefore: number, source = number): Promise<number> {
    // It is saved. If it cannot be opened now, it is there as a locked one.
    if (lastComputerLock > locksBefore || [number, source].some(number => (lastLock.get(number) ?? 0) > locksBefore)) {
      key.fill(0)
      await look(number)
      return number
    }
    const hold = alone(key)
    await open(number, hold).then(() => keep(number, hold)).catch(() => {})
    return number
  }

  async function forgetMissing(number: number): Promise<void> {
    await once('forget', number)
    hideForgotten([number])
    release()
  }

  async function preview(file: Blob, credential: Typed, missing?: number, target?: RestoreTarget): Promise<BackupResult> {
    const { worker, cancel, signal } = startPreview(['restoreBackup', 'copyBackup'])
    let saving = false
    /** For its extra lock, only here: the vault of the backup may not be on this device. */
    let tries = 0
    let lastTry = 0
    /** Saves a new vault once, and closes the preview then. */
    async function saveFrom<T extends { number: number, key: Uint8Array }>(save: () => Promise<T>): Promise<T> {
      if (signal.aborted || saving)
        throw new VaultError('NotOpen')
      saving = true
      let locksBefore
      let saved
      try {
        // Before the new beat hides it
        await lockIfSlept()
        if (signal.aborted)
          throw new VaultError('NotOpen')
        locksBefore = locks
        saved = await save()
      }
      finally {
        saving = false
      }
      cancel()
      await openNew(saved, locksBefore)
      return saved
    }
    /** For what the user looks at */
    async function reading<T>(call: () => Promise<T>): Promise<T> {
      lockDue()
      if (signal.aborted)
        throw new VaultError('NotOpen')
      return await call()
    }
    try {
      const shown = await worker.call('prepare', [file, credential])
      if (shown.type === 'readOnly') {
        return {
          ...shown,
          cancel,
          signal,
          show: (...asked) => reading(() => worker.call('showBackup', asked)),
          versions: (...asked) => reading(() => worker.call('backupVersions', asked)),
          version: (...asked) => reading(() => worker.call('backupVersion', asked)),
          async openBackupLock(typed) {
            try {
              const wait = Math.ceil(Math.max(0, waitAfter(tries) - (performance.now() - lastTry)))
              if (wait)
                return { type: 'wait', tries, wait }
              await reading(() => worker.call('openBackupLock', [typed]))
              tries = 0
              return { type: 'right' }
            }
            catch (error) {
              if (!['WrongCredential', 'PasswordTooShort'].includes(codeOf(error)))
                throw error
              lastTry = performance.now()
              return {
                type: 'wrong',
                tries: ++tries,
                wait: waitAfter(tries),
              }
            }
            finally {
              wipe(typed)
            }
          },
          async closeBackupLock() {
            if (!signal.aborted)
              await worker.call('closeBackupLock', [])
          },
          async copy(options) {
            try {
              const { key: _, ...copied } = await saveFrom(() => worker.call('copyBackup', [options]))
              return copied
            }
            finally {
              wipe(options)
            }
          },
        }
      }
      return {
        ...shown,
        cancel,
        signal,
        async restore(device, password) {
          try {
            const saved = await saveFrom(() => worker.call('restoreBackup', [device, password, target]))
            const { number } = saved
            // It can be the backup of another vault: then the missing one is still to be found.
            if (missing !== undefined && missing !== number && saved.kitId !== null && (await readMark(missing))?.exported?.kitId === saved.kitId)
              await forgetMissing(missing).catch(() => look(missing))
            return {
              number,
              deleted: saved.deleted,
              hasOther: saved.hasOther,
              oldCopyLeft: saved.oldCopyLeft,
              notRemoved: saved.notRemoved,
            }
          }
          finally {
            wipe(password)
          }
        },
      }
    }
    catch (error) {
      cancel()
      throw error
    }
  }

  /** Hosts that no vault uses any more. If it does not work, the next time does it. */
  function release(): void {
    void releasePermissions(() => ask('addresses')).catch(() => {})
  }

  function uploaded(number: number): void {
    syncing.uploaded(number)
  }

  /** What a call found out beside the timing */
  function heard<T extends Heard>(number: number, result: T): T {
    const view = seen.get(number)?.open?.sync
    if (view)
      syncing.hear(number, view, result)
    return result
  }

  const nameOf = (number: number) => settings.get(number)?.name ?? null

  const vaults: Vaults = {
    isReady,
    opening: computed(() => isReady.value
      ? []
      : starting.value?.filter(number => !seen.has(number)).map(number => ({
        number,
        name: nameOf(number),
      })) ?? null),

    lastLocked: number => lastLock.get(number) ?? 0,
    views: computed(() => inOrder.value.map(({ number, removed, copyFor, open }): VaultView => ({
      number,
      name: open?.name ?? nameOf(number),
      open: open !== null,
      readOnly: !!copyFor || (open?.readOnly ?? false),
      removed,
      backup: open
        ? backupOf(open, open.sync && syncing.lineOf(number, open.sync.id).state)
        : { state: 'none', kitSaved: false },
      trashDue: open?.trashDue ?? 0,
      newAccess: open?.newAccess ?? null,
      hasPasskey: open?.hasPasskey ?? false,
      sync: open?.sync
        ? syncViewOf(open.sync, syncing.lineOf(number, open.sync.id))
        : null,
    }))),

    problems: computed(() => [
      ...(notStarted.value
        ? [
            { type: 'notStarted' as const, code: notStarted.value },
          ]
        : []),
      ...(noStore.value === 'NoDatabase'
        ? [
            { type: 'noDatabase' as const, canReplace: stopped.value === 'replace' },
          ]
        : []),
      ...(noStore.value === 'DiskFull'
        ? [
            { type: 'diskFull' as const },
          ]
        : []),
      ...inOrder.value.flatMap(problemsOf),
    ]),

    entries: number => computed(() => seen.get(number)?.open?.entries ?? []),

    kit: number => computed(() => seen.get(number)?.open?.kit ?? null),

    fresh: number => computed(() => seen.get(number)?.open?.fresh ?? null),

    async openBackup(file, credential, missing) {
      const lookup = { credential }
      lookups.add(lookup)
      try {
        const here = await ask('locateBackup', file, missing)
        if (!lookups.has(lookup))
          throw new VaultError('NotOpen')
        if (here && !('copy' in here)) {
          const { number, removed } = here
          if (removed)
            return { type: 'removed', number }
          if (!held.has(number))
            return { type: 'locked', number }
          const comparison = await vaults.run(number, 'compare', file).catch((error) => {
            if (codeOf(error) !== 'Locked')
              throw error
            return null
          })
          return { type: 'compare', number, comparison }
        }
        if (!credential)
          return { type: 'kit' }
        return await preview(file, credential, missing, here ?? undefined)
      }
      finally {
        lookups.delete(lookup)
        wipe(credential)
      }
    },

    async storeProblem(number) {
      try {
        return await ask('storeProblem', number, problemOf(number))
      }
      catch (error) {
        // Another page has settled it, or it is another problem now.
        if (codeOf(error) === 'Changed')
          await look(number)
        throw error
      }
    },

    async earlierCopy(number) {
      const found = await ask('earlierCopy', number)
      return found && {
        savedAt: found.savedAt,
        file: new Blob([found.file]),
      }
    },

    async keepDatabase(choice) {
      const result = await once('keepDatabase', { ...choice })
      await look(choice.number)
      return result
    },

    forget: forgetMissing,

    async removeVault(number) {
      await lock(number)
      // A removed vault takes no drafts: every page has this long for its last ones.
      await Promise.all([
        ...waits,
        pause(500),
      ])
      await once('removeVault', number)
      // Somebody may have unlocked it meanwhile.
      await lock(number)
      await look(number)
    },

    async putBack(number) {
      const inUse = await once('putBack', number)
      await look(number)
      return inUse
        ? {
            type: 'inUse',
            number: inUse.number,
            file: new Blob([inUse.file]),
          }
        : { type: 'back' }
    },

    async deleteForGood(number) {
      await once('deleteForGood', number)
      hideForgotten([number])
      release()
    },

    async removedVaults() {
      const removed = await ask('removedVaults')
      const { hasOld: oldKept } = await databaseState()
      return removed.map(vault => ({
        ...vault,
        name: settings.get(vault.number)?.name ?? null,
        oldKept,
      }))
    },

    async doubtExport(number) {
      await once('doubtExport', number)
      await look(number)
    },

    datesOf: number => ask('datesOf', number),
    rewriteOldCopy: number => ask('look', number),

    async copyToNewVault(number, options, file) {
      try {
        const locksBefore = locks
        // Before the new beat hides it
        await lockIfSlept()
        checkOpen(number)
        const from = {
          number,
          key: held.get(number)!.key.slice(),
          file,
        }
        // Only the worker of this page can have the key of the entries with the extra lock.
        const { key, ...copied } = await (withAll.has(number)
          ? ask('copyToNew', from, options).finally(() => wipe(from))
          : once('copyToNew', from, options))
        const { lockAfter, lockWithComputer, lockWhenHidden } = await policy(number)
        await change(copied.number, now => ({
          ...now,
          lockAfter,
          lockWithComputer,
          lockWhenHidden,
        })).catch(() => {})
        await openNew({ number: copied.number, key }, locksBefore, number)
        return copied
      }
      finally {
        wipe(options)
      }
    },

    async create({ name, device, password }) {
      try {
        const locksBefore = locks
        // Before the new beat hides it
        await lockIfSlept()
        return await openNew(await once('create', { name, device, password }), locksBefore)
      }
      finally {
        wipe(password)
      }
    },

    // Only a second copy gives more than an `UnlockResult`.
    unlock: (number, credential, lockAfter, signal, onlyNow) => unlock(number, credential, lockAfter, signal, undefined, onlyNow) as Promise<UnlockResult>,
    takeSecondCopy: (choice, credential, signal, lockAfter, onlyNow) => unlock(choice.number, credential, lockAfter, signal, { ...choice }, onlyNow),

    async resetPassword(number, password, typed) {
      // Before the new beat hides it
      await lockIfSlept().catch((error) => {
        wipe([password, typed])
        throw vaultError(error)
      })
      const hold = held.get(number)
      const kit = hold?.recovery?.kit
      if (!kit && !typed) {
        wipe(password)
        throw new VaultError(hold ? 'PasswordRequired' : 'NotOpen')
      }
      const deleted = await this.run(number, 'changePassword', typed ?? {
        kit: kit!.slice(),
      }, password)
      if (!hold || held.get(number) !== hold || !hold.recovery)
        return { deleted, onlyHere: false }
      const { next } = hold.recovery
      hold.recovery.kit.fill(0)
      delete hold.recovery
      const interval = next === 'saved'
        ? (await policy(number)).lockAfter
        : next
      // A failed session write cannot undo a saved password.
      if (interval !== 'everyTime') {
        try {
          await keep(number, hold, interval)
          await platform.session.remove(ownName(number)).catch(() => {})
        }
        catch (error) {
          return { deleted, onlyHere: codeOf(error) === 'OnlyHere' }
        }
      }
      return { deleted, onlyHere: false }
    },

    async passkey(number) {
      const passkey = await ask('passkey', number)
      return passkey && {
        ...passkey,
        typedAt: (await readSettings(number)).typedAt ?? 0,
      }
    },

    async passkeyUser(number) {
      const { passkeyUser } = await writeSettings(number, now => ({
        ...now,
        passkeyUser: now.passkeyUser ?? crypto.getRandomValues(new Uint8Array(16)).toHex(),
      })).catch(fail)
      return passkeyUser!
    },

    waitFor: async number => waitLeft(number, await readTries(number)),

    async checkPassword(number, password) {
      const answer = await counted(number, { password }, async () => {
        const { key } = await once('key', number, { password })
        key.fill(0)
      })
      return answer.type === 'right'
        ? answer
        : { type: answer.type, wait: answer.wait }
    },

    openEntry: (number, entry, given) => counted(number, given, () => ask('openEntry', number, entry, given)),

    async closeEntry(number, entry) {
      if (held.has(number))
        await ask('closeEntry', number, entry)
    },

    openAll: (number, given, withPasskeys = false) => counted(number, given, async () => {
      await ask('openAll', number, given, withPasskeys)
      withAll.add(number)
    }),

    holdsAll: number => withAll.has(number),

    async closeAll(number) {
      withAll.delete(number)
      if (held.has(number))
        await ask('closeAll', number)
    },

    lock,

    async lockAll() {
      await Promise.all([
        ...numbersHere(),
      ].map(lock))
    },

    async settled() {
      while (waits.size || unfinished.size) {
        await Promise.allSettled([
          ...waits,
          ...unfinished,
        ])
      }
      // Another page may be the one that removes the key.
      for (let tries = 0; tries < 20; tries++) {
        if (!(await readTimes()).some(({ name, until }) => isOfThisPage(name) && until > Date.now()))
          return true
        await pause(50)
      }
      return false
    },

    beforeLock(given) {
      saveDraft = given
    },

    settings: number => computed(() => {
      const { lockAfter, lockWithComputer, lockWhenHidden, showName } = settings.get(number) ?? VAULT_SETTINGS
      return {
        lockAfter,
        lockWithComputer,
        showName,
        ...platform.isWebsite && { lockWhenHidden },
      }
    }),

    async changeSettings(number, changes) {
      // Before the new beat hides it
      await lockIfSlept()
      checkOpen(number)
      const name = seen.get(number)?.open?.name
      await change(number, (now) => {
        const changed = {
          ...now,
          ...changes,
        }
        return {
          ...changed,
          name: changed.showName
            ? name ?? now.name
            : null,
        }
      })
      if (changes.lockAfter !== undefined)
        await shorten(number, changes.lockAfter)
    },

    async changeDeviceSettings(changes) {
      lockDue()
      if (!held.size && [
        'showCodes',
        'clearAfter',
        'buttonDelay',
        'hideAfter',
        'passwordReminder',
      ].some(name => name in changes)) {
        throw new VaultError('NotOpen')
      }
      await deviceSettings.change(changes).catch(fail)
    },

    async run(number, name, ...args) {
      try {
        checkOpen(number)
        const before = held.get(number)
        const proof = proofOf(number, name, args)
        const sent = proof && 'passwordId' in proof
          ? [...args, proof.passwordId]
          : args
        // The types cannot say which result belongs to which name.
        const answer = await (askWith('run', [number, name, sent], proof) as Promise<any>)
        // It can wait behind a save, or read a file, and the user has locked the vault meanwhile.
        // A form that was not saved comes with what is in the vault instead.
        const isRefused = name === 'saveForm' && answer && answer.type !== 'saved'
        if ((gives(name) || isRefused) && held.get(number) !== before) {
          wipe(answer)
          // The kit was replaced, and nobody has seen the new one.
          throw new VaultError(name === 'newKit'
            ? 'NotKnown'
            : 'NotOpen')
        }
        return answer
      }
      finally {
        wipe(args)
      }
    },

    async move(from, to, ids) {
      checkOpen(from)
      checkOpen(to)
      return await ask('move', from, to, ids)
    },

    async replaceDatabase() {
      const told = inOrder.value.flatMap(problemsOf).filter((problem): problem is Loss => ['notShown', 'lacksLast', 'oldAccess'].includes(problem.type))
      try {
        await once('replaceDatabase', told)
      }
      finally {
        await readAgain()
      }
    },

    sync: number => computed(() => {
      const view = seen.get(number)?.open?.sync
      return view
        ? {
            ...view,
            ...syncing.lineOf(number, view.id),
          }
        : null
    }),

    syncNow: (number, answers) => syncing.now(number, answers),

    dismissNote(number, type) {
      const view = seen.get(number)?.open?.sync
      if (view)
        syncing.dismiss(number, view.id, type)
    },

    connect: (number, place, attempt, typed) => wiping(typed, async () => {
      checkOpen(number)
      return heard(number, await ask('connect', number, place, attempt, typed))
    }),

    connectLike: (number, other, attempt, typed) => wiping(typed, async () => {
      checkOpen(number)
      checkOpen(other)
      return heard(number, await ask('connectLike', number, other, attempt, typed))
    }),

    release,

    async giveUp(number, attempt) {
      checkOpen(number)
      await ask('giveUp', number, attempt)
      release()
    },

    async devices(number) {
      checkOpen(number)
      return heard(number, await ask('devices', number))
    },

    async removeDevices(number, ids, shown) {
      checkOpen(number)
      return heard(number, await ask('removeDevices', number, ids, shown))
    },

    async trust(number, ids) {
      checkOpen(number)
      return heard(number, await ask('trust', number, ids))
    },

    stopEverywhere: (number, files, typed) => wiping(typed, async () => {
      checkOpen(number)
      const result = heard(number, await ask('stopEverywhere', number, files, typed))
      release()
      return result
    }),

    forgetQuestion(number) {
      if (seen.get(number)?.open)
        void ask('forgetQuestion', number).catch(() => {})
    },

    moveTo: (number, place, typed) => wiping(typed, async () => {
      checkOpen(number)
      const result = await ask('moveTo', number, place, typed)
      release()
      return result.type === 'same' || result.type === 'notEmpty' || result.type === 'here'
        ? result
        : heard(number, result)
    }),

    async stayHere(number) {
      checkOpen(number)
      await ask('stayHere', number)
      release()
    },

    changeLogin: (number, login, typed) => wiping(typed, async () => {
      checkOpen(number)
      const result = heard(number, await ask('changeLogin', number, login, typed))
      release()
      return result
    }),

    updateCode: (number, device, typed) => wiping(typed, async () => {
      checkOpen(number)
      return await ask('updateCode', number, device, typed)
    }),

    async readUpdate(number, code, password) {
      checkOpen(number)
      return await ask('readUpdate', number, code, password).finally(() => wipe([code, password]))
    },

    async follow(number, code, password) {
      checkOpen(number)
      const result = heard(number, await ask('follow', number, code, password).finally(() => wipe([code, password])))
      release()
      return result
    },

    async leaveOld(number, files, isSure) {
      checkOpen(number)
      const result = heard(number, await ask('leaveOld', number, files, isSure))
      release()
      return result
    },

    async disconnect(number) {
      checkOpen(number)
      await ask('disconnect', number)
      release()
    },

    pairing: (number, typed) => wiping(typed, async () => {
      checkOpen(number)
      const before = held.get(number)
      const made = await ask('pairing', number, typed)
      // It opens the way to the vault.
      if (held.get(number) !== before)
        throw new VaultError('NotOpen')
      return heard(number, made)
    }),

    async prepareJoin(from) {
      const { worker, cancel, signal } = startPreview(['join'])
      try {
        const preview = await worker.call('prepareJoin', [from])
        return {
          ...preview,
          cancel,
          signal,
          async join(typed, device) {
            try {
              // Before the new beat hides it
              await lockIfSlept()
              if (signal.aborted)
                throw new VaultError('NotOpen')
              const locksBefore = locks
              const joined = await worker.call('join', [typed, device])
              if (joined.type !== 'joined')
                return joined
              cancel()
              const { key, number, ...rest } = joined
              await openNew({ number, key }, locksBefore)
              return { ...rest, number }
            }
            finally {
              wipe(typed)
            }
          },
        }
      }
      catch (error) {
        cancel()
        throw error
      }
      finally {
        wipe(from)
      }
    },
  }

  return vaults

  /** Wipes what the user typed for it, also if the vault was locked before. */
  async function wiping<T>(typed: Typed, run: () => Promise<T>): Promise<T> {
    try {
      return await run()
    }
    finally {
      wipe(typed)
    }
  }

  async function unlock(number: number, credential: Typed | FromPasskey, lockAfter: LockAfter | undefined, signal?: AbortSignal, recover?: Choice, onlyNow = false): Promise<TakeResult> {
    const hasPassword = 'password' in credential && !!credential.password
    // The worker gets the other one.
    const kit = 'kit' in credential
      ? credential.kit.slice()
      : null
    try {
      const computerLockBefore = lastComputerLock
      // Before the new beat hides it
      await lockIfSlept()
      const locksBefore = locks
      const tries = await readTries(number)
      // Nobody can guess what a passkey gives.
      const isTyped = !('passkey' in credential)
      const wait = isTyped
        ? waitLeft(number, tries)
        : 0
      if (wait)
        return { type: 'wait', wait }
      // Before the check: closing the page does not help.
      if (isTyped)
        await writeTries(number, tries + 1)
      // What to go back to if nobody can check it
      let triesBefore = tries
      /** What was saved, whatever happens after it */
      let taken: Settled & { needsPassword: boolean } | undefined
      try {
        const { key, needsPassword, shown, ...settled } = recover
          ? {
              ...await once('takeSecondCopy', recover, credential as Typed),
              shown: null,
            }
          : await once('key', number, credential)
        if (recover)
          taken = { ...settled as Settled, needsPassword }
        if (isTyped) {
          triesBefore = 0
          await writeTries(number, triesBefore)
        }
        const computerLocked = lastComputerLock !== computerLockBefore && (settings.get(number) ?? VAULT_SETTINGS).lockWithComputer
        if (signal?.aborted || computerLocked || (lastLock.get(number) ?? 0) > locksBefore) {
          key.fill(0)
          throw new VaultError('NotOpen')
        }
        const hold = alone(key)
        if (needsPassword && kit) {
          hold.recovery = {
            next: lockAfter ?? 'saved',
            kit: kit.slice(),
          }
        }
        const cancel = () => {
          if (held.get(number) === hold && (!needsPassword || hold.recovery !== undefined))
            lockHere(number)
        }
        signal?.addEventListener('abort', cancel, { once: true })
        await open(number, hold)
        if (!onlyNow && lockAfter !== undefined && settings.get(number)?.lockAfter !== lockAfter) {
          await change(number, (now) => {
            if (held.get(number) !== hold)
              throw new VaultError('NotOpen')
            return { ...now, lockAfter }
          }).catch(() => {})
        }
        const interval = needsPassword
          ? 'everyTime'
          : lockAfter ?? (await policy(number)).lockAfter
        // The form has gone. Sending a shared key commits the unlock, even if this page never gets the reply.
        if (!needsPassword)
          signal?.removeEventListener('abort', cancel)
        await keep(number, hold, interval)
        // Nothing waits for it: if it is lost, the password is only asked for earlier.
        if (hasPassword)
          void noteTyped(number)
        // If this fails, the page asks for the new password as before.
        if (shown !== null)
          void ask('run', number, 'passwordShown', [shown]).catch(() => {})
        return {
          ...settled,
          type: needsPassword
            ? 'newPassword'
            : 'open',
        }
      }
      catch (error) {
        const code = codeOf(error)
        if (taken) {
          const { needsPassword, ...settled } = taken
          return code === 'OnlyHere'
            ? {
                ...settled,
                type: needsPassword ? 'newPassword' : 'open',
                onlyHere: true,
              }
            : { ...settled, type: 'locked' }
        }
        if (isTyped && (code === 'WrongCredential' || code === 'PasswordTooShort')) { // Shorter than any can be
          lastWrong.set(number, performance.now())
          return {
            type: 'wrong',
            tries: tries + 1,
            wait: waitAfter(tries + 1),
          }
        }
        if (isTyped)
          await writeTries(number, triesBefore)
        throw error
      }
    }
    catch (error) {
      const code = codeOf(error)
      switch (code) {
        case 'copyNewer':
        case 'copyDifferent':
        case 'olderThanMark':
        case 'missing':
          await look(number)
          return { type: 'problem', verdict: code }
        default:
          throw vaultError(error)
      }
    }
    finally {
      wipe([credential, kit])
    }
  }

  function proofOf(number: number, name: Name, [first]: unknown[]): Proof | undefined {
    if (name === 'saveForm')
      return { draft: (first as FormState).draft }
    if (name === 'changePassword') {
      return {
        passwordSet: seen.get(number)?.open?.passwordSet,
        passwordId: crypto.randomUUID(),
      }
    }
  }
}

function problemsOf({ number, problem, lacksLast, hasOldAccess, secondCopyFailed, oldCopyLeft, open }: Seen): VaultProblem[] {
  const problems: VaultProblem[] = []
  if (problem === 'notShown')
    problems.push({ type: problem, number })
  else if (problem)
    problems.push({ type: 'verdict', number, verdict: problem })
  if (lacksLast)
    problems.push({ type: 'lacksLast', number })
  if (hasOldAccess)
    problems.push({ type: 'oldAccess', number })
  if (secondCopyFailed)
    problems.push({ type: 'secondCopy', number })
  if (oldCopyLeft)
    problems.push({ type: 'oldCopy', number })
  if (open?.clock === 'wrong')
    problems.push({ type: 'clock', number })
  if (open?.savedLater)
    problems.push({ type: 'savedLater', number, savedAt: open.savedLater })
  return problems
}
