import type { EntryView, Outcome, RecoveryCodeView, Shown, VaultView } from '@local/ui'
import type { EntryType, HistoryField } from '@y3p/core'
import type { Ref } from 'vue'
import type { Locked } from './useLocked'
import type { Vaults } from './vault/client'
import { waits } from '@local/ui'
import { ref, shallowRef, watch } from 'vue'
import { copy as copyText } from './clipboard'
import { codeOf } from './vault/protocol'

/** In milliseconds */
const SAID = 10_000

/** Where each kind has its secret. */
export const secretFields: Record<EntryType, HistoryField> = { code: 'otp', password: 'password', token: 'token' }

type What = 'secret' | 'notes' | 'code' | 'recoveryCodes'

interface Entries {
  /** What is on the screen now, by the id of the entry. All of it goes when the vault locks. */
  shown: Readonly<Ref<Readonly<Record<string, Shown>>>>
  notes: Readonly<Ref<Readonly<Record<string, string>>>>
  /** Of passwords that have a one-time code beside them. */
  codes: Readonly<Ref<Readonly<Record<string, Shown>>>>
  recoveryCodes: Readonly<Ref<Readonly<Record<string, RecoveryCodeView[]>>>>
  /** The secrets that did not open the last time, although the key was right */
  unreadable: Ref<Readonly<Record<string, HistoryField[]>>>
  outcome: Ref<Outcome | null>
  /** Gives what it says in `outcome`, or `null` if there is nothing to say: something else was copied since, or the user did not open the extra lock. */
  copy: (id: string, what?: 'secret' | 'code') => Promise<Outcome | null>
  /** Until `hide`, or for as long as the user chose. A code is followed by the next one, but not with the extra lock. */
  show: (id: string, what?: What) => Promise<void>
  /** Marks a recovery code as used, or takes that back: only then is the user asked for the extra lock. */
  mark: (id: string, code: string, used: boolean) => Promise<void>
  /** Without an id, of all entries. */
  hide: (what?: What, id?: string) => void
}

