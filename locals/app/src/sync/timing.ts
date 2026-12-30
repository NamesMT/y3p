import type { SyncProblem, SyncResult } from './calls'
import type { GivenAnswer } from './merge'
import type { Stopped } from './run'

// When a page syncs one open vault. It knows nothing of the platform or of the vault, so that its tests can.

const SECOND = 1000
const MINUTE = 60 * SECOND
const HOUR = 60 * MINUTE
/** For storage that cannot say when something changed. */
const LOOK = MINUTE
/** If the background worker says nothing any more. */
const LONGEST_HANDED = 30 * SECOND
/** For files that could not be downloaded. */
const RETRY = 5 * MINUTE
const FIRST_WAIT = 5 * SECOND
const LONGEST_WAIT = 15 * MINUTE

export type SyncState
  = | { type: 'synced' }
  /** All but the files of these devices. */
    | { type: 'partly', unread: string[] }
  /** An edit is not in the storage yet. */
    | { type: 'waiting' }
  /** The background worker has it, so the popup can close. */
    | { type: 'uploading' }
  /**
   * The storage can't be used now, and this tries again by itself, at the time `next`. `device`: this computer has no
   * network. `unreachable`: nobody answers. `slow`: the answer does not come.
   */
    | { type: 'offline', why: 'device' | 'unreachable' | 'slow' | 'busy', next: number }
    | { type: 'paused', why: Stopped | SyncProblem | 'ask' | 'permission' }

/** For the line under the name of the vault. All pages share it. */
export interface SyncStatus {
  state: SyncState
  /** The last time that everything here and there was the same. */
  at: number | null
}

export interface TimingOptions {
  sync: (wish: { upload: boolean, onlyOthers: boolean, handsOver: boolean, answers?: GivenAnswer[] }) => Promise<SyncResult>
  /** See `changed` in `calls.ts`. */
  changed: (cursor: string | null) => Promise<string | null | Extract<SyncResult, { type: 'failed' | 'ended' }>>
  /** Ends what is going on. */
  stop: () => void
  /** Only one page asks the storage by itself. Resolves when it is this one, and lets go when `signal` aborts. */
  lead: (signal: AbortSignal) => Promise<void>
  /** Resolves once no page asks the user about entries any more. */
  untilAnswered: (signal: AbortSignal) => Promise<void>
  tell: (status: Partial<SyncStatus>) => void
  onBusy: (isBusy: boolean) => void
  /** Without it, Chrome treats the storage like a foreign website, and every request looks as if it were offline. */
  hasPermission: () => Promise<boolean>
  /** Whether this computer has a network. That says nothing of the internet. */
  isOnline: () => boolean
  /** Of each sync, for the page that shows what it found. */
  onResult: (result: SyncResult) => void
  /** After an edit, in milliseconds. */
  editDelay: number
  /** The background worker sends the files: see `handover.ts`. */
  handsOver: boolean
}

/** Runs from `start` until `end`. */
export class SyncTiming {
  readonly #ended = new AbortController()
  /** Something should happen earlier than planned. */
  #wake = Promise.withResolvers<void>()
  #due = 0
  /** An edit or the user wants an upload. */
  #upload = false
  /** Others already have uploaded what this vault still lacks in its own file. */
  #onlyOthers = false
  /** When that is uploaded all the same. */
  #uploadAt = Infinity
  #answers: GivenAnswer[] | undefined
  #fails = 0
  /** What was said last is why sync does not work. An edit must not hide that. */
  #isStuck = false
  /** The storage asked to be left alone until then. */
  #notBefore = 0
  /** The last upload was given to the background worker. */
  #isHanded = false
  #isLeading = false
  #isSyncing = false
  /** The storage says when something changed, so that nobody has to look. */
  #hears = false
  #cursor: string | null = null
  /** Those who wait for the next sync that starts from now on. */
  #asked: ((result: SyncResult) => void)[] = []

  constructor(private readonly options: TimingOptions) {}

