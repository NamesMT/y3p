import type { EntryView, Outcome, Shown, VaultView } from '@local/ui'
import type { EntryType, HistoryField } from '@y3p/core'
import type { Ref } from 'vue'
import type { Vaults } from './vault/client'
import { ref, shallowRef, watch } from 'vue'
import { copy as copyText } from './clipboard'

/** In milliseconds */
const SHOWN = 30_000
const SAID = 10_000

/** Where each kind has its secret. */
export const secretFields: Record<EntryType, HistoryField> = { code: 'otp', password: 'password', token: 'token' }

type What = 'secret' | 'notes' | 'code'

interface Entries {
  /** What is on the screen now, by the id of the entry. All of it goes when the vault locks. */
  shown: Readonly<Ref<Readonly<Record<string, Shown>>>>
  notes: Readonly<Ref<Readonly<Record<string, string>>>>
  /** Of passwords that have a one-time code beside them. */
  codes: Readonly<Ref<Readonly<Record<string, Shown>>>>
  outcome: Ref<Outcome | null>
  /** Gives what it says in `outcome`, or `null` if there is nothing to say: something else was copied since. */
  copy: (id: string, what?: 'secret' | 'code') => Promise<Outcome | null>
  /** Until `hide`, or for 30 seconds. A code is followed by the next one. */
  show: (id: string, what?: What) => Promise<void>
  /** Without an id, of all entries. */
  hide: (what?: What, id?: string) => void
}

/** Copies and shows the secrets of the current vault. Each is fetched for that alone. */
export function useEntries(vaults: Vaults, current: Readonly<Ref<VaultView | null>>, entries: Readonly<Ref<EntryView[]>>): Entries {
  const shown = shallowRef<Record<string, Shown>>({})
  const notes = shallowRef<Record<string, string>>({})
  const outcome = ref<Outcome | null>(null)
  const codes = shallowRef<Record<string, Shown>>({})
  const places = { secret: shown, notes, code: codes }
  /** What the user wants to see, by kind and id: an answer for anything else is late. */
  const wanted = new Map<string, { what: What, id: string, timers: Set<ReturnType<typeof setTimeout>> }>()
  let copies = 0

  function secretOf(id: string, what: 'secret' | 'code'): Promise<Shown> {
    const kind = entries.value.find(entry => entry.id === id)?.kind
    const { number } = current.value!
    return kind === 'code' || what === 'code'
      ? vaults.run(number, 'code', id)
      : vaults.run(number, 'secret', id, secretFields[kind ?? 'password'])
  }

  async function fetchFor(key: string): Promise<void> {
    const want = wanted.get(key)
    if (!want)
      return
    const { what, id, timers } = want
    try {
      if (what === 'notes') {
        // An entry without notes has no version of them.
        const found = await vaults.run(current.value!.number, 'secret', id, 'notes').catch((error) => {
          if (error.code === 'NotFound')
            return { text: '' }
          throw error
        })
        if (wanted.get(key) === want && 'text' in found)
          notes.value = { ...notes.value, [id]: found.text }
        return
      }
      const found = await secretOf(id, what)
      if (wanted.get(key) !== want)
        return
      places[what].value = { ...places[what].value, [id]: found }
      if ('until' in found)
        timers.add(setTimeout(fetchFor, Math.max(0, found.until - Date.now()), key))
    }
    catch {
      if (wanted.get(key) === want)
        hide(what, id)
    }
  }

  function hide(what?: What, id?: string): void {
    for (const [key, want] of [...wanted]) {
      if ((what && want.what !== what) || (id && want.id !== id))
        continue
      want.timers.forEach(clearTimeout)
      wanted.delete(key)
      const { [want.id]: _, ...rest } = places[want.what].value as Record<string, any>
      places[want.what].value = rest
    }
  }

  // Before anything is drawn: a locked vault leaves nothing here.
  watch([
    () => current.value?.number,
    () => current.value?.open,
  ], () => {
    copies++
    outcome.value = null
    hide()
  }, { flush: 'sync' })

  // Somebody may have changed what is on the screen.
  watch(entries, () => {
    for (const key of [
      ...wanted.keys(),
    ])
      void fetchFor(key)
  })

  watch(outcome, (now, _, onCleanup) => {
    if (now?.type !== 'copied')
      return
    const timer = setTimeout(() => outcome.value = null, SAID)
    onCleanup(() => clearTimeout(timer))
  })

  return {
    shown,
    notes,
    codes,
    outcome,

    async copy(id, what = 'secret') {
      const turn = ++copies
      outcome.value = null
      let said: Outcome = { id, type: 'copyFailed' }
      try {
        const fetching = secretOf(id, what)
        if (await copyText(fetching.then((found) => {
          // The last click counts, and nothing of a vault that was locked since is copied.
          if (turn !== copies)
            throw new Error('Late')
          return 'code' in found
            ? found.code
            : found.text
        }))) {
          const found = await fetching
          said = {
            id,
            type: 'copied',
            until: 'code' in found
              ? found.until
              : null,
          }
        }
      }
      catch {}
      if (turn !== copies)
        return null
      return outcome.value = said
    },

    async show(id, what = 'secret') {
      hide(what, id)
      const key = `${what} ${id}`
      const timers = new Set([
        setTimeout(hide, SHOWN, what, id),
      ])
      wanted.set(key, { what, id, timers })
      await fetchFor(key)
    },

    hide,
  }
}
