import type { EntryView, Problem, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { Locked } from './useLocked'
import type { Vaults } from './vault/client'
import { t } from '@local/locales'
import { toast, vaultName } from '@local/ui'
import { ref, shallowRef, watch } from 'vue'
import { toastOf } from './toast'
import { codeOf } from './vault/protocol'
import { entryGone, moveText } from './vault/texts'

interface MoveOfPage {
  isOpen: Ref<boolean>
  entry: Readonly<Ref<EntryView | null>>
  moving: Readonly<Ref<boolean>>
  problem: Readonly<Ref<Problem | null>>
  ask: (entry: EntryView) => void
  move: (to: number) => Promise<void>
}

/** Moves an entry of the current vault to another one. At every moment it is in at least one of them. */
export function useMove(vaults: Vaults, { withAll }: Pick<Locked, 'withAll'>, current: Readonly<Ref<VaultView | null>>, entries: Readonly<Ref<EntryView[]>>): MoveOfPage {
  const isOpen = ref(false)
  const entry = shallowRef<EntryView | null>(null)
  const moving = ref(false)
  const problem = ref<Problem | null>(null)

  watch([
    () => current.value?.number,
    () => current.value?.open,
  ], () => {
    isOpen.value = false
    entry.value = null
  }, { flush: 'sync' })

  /** In another page, somebody moved it, or put it in the trash. */
  function closeIfGone(): void {
    if (!isOpen.value || moving.value || entries.value.some(({ id, inTrashSince }) => id === entry.value?.id && inTrashSince === null))
      return
    isOpen.value = false
    toast(entryGone())
  }
  watch(entries, closeIfGone)

  return {
    isOpen,
    entry,
    moving,
    problem,

    ask(asked) {
      entry.value = asked
      problem.value = null
      isOpen.value = true
    },

    async move(to) {
      const asked = entry.value
      if (moving.value || !asked)
        return
      const { number } = current.value!
      const target = vaultName(vaults.views.value.find(vault => vault.number === to)!)
      moving.value = true
      problem.value = null
      try {
        const { moved, refused, damaged, conflicts, hasUnknown } = await withAll([number, to], { entry: asked.id }, () => vaults.move(number, to, [asked.id]))
        if (refused.length) {
          problem.value = {
            text: t(damaged.length
              ? 'locked.unreadableAbout'
              : 'page.moveNewer'),
          }
          return
        }
        isOpen.value = false
        const said = asked.name
          ? t(moved.length ? 'page.moved' : 'page.movedHalf', { name: asked.name, vault: target })
          : t(moved.length ? 'page.movedUnnamed' : 'page.movedHalfUnnamed', { vault: target })
        const all = conflicts.length
          ? t('page.movedConflict', { moved: said })
          : said
        toastOf(vaults, [number, to], hasUnknown
          ? t('page.movedRest', {
              moved: all,
              vault: vaultName(vaults.views.value.find(vault => vault.number === number)!),
            })
          : all)
      }
      catch (error) {
        const code = codeOf(error)
        if (code === 'NotKnown') {
          isOpen.value = false
          toast(t('page.moveUnknown'))
        }
        else if (code !== 'GivenUp') {
          problem.value = {
            text: moveText(code),
          }
        }
      }
      finally {
        moving.value = false
        closeIfGone()
      }
    },
  }
}