  start(): void {
    void this.options.lead(this.#ended.signal).then(() => {
      this.#isLeading = true
      // What is going on plans the next one itself.
      if (!this.#isSyncing)
        this.#plan(0)
    }, () => {})
    void this.#run()
  }

  end(): void {
    this.#ended.abort()
    this.options.stop()
    this.#wake.resolve()
    this.#give({ type: 'ended' })
  }

  /** This or another page saved something that did not come from the storage. */
  edited(): void {
    this.#onlyOthers = false
    this.#upload = true
    if (!this.#isStuck)
      this.#say({ type: 'waiting' })
    // Retries keep their distance while the storage does not answer.
    if (!this.#fails)
      this.#plan(this.options.editDelay)
  }

  /** The computer has a network again. */
  reconnected(): void {
    if (this.#fails)
      this.#plan(Math.max(0, this.#notBefore - Date.now()))
  }

  /** The background worker is done. What came of it is in the storage. */
  uploaded(): void {
    this.#upload = true
    this.#plan(0)
  }

  /** The user asks, also with the answer to a question. */
  now(answers?: GivenAnswer[]): Promise<SyncResult> {
    if (this.#ended.signal.aborted)
      return Promise.resolve({ type: 'ended' })
    const { promise, resolve } = Promise.withResolvers<SyncResult>()
    this.#asked.push(resolve)
    this.#answers = answers
    this.#upload = true
    this.#plan(0)
    return promise
  }

  /** Earlier than what is planned, never later. */
  #plan(ms: number): void {
    const due = Date.now() + ms
    if (due < this.#due) {
      this.#due = due
      this.#wake.resolve()
    }
  }

  #give(result: SyncResult): void {
    this.#asked.splice(0).forEach(resolve => resolve(result))
  }

  async #run(): Promise<void> {
    while (!this.#ended.signal.aborted) {
      await this.#sync()
      await this.#wait()
    }
  }

  async #sync(): Promise<void> {
    const asked = this.#asked.splice(0)
    const wish = {
      upload: this.#upload || Date.now() >= this.#uploadAt,
      onlyOthers: this.#onlyOthers,
      // If that did not work, this page does it itself.
      handsOver: this.options.handsOver && !this.#isHanded,
      answers: this.#answers,
    }
    this.#upload = false
    this.#answers = undefined
    // Whoever plans something from now on means the next one.
    this.#due = Infinity
    let result: SyncResult
    let isAllowed = true
    let isOwn = false
    this.#isSyncing = true
    this.options.onBusy(true)
    try {
      result = await this.options.sync(wish)
      if (result.type === 'failed' && result.why === 'offline')
        isAllowed = await this.options.hasPermission()
    }
    catch {
      // The vault was locked, or changed at the same moment.
      result = { type: 'failed', why: 'busy', waitMs: 0 }
      isOwn = true
    }
    this.#isSyncing = false
    this.options.onBusy(false)
    asked.forEach(resolve => resolve(result))
    if (this.#ended.signal.aborted)
      return
    this.#plan(this.#after(result, wish.upload, isOwn))
    if (!isAllowed) {
      this.#say({ type: 'paused', why: 'permission' })
    }
    this.options.onResult(result)
  }

  #say(state: SyncState): void {
    this.#isStuck = state.type === 'offline' || state.type === 'paused'
    this.options.tell({ state })
  }

