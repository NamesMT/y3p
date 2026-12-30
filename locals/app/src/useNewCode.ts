import type { FormChanges, FormValues } from '@local/ui'
import type { Item } from '@y3p/import'
import type { Forms, OpenForm } from './drafts'
import { t } from '@local/locales'
import { hueOf, toast } from '@local/ui'
import { reactive, shallowRef, watch } from 'vue'
import { changesOf } from './import/join'
import { wipe } from './vault/protocol'
import { errorText } from './vault/texts'

type Shown = Pick<FormValues, 'name' | 'account' | 'websites'>

/** `id`: of the new entry, or `null` if the answer got lost. */
export interface SavedCode { vault: number, id: string | null }

/** A new entry has the colour of its name. */
function withHue(changes: FormChanges): FormChanges {
  return {
    ...changes,
    hue: hueOf(changes.name ?? ''),
  }
}
const shownOf = ({ name = '', account = '', websites = [] }: FormChanges): Shown => ({ name, account, websites })

/**
 * The small form of one scanned code. The code is in a draft before the form is on the screen, so a popup that
 * closes loses nothing. `onEnd` gets `null` if nothing was saved.
 */
export function useNewCode(forms: Forms, onEnd: (saved: SavedCode | null) => void) {
  const form = shallowRef<OpenForm | null>(null)
  /** Plain objects: they go to the worker as they are. */
  const values = shallowRef<Shown>(shownOf({}))
  const state = reactive({ saving: false, failed: false })
  let changes: FormChanges = {}

  function end(saved: SavedCode | null): void {
    form.value = null
    changes = {}
    values.value = shownOf({})
    onEnd(saved)
  }

  function lost(): void {
    toast(t('import.lockedMeanwhile'))
    end(null)
  }
  watch(() => form.value?.begin.value === null, (isClosed) => {
    if (isClosed && !state.saving)
      lost()
  }, { flush: 'sync' })

  return {
    form,
    values,
    state,

    /** Takes the item. `false` if the form cannot show all of it. Throws if there is no draft. */
    async open(item: Item, vault: number): Promise<boolean> {
      const read = changesOf(item)
      if (!read)
        return false
      const first = withHue(read)
      wipe(item)
      const opened = await forms.add(vault, 'code', first)
      changes = first
      values.value = shownOf(first)
      state.failed = false
      form.value = opened
      return true
    },

    change(now: Shown): void {
      values.value = now
      changes = withHue({
        ...changes,
        ...now,
      })
      form.value?.change(changes)
    },

    /** The new draft is there before the old one goes. */
    async moveTo(vault: number): Promise<void> {
      const before = form.value
      if (!before || state.saving || vault === before.vault)
        return
      state.saving = true
      try {
        const next = await forms.add(vault, 'code', changes)
        next.change(changes)
        form.value = next
        await before.discard()
      }
      catch {
        if (form.value === before)
          toast(errorText('NotSaved'))
      }
      finally {
        state.saving = false
      }
      if (form.value && !form.value.begin.value)
        lost()
    },

    async save(): Promise<void> {
      const now = form.value
      if (!now || state.saving)
        return
      state.saving = true
      try {
        const result = await now.save(changes)
        state.saving = false
        if (result.type === 'saved')
          end({ vault: now.vault, id: result.id })
        else
          state.failed = true
      }
      catch {
        state.saving = false
        if (now.begin.value)
          state.failed = true
        else
          lost()
      }
    },

    async cancel(): Promise<void> {
      const now = form.value
      if (!now || state.saving)
        return
      // Before the form is closed: that is no lock.
      end(null)
      await now.discard().catch(() => {})
    },
  }
}
