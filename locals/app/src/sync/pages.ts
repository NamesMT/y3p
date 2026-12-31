import type { SyncNote } from '@local/ui'
import type { SyncView } from '../vault/protocol'
import type { SyncResult } from './calls'
import type { GivenAnswer } from './merge'
import type { Heard, Note, Notes } from './notes'
import type { SyncStatus, TimingOptions } from './timing'
import { computed, ref, shallowReactive, watch } from 'vue'
import { platform } from '../platform'
import { markedNumbers, syncedName } from '../vault/marks'
import { VaultError } from '../vault/protocol'
import { dismissed, notesAfter } from './notes'
import { untilAnswered } from './question'
import { SyncTiming } from './timing'

// Sync in one page: which vaults it syncs now, and what all pages say about it.

const EDIT_DELAY = 2000

interface Options {
  /** The open vaults that sync, with what is known of their storage. */
  wanted: () => Map<number, SyncView>
  sync: (number: number, wish: Parameters<TimingOptions['sync']>[0]) => Promise<SyncResult>
  changed: (number: number, cursor: string | null) => ReturnType<TimingOptions['changed']>
  stop: (number: number) => void
}

/** What `platform.session` has. It has only random ids of what is in the vault. */
interface Kept extends SyncStatus, Notes {
  /** Of the storage: see `SyncView`. */
  id: string
}

interface Running {
  id: string
  timing: SyncTiming
}

const nameOf = (number: number): string => `sync-${number}`

/** The last full sync, in `platform.local`, so that it is still known after a new start of Chrome. */
interface LastSync {
  /** Of the storage, as in `Kept` */
  id: string
  at: number
}

export class SyncPages {
  readonly #running = new Map<number, Running>()
  readonly #kept = shallowReactive(new Map<number, Kept>())
  readonly #last = shallowReactive(new Map<number, LastSync>())
  readonly #busy = shallowReactive(new Set<number>())
  readonly #results = shallowReactive(new Map<number, SyncResult>())
  /** This page can close at any moment. */
  readonly #handsOver = platform.handOver !== null

  constructor(private readonly options: Options) {
    const take = (values: Record<string, unknown>) => {
      for (const [name, value] of Object.entries(values)) {
        const number = /^sync-(\d+)$/.exec(name)?.[1]
        if (number && value)
          this.#kept.set(Number(number), value as Kept)
      }
    }
    platform.session.watch(changes =>
      take(Object.fromEntries(Object.entries(changes).map(([name, { newValue }]) => [name, newValue]))))
    // By name: the session also has the keys and the logins.
    markedNumbers().then(numbers => platform.session.get(numbers.map(nameOf))).then((values) => {
      // What came meanwhile is newer.
      take(Object.fromEntries(Object.entries(values).filter(([name]) => !this.#kept.has(Number(name.slice(5))))))
    }).catch(() => {})
    platform.local.get(null).then((values) => {
      for (const [name, value] of Object.entries(values)) {
        const number = /^synced-(\d+)$/.exec(name)?.[1]
        if (number)
          this.#last.set(Number(number), value as LastSync)
      }
    }).catch(() => {})

    addEventListener('online', () => this.#running.forEach(({ timing }) => timing.reconnected()))

    const isVisible = ref(document.visibilityState === 'visible')
    document.addEventListener('visibilitychange', () => {
      isVisible.value = document.visibilityState === 'visible'
    })
    const wanted = computed(() => isVisible.value
      ? options.wanted()
      : new Map<number, SyncView>())
    watch(wanted, now => this.#follow(now), { immediate: true, flush: 'sync' })
  }

  #follow(wanted: Map<number, SyncView>): void {
    for (const [number, { id, timing }] of [...this.#running]) {
      if (wanted.get(number)?.id === id)
        continue
      this.#running.delete(number)
      this.#busy.delete(number)
      timing.end()
    }
    for (const [number, view] of wanted) {
      if (!this.#running.has(number))
        this.#start(number, view)
    }
  }

  #keep(number: number, id: string, told: Partial<Kept>): void {
    const kept: Kept = {
      ...this.#keptOf(number, id),
      ...told,
    }
    this.#kept.set(number, kept)
    void platform.session.set({ [nameOf(number)]: kept }).catch(() => {})
    if (told.at) {
      void platform.local.set({
        [syncedName(number)]: { id, at: told.at } satisfies LastSync,
      }).catch(() => {})
    }
  }

  #keptOf(number: number, id: string): Kept {
    const kept = this.#kept.get(number)
    return kept?.id === id
      ? kept
      : {
          id,
          state: { type: 'waiting' },
          at: null,
          notes: [],
          hidden: [],
        }
  }

  #start(number: number, { id, address, device }: SyncView): void {
    const { sync, changed, stop } = this.options
    const timing: SyncTiming = new SyncTiming({
      sync: wish => sync(number, wish),
      changed: cursor => changed(number, cursor),
      stop: () => stop(number),
      lead: signal => new Promise((resolve, reject) => {
        navigator.locks.request(`sync-wait-${number}`, { signal }, async () => {
          resolve()
          // Until this page is hidden, locks the vault or closes.
          await new Promise<void>(end => signal.aborted
            ? end()
            : signal.addEventListener('abort', () => end(), { once: true }))
        }).catch(reject)
      }),
      untilAnswered: signal => untilAnswered(number, signal),
      tell: told => this.#keep(number, id, told),
      onBusy: (isBusy) => {
        if (this.#running.get(number)?.timing !== timing)
          return
        if (isBusy)
          this.#busy.add(number)
        else
          this.#busy.delete(number)
      },
      hasPermission: () => platform.permissions.has(address),
      isOnline: () => navigator.onLine,
      onResult: (result) => {
        this.#results.set(number, result)
        this.hear(number, { id, device }, result)
      },
      editDelay: this.#handsOver
        ? 0
        : EDIT_DELAY,
      handsOver: this.#handsOver,
    })
    // Before it starts: it says at once that it is busy.
    this.#running.set(number, { id, timing })
    timing.start()
  }

  /** What this page handed over is done. */
  uploaded(number: number): void {
    this.#running.get(number)?.timing.uploaded()
  }

  edited(number: number): void {
    this.#running.get(number)?.timing.edited()
  }

  async now(number: number, answers?: GivenAnswer[]): Promise<SyncResult> {
    const running = this.#running.get(number)
    if (!running)
      throw new VaultError('NotOpen')
    return await running.timing.now(answers)
  }

  /** Also what something else than the timing found out. A later sync does not say all of it again. */
  hear(number: number, { id, device }: Pick<SyncView, 'id' | 'device'>, result: Heard): void {
    const { notes, hidden } = this.#keptOf(number, id)
    const before = { notes, hidden }
    const after = notesAfter(before, result, device)
    if (after !== before)
      this.#keep(number, id, after)
  }

  /** The user has read it. */
  dismiss(number: number, id: string, type: SyncNote['type']): void {
    this.#keep(number, id, dismissed(this.#keptOf(number, id), type))
  }

  lineOf(number: number, id: string): SyncStatus & { isBusy: boolean, notes: Note[], result: SyncResult | null } {
    const { state, at, notes } = this.#keptOf(number, id)
    const last = this.#last.get(number)
    return {
      state,
      at: at ?? (last?.id === id
        ? last.at
        : null),
      notes,
      isBusy: this.#busy.has(number),
      result: this.#results.get(number) ?? null,
    }
  }
}
