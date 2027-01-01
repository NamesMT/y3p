import type { ChangedField, DraftView, FormChanges, FormValues } from '@local/ui'
import type { EntryType } from '@y3p/core'
import type { Ref } from 'vue'
import type { Unsealed } from './keys/lock'
import type { Vaults } from './vault/client'
import type { Form, FormAnswer, FormState, ShownInForm, Started } from './vault/forms'
import { newValues } from '@local/ui'
import { ref, shallowRef, watch } from 'vue'
import { copy } from './clipboard'
import { VaultError } from './vault/protocol'

// The open forms of a page, and the drafts that they leave behind. The worker seals the drafts and saves the
// forms: see `vault/forms.ts`.

/** In milliseconds: how much of what was typed can be lost at most, if the page ends without a word. */
const DELAY = 500
/** For the popup: one click beside it closes it. */
export const POPUP_DELAY = 100

export type FormResult
  /** `id`: of the entry. `null` if the answer got lost. */
  /** `unsealed`: see `FormAnswer` */
  = | { type: 'saved', id: string | null, unsealed?: Unsealed }
  // For all of these, nothing was saved, and the form stays.
  /** The user picks what stays, for `pick`. */
    | { type: 'changedElsewhere', fields: ChangedField[] }
  /** The user can save again, with `gone`. */
    | Extract<FormAnswer, { type: 'entryGone' | 'wrongSecret' }>

export interface OpenForm {
  readonly vault: number
  readonly entry: string | null
  readonly kind: EntryType
  /**
   * What `EntryForm` gets. `null` as soon as the form is closed: it was saved or discarded, or its vault was
   * locked. Then nothing of it is here any more, and the page takes it away.
   */
  readonly begin: Readonly<Ref<{ values: FormValues, changes: FormChanges } | null>>
  readonly isSaving: Readonly<Ref<boolean>>
  /** `false` while the last try to keep the changes has failed. Then they are only in this page. */
  readonly isKept: Readonly<Ref<boolean>>
  /** After every change. `{}` if nothing is changed any more. */
  change: (changes: FormChanges) => void
  /** If this throws, the form stays, unless its vault was locked: then the draft is offered later. */
  save: (changes: FormChanges, gone?: Form['gone']) => Promise<FormResult>
  /** Saves again after `changedElsewhere`, with the value that the user picked for each field. */
  pick: (picks: Partial<Record<keyof FormValues, 'mine' | 'theirs'>>) => Promise<FormResult>
  /**
   * What is saved: for `show` of `EntryForm`. `Locked` without the key of an entry with the extra lock, also if there is
   * nothing to show: from then on, the form can have a new secret. `text` is `null` if the saved one does not open.
   */
  show: (what: 'secret' | 'notes' | 'recoveryCodes') => Promise<Omit<ShownInForm, 'start'>>
  /** Tries again to keep the changes, after `isKept` was `false`. */
  keep: () => Promise<void>
  /** Copies the password that is in the form. `false`: it is not on the clipboard. */
  copy: (password: string) => Promise<boolean>
  /** The user does not want the changes. */
  discard: () => Promise<void>
}

export interface Forms {
  /**
   * A form for a new entry. `changes` is what nobody typed, such as a scanned code. It is in a draft when this
   * resolves, and the page shows it only then.
   */
  add: (vault: number, kind: EntryType, changes?: FormChanges) => Promise<OpenForm>
  /** `changes`: as for `add`. `Locked` without the key of an entry with the extra lock. */
  edit: (vault: number, entry: string, changes?: FormChanges) => Promise<OpenForm>
  /** What to offer to the user: all drafts of an open vault that are in no open form of any page. */
  drafts: (vault: number) => Promise<DraftView[]>
  /** `DraftOpen` if another form has it, and `NoDraft` if it is gone. */
  open: (vault: number, draft: string) => Promise<OpenForm>
  discard: (vault: number, draft: string) => Promise<void>
}

const lockOf = (draft: string): string => `draft-${draft}`

/** Takes the lock that keeps a draft out of every other form. Gives what lets go of it. */
function hold(draft: string): Promise<() => void> {
  return new Promise((resolve, reject) => {
    navigator.locks.request(lockOf(draft), { ifAvailable: true }, (lock) => {
      if (!lock)
        throw new VaultError('DraftOpen')
      return new Promise<void>(release => resolve(release))
    }).catch(reject)
  })
}

/** The passwords in it that were generated: nobody could type them again. */
function generatedIn({ copied, secret, secretCopied }: FormChanges): string {
  return JSON.stringify([copied, secretCopied !== undefined && secret])
}

let keepAll = async (): Promise<void> => {}