/** Copies and shows the secrets of the current vault. Each is fetched for that alone. With the extra lock, the user is asked each time. */
export function useEntries(vaults: Vaults, { withKey }: Pick<Locked, 'withKey'>, current: Readonly<Ref<VaultView | null>>, entries: Readonly<Ref<EntryView[]>>): Entries {
  const shown = shallowRef<Record<string, Shown>>({})
  const notes = shallowRef<Record<string, string>>({})
  const outcome = ref<Outcome | null>(null)
  const codes = shallowRef<Record<string, Shown>>({})
  const recoveryCodes = shallowRef<Record<string, RecoveryCodeView[]>>({})
  const places = {
    secret: shown,
    notes,
    code: codes,
    recoveryCodes,
  }
  /** What the user wants to see, by kind and id: an answer for anything else is late. */
  const wanted = new Map<string, { what: What, id: string, timers: Set<ReturnType<typeof setTimeout>>, isNew: boolean, /** Of an entry with the extra lock: how it was when the user gave the key */ entry?: string }>()
  const unreadable = shallowRef<Record<string, HistoryField[]>>({})
  let copies = 0

  const find = (id: string) => entries.value.find(entry => entry.id === id)
  function fieldOf(id: string, what: What): HistoryField {
    switch (what) {
      case 'notes':
        return what
      case 'code':
        return 'otp'
      case 'recoveryCodes':
        return 'siteRecoveryCodes'
      default:
        return secretFields[find(id)?.kind ?? 'password']
    }
  }
  const stateOf = (id: string) => JSON.stringify(find(id))
  /** The entry of which this page is marking a recovery code now. That changes only the date, and the list stays on the screen. */
  let marking: string | null = null
  /** Asks the user if it has the extra lock. */
  function withLock<T>(id: string, what: What, run: () => Promise<T>): Promise<T> {
    const field = fieldOf(id, what)
    const others = unreadable.value[id]?.filter(one => one !== field) ?? []
    unreadable.value = { ...unreadable.value, [id]: others }
    return withKey(current.value!.number, { entry: id }, run).catch((error) => {
      if (codeOf(error) === 'Damaged') {
        unreadable.value = {
          ...unreadable.value,
          [id]: [...others, field],
        }
      }
      throw error
    })
  }

  function secretOf(id: string, what: Exclude<What, 'notes'>): Promise<Shown> {
    const field = fieldOf(id, what)
    const { number } = current.value!
    return field === 'otp'
      ? vaults.run(number, 'code', id)
      : vaults.run(number, 'secret', id, field)
  }
  /** An entry without notes has no version of them. */
  function notesOf(id: string): Promise<Shown> {
    return vaults.run(current.value!.number, 'secret', id, 'notes').catch((error) => {
      if (error.code === 'NotFound')
        return { text: '' }
      throw error
    })
  }

  /** `asks`: only for what the user has just clicked */
  async function fetchFor(key: string, asks = false): Promise<void> {
    const want = wanted.get(key)
    if (!want)
      return
    const { what, id, timers } = want
    const read = () => what === 'notes'
      ? notesOf(id)
      : secretOf(id, what)
    try {
      const found = asks
        ? await withLock(id, what, read)
        : await read()
      if (wanted.get(key) !== want)
        return
      want.isNew = false
      want.entry = find(id)?.sealed.includes(fieldOf(id, what))
        ? stateOf(id)
        : undefined
      if (what === 'notes') {
        if ('text' in found)
          notes.value = { ...notes.value, [id]: found.text }
        return
      }
      if (what === 'recoveryCodes') {
        if ('codes' in found)
          recoveryCodes.value = { ...recoveryCodes.value, [id]: found.codes ?? [] }
        return
      }
      places[what].value = { ...places[what].value, [id]: found }
      if ('until' in found) {
        const next = want.entry === undefined
          ? () => fetchFor(key)
          : () => hide(what, id)
        timers.add(setTimeout(next, Math.max(0, found.until - Date.now())))
      }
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
    unreadable.value = {}
    hide()
  }, { flush: 'sync' })

  // Somebody may have changed what is on the screen.
  watch(entries, () => {
    for (const [key, want] of [...wanted]) {
      const { what, id, isNew, entry } = want
      // The user is perhaps being asked.
      if (isNew)
        continue
      if (entry === undefined)
        void fetchFor(key)
      // Nobody has the key any more.
      else if (what === 'recoveryCodes' && marking === id)
        want.entry = stateOf(id)
      else if (entry !== stateOf(id))
        hide(what, id)
    }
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
    recoveryCodes,
    unreadable,
    outcome,

    async copy(id, what = 'secret') {
      const turn = ++copies
      outcome.value = null
      let said: Outcome = { id, type: 'copyFailed' }
      try {
        const fetching = withLock(id, what, () => secretOf(id, what))
        const isCopied = await copyText(fetching.then((found) => {
          // The last click counts, and nothing of a vault that was locked since is copied.
          if (turn !== copies)
            throw new Error('Late')
          return 'code' in found
            ? found.code
            : found.text
        }))
        const found = await fetching
        if (isCopied) {
          said = {
            id,
            type: 'copied',
            until: 'code' in found
              ? found.until
              : null,
          }
        }
      }
      catch (error) {
        if (codeOf(error) === 'GivenUp')
          return null
      }
      if (turn !== copies)
        return null
      return outcome.value = said
    },

    async show(id, what = 'secret') {
      hide(what, id)
      const key = `${what} ${id}`
      const want = {
        what,
        id,
        timers: new Set<ReturnType<typeof setTimeout>>(),
        isNew: true,
      }
      wanted.set(key, want)
      await fetchFor(key, true)
      // The user may have taken some time for the extra lock.
      if (wanted.get(key) === want)
        want.timers.add(setTimeout(hide, waits.shown, what, id))
    },

    async mark(id, code, used) {
      const run = () => vaults.run(current.value!.number, 'markRecoveryCode', id, code, used)
      if (used) {
        marking = id
        try {
          await run()
        }
        finally {
          marking = null
        }
      }
      else {
        await withLock(id, 'recoveryCodes', run)
      }
      // With the extra lock, nobody can fetch them again.
      const held = recoveryCodes.value[id]
      if (held && used) {
        recoveryCodes.value = {
          ...recoveryCodes.value,
          [id]: held.map(one => one.id === code
            ? { ...one, used }
            : one),
        }
      }
      else if (wanted.get(`recoveryCodes ${id}`)?.entry !== undefined) {
        hide('recoveryCodes', id)
      }
    },

    hide,
  }
}