  /** What a result means. Gives how long to wait for the next sync, in milliseconds. `isOwn`: it failed here, not at the storage. */
  #after(result: SyncResult, uploaded: boolean, isOwn: boolean): number {
    switch (result.type) {
      case 'synced': {
        this.#fails = 0
        this.#isHanded = false
        this.#onlyOthers = !result.isUploaded
        if (result.isUploaded)
          this.#uploadAt = Infinity
        else if (this.#uploadAt === Infinity || uploaded)
          this.#uploadAt = Date.now() + Math.random() * HOUR
        const { unread } = result
        if (!unread.length && !result.isLost) {
          this.options.tell({
            at: Date.now(),
          })
        }
        // An edit that was made meanwhile is not in it.
        this.#say(this.#upload || result.isLost
          ? { type: 'waiting' }
          : unread.length
            ? { type: 'partly', unread }
            : { type: 'synced' })
        return Math.min(this.#next(), this.#uploadAt - Date.now(), unread.length
          ? RETRY
          : Infinity)
      }
      case 'handed':
        this.#fails = 0
        this.#isHanded = true
        this.#say({ type: 'uploading' })
        // It says when it is done.
        return LONGEST_HANDED
      case 'off':
        return Infinity
      case 'ask':
      case 'stopped':
        this.#fails = 0
        this.#upload ||= uploaded
        this.#say({
          type: 'paused',
          why: result.type === 'ask'
            ? 'ask'
            : result.why,
        })
        if (result.type === 'ask' && !result.entries.length)
          void this.#untilAnswered()
        return LONGEST_WAIT
      case 'ended':
        this.#upload ||= uploaded
        return FIRST_WAIT
      case 'failed': {
        this.#upload ||= uploaded
        const wait = Math.max(result.waitMs, Math.min(FIRST_WAIT * 2 ** this.#fails++, LONGEST_WAIT))
        const next = Date.now() + wait
        this.#notBefore = Date.now() + result.waitMs
        switch (result.why) {
          case 'offline':
          case 'slow':
            this.#say({
              type: 'offline',
              why: !this.options.isOnline()
                ? 'device'
                : result.why === 'slow'
                  ? 'slow'
                  : 'unreachable',
              next,
            })
            break
          case 'busy':
            // Once is nothing, if it passes soon.
            if (!isOwn && (this.#fails > 1 || result.waitMs > MINUTE))
              this.#say({ type: 'offline', why: 'busy', next })
            break
          case 'conflict':
            break
          default:
            this.#say({ type: 'paused', why: result.why })
        }
        return wait
      }
    }
  }

  #isWaiting = false
  async #untilAnswered(): Promise<void> {
    if (this.#isWaiting)
      return
    this.#isWaiting = true
    await this.options.untilAnswered(this.#ended.signal).catch(() => {})
    this.#isWaiting = false
    this.#plan(0)
  }

  /** When to look for changes of others, in milliseconds. */
  #next(): number {
    if (!this.#isLeading)
      return Infinity
    // Also if the server says when something changed: once a day, every file is read again.
    return this.#hears
      ? HOUR
      : LOOK
  }

  /** Until the next sync is due, or the storage says that something changed. */
  async #wait(): Promise<void> {
    const { signal } = this.#ended
    if (this.#isLeading && !this.#fails)
      void this.#listen()
    while (!signal.aborted) {
      const left = this.#due - Date.now()
      if (left <= 0)
        return
      const { promise, resolve } = Promise.withResolvers<void>()
      // A timer cannot take more than 24 days.
      const timer = setTimeout(resolve, Math.min(left, 24 * HOUR))
      await Promise.race([
        promise,
        this.#wake.promise,
      ])
      clearTimeout(timer)
      this.#wake = Promise.withResolvers()
    }
  }

  #isListening = false
  /** Asks our server to answer once something changed, again and again. */
  async #listen(): Promise<void> {
    if (this.#isListening)
      return
    this.#isListening = true
    try {
      while (!this.#ended.signal.aborted && !this.#fails) {
        const cursor = await this.options.changed(this.#cursor)
        // Storage that cannot tell, or an error: then only the time counts.
        this.#hears = typeof cursor === 'string'
        if (typeof cursor !== 'string') {
          // Another device has just ended the access of this one: the next sync says so.
          if (cursor?.type === 'failed' && cursor.why === 'refused')
            this.#plan(FIRST_WAIT)
          return
        }
        // Also the first one: something can have changed between the last sync and this.
        if (cursor !== this.#cursor)
          this.#plan(0)
        this.#cursor = cursor
        // Whatever a server answers, it is not asked without a pause.
        await new Promise(resolve => setTimeout(resolve, SECOND))
      }
    }
    catch {
      // Locked, or an error that the next sync gives too.
      this.#hears = false
    }
    finally {
      this.#isListening = false
      this.#plan(this.#next())
    }
  }
}
