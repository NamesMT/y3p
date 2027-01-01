import type { DraftView, EntryView, FormChanges, VaultView } from '@local/ui'
import type { EntryType } from '@y3p/core'
import type { ComputedRef, Ref } from 'vue'
import type { Forms, OpenForm } from './drafts'
import type { Locked } from './useLocked'
import { toast } from '@local/ui'
import { computed, nextTick, onBeforeUnmount, shallowRef, watch } from 'vue'
import { codeOf } from './vault/protocol'
import { errorText } from './vault/texts'

/** The form on the screen, for `EntryEditor`. */
export interface Editing {
  /** Another one for each form */
  key: number
  form: OpenForm
  /** Keeps the key of an entry with the extra lock, until the form is gone. */
  owner: object
  /** As it was when the form was opened. `null` for a new entry. */
  entry: EntryView | null
  /** Whether it is in the trash or erased now. */
  isGone: () => boolean
  /** What the form gave last. It begins with them again if it was away from the screen. */
  changes: FormChanges
  change: (changes: FormChanges) => void
}

interface SavedForm {
  /** `null` if the answer got lost. */
  id: string | null
  vault: number
  kind: EntryType
  /** The user was on the way to somewhere else. */
  isLeaving: boolean
}

interface FormOfPage {
  /** `null` as soon as it was saved or discarded, or its vault was locked. */
  editing: ComputedRef<Editing | null>
  /** To offer: those of the current vault that are in no open form. */
  drafts: Readonly<Ref<DraftView[]>>
  /** `changes`: what nobody typed into a form, such as a login from a page. They are in a draft first. */
  add: (kind: EntryType, changes?: FormChanges) => Promise<void>
  edit: (entry: string, changes?: FormChanges) => Promise<void>
  openDraft: (id: string) => Promise<void>
  discardDraft: (id: string) => Promise<void>
  /** Looks for them again. */
  look: () => Promise<void>
  /** What the user chose in "Save your changes?". `true`: there is no form any more. */
  leave: () => Promise<boolean>
  /** Goes on with a new entry in another vault. */
  toVault: (number: number) => Promise<void>
  /** After Cancel */
  discard: () => Promise<void>
  onSaved: (id: string | null, form: OpenForm) => void
}

function tell(error: unknown): void {
  const code = codeOf(error)
  // The lock screen says it, or the user gave up.
  if (code !== 'NotOpen' && code !== 'GivenUp')
    toast(errorText(code))
}

/** One form at a time, for a page that shows one vault. */
export function useForm(forms: Forms, { withKey, letGo }: Pick<Locked, 'withKey' | 'letGo'>, { current, entries, use }: {
  current: Readonly<Ref<VaultView | null>>
  entries: Readonly<Ref<EntryView[]>>
  use: (number: number) => void
}, editor: Readonly<Ref<{ leave: () => Promise<boolean> } | null>>, saved: (saved: SavedForm) => void): FormOfPage {
  const opened = shallowRef<Editing | null>(null)
  const editing = computed(() => opened.value?.form.begin.value
    ? opened.value
    : null)
  watch(editing, (now, before) => {
    if (before)
      letGo(before.owner)
    // With what was typed
    if (!now)
      opened.value = null
  }, { flush: 'sync' })
  let last = 0
  let isLeaving = false

  function put(form: OpenForm, owner = {}, changes = form.begin.value?.changes ?? {}): void {
    isLeaving = false
    const now: Editing = {
      key: ++last,
      form,
      owner,
      entry: form.entry === null
        ? null
        : entries.value.find(({ id }) => id === form.entry) ?? erased(form),
      isGone: () => form.entry !== null && !entries.value.some(({ id, inTrashSince }) => id === form.entry && inTrashSince === null),
      changes,
      change(changes) {
        now.changes = changes
        form.change(changes)
      },
    }
    opened.value = now
  }

  let opening: Promise<void> | undefined
  async function start(open: (vault: number, owner: object) => Promise<OpenForm>): Promise<void> {
    if (!await leave() || !current.value?.open)
      return
    const owner = {}
    opening = open(current.value.number, owner).then(form => put(form, owner), tell).finally(() => opening = undefined)
    await opening
  }

  async function leave(): Promise<boolean> {
    await opening
    const asked = editing.value
    if (!asked)
      return true
    // Its code may still be loading. Only the form itself can ask.
    await new Promise<void>((resolve) => {
      const stop = watch([editor, editing], ([editor, editing]) => {
        if (editor || !editing) {
          resolve()
          void nextTick(() => stop())
        }
      }, { immediate: true })
    })
    if (!editor.value)
      return true
    isLeaving = true
    if (!await editor.value.leave()) {
      isLeaving = false
      return false
    }
    if (editing.value === asked)
      await discard()
    return true
  }

  async function discard(): Promise<void> {
    await opened.value?.form.discard().catch(tell)
    await look()
  }

  // Drafts

  const drafts = shallowRef<DraftView[]>([])
  let looks = 0
  async function look(): Promise<void> {
    const turn = ++looks
    const vault = current.value
    const found = vault?.open
      ? await forms.drafts(vault.number).catch(() => [])
      : []
    if (turn === looks)
      drafts.value = found
  }
  watch([
    () => current.value?.number,
    () => current.value?.open,
  ], () => {
    drafts.value = []
    void look()
  }, { immediate: true, flush: 'sync' })
  function onVisible() {
    if (document.visibilityState === 'visible')
      void look()
  }
  document.addEventListener('visibilitychange', onVisible)
  onBeforeUnmount(() => document.removeEventListener('visibilitychange', onVisible))

  return {
    editing,
    drafts,
    look,
    leave,
    discard,

    add: (kind, changes) => start(vault => forms.add(vault, kind, changes)),
    edit: (entry, changes) => start((vault, owner) => changes
      ? withKey(vault, { entry, keeps: owner }, () => forms.edit(vault, entry, changes))
      : forms.edit(vault, entry)),
    async openDraft(id) {
      const entry = drafts.value.find(draft => draft.id === id)?.entry
      await start((vault, owner) => entry
        ? withKey(vault, { entry, keeps: owner }, () => forms.open(vault, id))
        : forms.open(vault, id))
      await look()
    },

    async discardDraft(id) {
      await forms.discard(current.value!.number, id).catch(tell)
      await look()
    },

    async toVault(number) {
      const before = editing.value
      if (!before || before.form.isSaving.value || number === before.form.vault)
        return
      try {
        // First there, then no longer here: what was typed is always in one draft.
        const next = await forms.add(number, before.form.kind, before.changes)
        if (editing.value !== before || before.form.isSaving.value)
          return await next.discard()
        const { changes } = before
        next.change(changes)
        put(next, {}, changes)
        use(number)
        await before.form.discard()
      }
      catch (error) {
        tell(error)
      }
    },

    onSaved: (id, { vault, kind }) => saved({ id, vault, kind, isLeaving }),
  }
}

/** For the draft of an entry that is not in the vault any more. The form then offers to save a new one. */
function erased({ entry, kind, begin }: OpenForm): EntryView {
  const { name, account, icon, hue, websites, expiresOn } = begin.value!.values
  return {
    id: entry!,
    kind,
    name,
    account,
    icon,
    hue,
    websites,
    expiresOn,
    inTrashSince: null,
    conflicts: [],
    canEdit: true,
    period: null,
    changed: null,
    locked: false,
    partlyLocked: false,
    sealed: [],
  }
}
