import type { EntryView, ListedVault, VaultView } from '@local/ui'
import type { ComputedRef, Ref } from 'vue'
import type { Vaults } from './vault/client'
import { t } from '@local/locales'
import { toast } from '@local/ui'
import { computed, ref } from 'vue'
import { localValue } from './platform'

/** The number of the vault that was used last on this device. It says nothing about the vault. */
const last = localValue<number | null>('last', null)

interface Shown {
  /** All that can be opened, in their order */
  own: ComputedRef<VaultView[]>
  /** The same with those that are still being opened, for the lists of vaults: so nothing moves when they are there */
  listed: ComputedRef<ListedVault[]>
  /** The one on the screen. `null` while nobody knows it, and if there is none. */
  current: ComputedRef<VaultView | null>
  /** Of that one. None while it is locked. */
  entries: ComputedRef<EntryView[]>
  /** It is certain that this device has no vault: the only reason for a first run. */
  hasNone: ComputedRef<boolean>
  /** The app takes unusually long to start. */
  isSlow: Readonly<Ref<boolean>>
  /** The user goes to a vault, or uses it: the next popup begins there. */
  use: (number: number) => void
  /** Only shows it, if it is there. */
  show: (number: number) => boolean
  lock: () => Promise<void>
}

/** Which vault a page shows: the one that it was asked for, or the one that was used last. */
export function useVaults(vaults: Vaults, asked: number | null = null): Shown {
  const { views, isReady, opening, problems } = vaults
  const chosen = ref(asked)
  /** `undefined` until it is read */
  const lastUsed = ref<number | null>()
  last.getValue().catch(() => null).then(number => lastUsed.value = number)
  const isSlow = ref(false)
  setTimeout(() => isSlow.value = true, 1000)

  const own = computed(() => views.value.filter(({ removed }) => !removed))
  const find = (number?: number | null) => own.value.find(vault => vault.number === number)
  const current = computed(() => {
    if (lastUsed.value === undefined)
      return null
    const wanted = find(chosen.value) ?? find(lastUsed.value)
    // An open vault is shown as soon as all have their place. Whether one is locked, or not there, is known only at the end.
    if (!isReady.value) {
      return opening.value && wanted?.open && wanted.number === (chosen.value ?? lastUsed.value)
        ? wanted
        : null
    }
    return wanted ?? own.value.find(({ open }) => open) ?? own.value[0] ?? null
  })

  function show(number: number): boolean {
    if (!find(number))
      return false
    chosen.value = number
    return true
  }

  return {
    own,
    listed: computed(() => [
      ...own.value,
      ...opening.value?.map(vault => ({ ...vault, open: false, isOpening: true })) ?? [],
    ].sort((a, b) => a.number - b.number)),
    current,
    entries: computed(() => current.value
      ? vaults.entries(current.value.number).value
      : []),
    // On a full disk, one can be there that nobody can see.
    hasNone: computed(() => isReady.value && !own.value.length && !problems.value.length),
    isSlow,
    show,

    use(number) {
      chosen.value = number
      last.setValue(number).catch(() => {})
    },

    async lock() {
      try {
        await vaults.lock(current.value!.number)
      }
      catch {
        toast(t('page.lockedHere'))
      }
    },
  }
}