/** Puts every open form of this page into its draft, because the page is about to end. Throws if one was not kept. */
export const keepForms = (): Promise<void> => keepAll()

/** One per page. It takes `beforeLock` of the vaults. */
export function openForms(vaults: Vaults, delay = DELAY): Forms {
  /** By the id of the draft. */
  const forms = new Map<string, ReturnType<typeof newForm>>()

  const isOpen = (number: number) => vaults.views.value.some(view => view.number === number && view.open)
  const formsOf = (number: number) => [
    ...forms.values(),
  ].filter(({ form }) => form.vault === number)

  // In the handler that locks: a frozen page does nothing later.
  watch(vaults.views, () => {
    for (const { form, close } of [
      ...forms.values(),
    ]) {
      if (!isOpen(form.vault))
        close()
    }
  }, { flush: 'sync' })
  vaults.beforeLock(number => Promise.all(formsOf(number).map(({ keepLast }) => keepLast())))
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'hidden')
      forms.forEach(({ keepLast }) => keepLast())
  })

  keepAll = async () => {
    await Promise.all(Array.from(forms.values(), ({ keepNow }) => keepNow()))
  }

  function newForm(vault: number, draft: string, { entry, kind, values, changes: first, start: firstStart }: Started, release: () => void) {
    const begin = shallowRef<{ values: FormValues, changes: FormChanges } | null>({ values, changes: first })
    const isSaving = ref(false)
    const isKept = ref(true)
    let changes = first
    let start = firstStart
    /** The last draft that was given, as text, and whether it is there. */
    let last = {
      text: JSON.stringify(first),
      done: Promise.resolve() as Promise<unknown>,
    }
    let timer: ReturnType<typeof setTimeout> | undefined
    /** Generated passwords that are, or will be, on the clipboard. */
    const copied = new Set<string>()
    /** What was to be saved when `changedElsewhere` came. */
    let asked: { state: FormState, gone: Form['gone'], fields: ChangedField[], now: string } | undefined

    /** Takes everything out of this page. What is running goes on. */
    function close(): void {
      stopTimer()
      begin.value = null
      changes = {}
      start = null
      last = {
        text: '{}',
        done: Promise.resolve(),
      }
      copied.clear()
      asked = undefined
      release()
      forms.delete(draft)
    }

    function stopTimer(): void {
      clearTimeout(timer)
      timer = undefined
    }

    function stateOf(changes: FormChanges): FormState {
      // The form may be saved, or gone, before it hears that its password was copied.
      const isCopied = changes.secretCopied === false && copied.has(changes.secret!)
      return {
        draft,
        entry,
        kind,
        changes: isCopied
          ? { ...changes, secretCopied: true }
          : changes,
        start,
      }
    }

    /** Asks the worker at once: when a vault locks, there is no later. Gives the `start` that belongs to the draft. */
    function give(state: FormState | null): Promise<string | null> {
      stopTimer()
      const done = state
        ? vaults.run(vault, 'putDraft', state)
        : vaults.run(vault, 'dropDraft', draft).then(() => null)
      const giving = {
        text: JSON.stringify(state?.changes ?? {}),
        done,
      }
      last = giving
      done.then((next) => {
        // The first one that has the secrets, from then on.
        if (state && begin.value && start === state.start)
          start = next
        if (last === giving)
          isKept.value = true
      }, () => {
        if (last === giving) {
          // So that the next change tries it again.
          last = { ...giving, text: '' }
          isKept.value = false
        }
      })
      return done
    }

    /** Gives the draft, if it is not the last one. */
    function keep(): Promise<unknown> {
      stopTimer()
      const state = stateOf(changes)
      if (JSON.stringify(state.changes) === last.text)
        return last.done
      return give(Object.keys(state.changes).length
        ? state
        : null)
    }

    /** When there may be no later. From the click on Save on, there is no new draft. */
    async function keepNow(): Promise<void> {
      await (isSaving.value
        ? last.done
        : keep())
    }
    const keepLast = (): Promise<void> => keepNow().catch(() => {})

    async function save(state: FormState, gone: Form['gone']): Promise<FormResult> {
      if (!begin.value)
        throw new VaultError('NotOpen')
      if (isSaving.value)
        throw new VaultError('Busy')
      isSaving.value = true
      const before = asked
      asked = undefined
      try {
        // Also if it is there: another page may have deleted it, or have moved the database.
        const start = await give(state)
        const answer = await vaults.run(vault, 'saveForm', { ...state, start, gone })
        if (!answer || answer.type === 'saved') {
          close()
          return { type: 'saved', id: answer?.id ?? null, unsealed: answer?.unsealed }
        }
        if (answer.type !== 'changedElsewhere')
          return answer
        const { fields, start: now } = answer
        if (begin.value)
          asked = { state, gone, fields, now }
        return { type: 'changedElsewhere', fields }
      }
      catch (error) {
        // The answer of the user can still count, once the key for the extra lock is there.
        if (begin.value)
          asked = before
        throw error
      }
      finally {
        // While `begin` is `null`, the form must not think that it was not saved.
        if (begin.value) {
          isSaving.value = false
          // The draft of `pick` is not what the form shows.
          void keepLast()
        }
      }
    }

    const form: OpenForm = {
      vault,
      entry,
      kind,
      begin,
      isSaving,
      isKept,

      change(now) {
        if (!begin.value)
          return
        const isGenerated = generatedIn(now) !== generatedIn(changes)
        changes = now
        if (isSaving.value)
          return
        if (isGenerated)
          void keepLast()
        else
          timer ??= setTimeout(keepLast, delay)
      },

      async save(now, gone) {
        if (begin.value && !isSaving.value)
          changes = now
        return await save(stateOf(now), gone)
      },

      async pick(picks) {
        if (!asked) {
          throw new VaultError(begin.value
            ? 'Changed'
            : 'NotOpen')
        }
        const { state, gone, fields, now } = asked
        const picked = { ...state.changes }
        for (const { key } of fields) {
          if (picks[key] === 'mine')
            continue
          if (key === 'secret') {
            // A website may have it.
            if (picked.secretCopied) {
              picked.copied = [
                ...picked.copied ?? [],
                picked.secret!,
              ]
            }
            delete picked.secretCopied
          }
          delete picked[key]
        }
        // Only for this time. If it fails, the form still has the old values, and the user is asked again.
        return await save({ ...state, changes: picked, start: now }, gone)
      },

      async show(what) {
        const before = start
        const { start: next, ...found } = await vaults.run(vault, 'showInForm', { entry, kind, start }, what)
        if (!begin.value)
          throw new VaultError('NotOpen')
        // It has the saved secrets now. What another device changes from here on, the user has not seen.
        if (start === before)
          start = next
        return found
      },

      async keep() {
        await keep()
      },

      async copy(password) {
        // Not before it is in the draft. If that fails, nothing is copied.
        if (!begin.value || isSaving.value || changes.secret !== password)
          return false
        copied.add(password)
        const isDone = await copy(keep().then(() => {
          if (!begin.value)
            throw new VaultError('NotOpen')
          return password
        }))
        if (!isDone) {
          copied.delete(password)
          if (begin.value)
            void keepLast()
        }
        return isDone
      },

      async discard() {
        if (!begin.value || isSaving.value)
          return
        // No other page may offer it before it is deleted.
        begin.value = null
        changes = {}
        try {
          await give(null)
        }
        finally {
          close()
        }
      },
    }
    return { form, close, keepNow, keepLast }
  }

  /** `began` gives what the form begins with. Until then, its lock is taken already. */
  async function open(vault: number, draft: string, began: () => Promise<Started>): Promise<OpenForm> {
    const release = await hold(draft)
    try {
      const started = await began()
      if (!isOpen(vault))
        throw new VaultError('NotOpen')
      const opened = newForm(vault, draft, started, release)
      forms.set(draft, opened)
      return opened.form
    }
    catch (error) {
      release()
      throw error
    }
  }

  const newDraft = (): string => crypto.getRandomValues(new Uint8Array(16)).toHex()

  return {
    async add(vault, kind, changes = {}) {
      const draft = newDraft()
      return await open(vault, draft, async () => {
        const state = {
          draft,
          entry: null,
          kind,
          changes,
          start: null,
        }
        if (Object.keys(changes).length)
          await vaults.run(vault, 'putDraft', state)
        return {
          ...state,
          values: newValues(),
        }
      })
    },

    async edit(vault, entry, changes) {
      const draft = newDraft()
      return await open(vault, draft, async () => {
        const started = await vaults.run(vault, 'startForm', entry)
        if (!changes)
          return started
        const { kind, start } = started
        return {
          ...started,
          changes,
          start: await vaults.run(vault, 'putDraft', { draft, entry, kind, changes, start }),
        }
      })
    },

    async drafts(vault) {
      const found = await vaults.run(vault, 'listDrafts')
      // After that: a form takes its lock before it has a draft.
      const { held = [] } = await navigator.locks.query()
      const open = new Set(held.map(({ name }) => name))
      return found.filter(({ id }) => !open.has(lockOf(id)))
    },

    async open(vault, draft) {
      return await open(vault, draft, () => vaults.run(vault, 'openDraft', draft))
    },

    async discard(vault, draft) {
      const release = await hold(draft)
      try {
        await vaults.run(vault, 'dropDraft', draft)
      }
      finally {
        release()
      }
    },
  }
}
