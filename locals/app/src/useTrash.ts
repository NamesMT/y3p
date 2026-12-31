import type { EntryView, Problem, VaultView } from '@local/ui'
import type { ComputedRef, Ref } from 'vue'
import type { Vaults } from './vault/client'
import { t } from '@local/locales'
import { toast } from '@local/ui'
import { computed, onScopeDispose, ref, watch } from 'vue'
import { platform } from './platform'
import { readSettings, settingsNumber, writeSettings } from './settings'
import { toastOf } from './toast'
import { codeOf } from './vault/protocol'
import { errorText } from './vault/texts'
import { dueOf, isPutOff } from './vault/trash'

interface TrashOfPage {
  put: (entry: EntryView) => Promise<void>
  restore: (entry: EntryView) => Promise<void>
}

/** Puts entries of the current vault in the trash, and takes them out. `restored`: by Undo. */
export function useTrash(vaults: Vaults, current: Readonly<Ref<VaultView | null>>, restored: (vault: number, entry: EntryView) => void = () => {}): TrashOfPage {
  /** The entries that are being saved */
  const busy = new Set<string>()

  /** `false` if it failed, and the user knows why, or if a click on the same entry came first. */
  async function run(number: number, name: 'trash' | 'restore', { id }: EntryView): Promise<boolean> {
    const key = `${number}/${id}`
    if (busy.has(key))
      return false
    busy.add(key)
    try {
      await vaults.run(number, name, [id])
      return true
    }
    catch (error) {
      toast(errorText(codeOf(error)))
      return false
    }
    finally {
      busy.delete(key)
    }
  }

  return {
    async put(entry) {
      const { name } = entry
      const { number } = current.value!
      if (!await run(number, 'trash', entry))
        return
      toastOf(vaults, [number], name
        ? t('page.trashed', { name })
        : t('page.trashedUnnamed'), {
        label: t('page.undo'),
        async run() {
          if (await run(number, 'restore', entry))
            restored(number, entry)
        },
      })
    },

    async restore(entry) {
      const { name } = entry
      const { number } = current.value!
      if (await run(number, 'restore', entry)) {
        toastOf(vaults, [number], name
          ? t('page.restored', { name })
          : t('page.restoredUnnamed'))
      }
    },
  }
}

interface ErasingOfPage {
  due: ComputedRef<string[]>
  /** How many the line above the page speaks of. 0: there is no line. */
  reminder: ComputedRef<number>
  /** No reminder for 30 days, in all pages of this device. */
  remindLater: () => Promise<void>
  erasing: Readonly<Ref<boolean>>
  problem: Readonly<Ref<Problem | null>>
  /** Before the question: an older problem is not about it. */
  ask: () => void
  /** `drafts`: the unsaved forms that the question has named. No other one goes. */
  erase: (ids: string[], alsoCopies: boolean, drafts: string[]) => Promise<void>
}

/** Nothing here erases without the user. */
export function useErasing(vaults: Vaults, current: Readonly<Ref<VaultView | null>>, entries: Readonly<Ref<EntryView[]>>, erased: () => void): ErasingOfPage {
  const erasing = ref(false)
  const problem = ref<Problem | null>(null)

  /** `undefined` until it is read */
  const laterAt = ref<number | null>()
  watch(() => current.value?.number, async (number, _, onCleanup) => {
    let isLate = false
    onCleanup(() => isLate = true)
    laterAt.value = undefined
    if (number === undefined)
      return
    const { trashLaterAt = null } = await readSettings(number).catch(() => ({ trashLaterAt: null }))
    if (!isLate)
      laterAt.value = trashLaterAt
  }, { immediate: true })
  onScopeDispose(platform.local.watch((changes) => {
    for (const [name, { newValue }] of Object.entries(changes)) {
      const number = settingsNumber(name)
      if (number !== null && number === current.value?.number)
        laterAt.value = (newValue as { trashLaterAt?: number } | undefined)?.trashLaterAt ?? null
    }
  }))

  watch([
    () => current.value?.number,
    () => current.value?.open,
  ], () => problem.value = null, { flush: 'sync' })

  return {
    due: computed(() => dueOf(entries.value, current.value?.trashDue ?? 0)),
    reminder: computed(() => {
      const vault = current.value
      return vault?.open && laterAt.value !== undefined && !isPutOff(laterAt.value, Date.now())
        ? vault.trashDue
        : 0
    }),

    async remindLater() {
      const { number } = current.value!
      const now = Date.now()
      try {
        await writeSettings(number, settings => ({ ...settings, trashLaterAt: now }))
      }
      catch (error) {
        toast(errorText(codeOf(error)))
      }
      // Also if it was not saved: not again on this page.
      if (current.value?.number === number)
        laterAt.value = now
    },

    erasing,
    problem,
    ask: () => problem.value = null,

    async erase(ids, alsoCopies, drafts) {
      if (erasing.value)
        return
      const { number } = current.value!
      erasing.value = true
      problem.value = null
      try {
        await vaults.run(number, 'eraseEntries', ids, alsoCopies, drafts)
        toast(t(alsoCopies ? 'page.erasedWithCopies' : 'page.erased', { number: ids.length }))
      }
      catch (error) {
        const code = codeOf(error)
        if (code === 'NotKnown') {
          toast(t('page.eraseUnknown'))
        }
        else if (code !== 'NotOpen') {
          problem.value = {
            text: errorText(code),
          }
        }
      }
      finally {
        erasing.value = false
        erased()
      }
    },
  }
}
