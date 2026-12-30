import type { EntryView, Shown, VaultView } from '@local/ui'
import type { Ref } from 'vue'
import type { Vaults } from './vault/client'
import { onScopeDispose, shallowRef, watch } from 'vue'
import { useDeviceSettings } from './useDeviceSettings'

/** All codes of the current vault, for `EntryList`, if the user wants to see them. Empty while it is locked. */
export function useAllCodes(
  vaults: Pick<Vaults, 'run'>,
  current: Readonly<Ref<VaultView | null>>,
  entries: Readonly<Ref<readonly EntryView[]>>,
): Readonly<Ref<Record<string, Shown>>> {
  const settings = useDeviceSettings()
  const codes = shallowRef<Record<string, Shown>>({})
  let timer: ReturnType<typeof setTimeout> | undefined
  let round = 0

  /** `again`: also those that are still valid, because a key may have changed. */
  async function read(again = false): Promise<void> {
    clearTimeout(timer)
    const mine = ++round
    const vault = current.value
    if (!vault?.open || !settings.value.showCodes) {
      codes.value = {}
      return
    }
    if (document.hidden)
      return
    const now = Date.now()
    const kept: Record<string, Shown> = {}
    const wanted: string[] = []
    for (const { id, kind, inTrashSince } of entries.value) {
      if (kind !== 'code' || inTrashSince !== null)
        continue
      const before = codes.value[id]
      if (!again && before && 'code' in before && before.until > now)
        kept[id] = before
      else
        wanted.push(id)
    }
    const found = wanted.length
      ? await vaults.run(vault.number, 'codes', wanted).catch(() => ({}))
      : {}
    if (mine !== round)
      return
    codes.value = {
      ...kept,
      ...found,
    }
    const ends = Object.values(codes.value).flatMap(shown => 'code' in shown
      ? shown.until
      : [])
    if (ends.length)
      timer = setTimeout(() => void read(), Math.max(0, Math.min(...ends) - Date.now()))
  }

  const onVisible = () => void read()
  watch([
    () => current.value?.number,
    () => current.value?.open,
    entries,
    settings,
  ], ([number, open, now], [before, wasOpen, then]) => {
    if (number !== before || open !== wasOpen)
      codes.value = {}
    void read(now !== then)
  }, { immediate: true, flush: 'sync' })
  document.addEventListener('visibilitychange', onVisible)
  onScopeDispose(() => {
    round++
    clearTimeout(timer)
    document.removeEventListener('visibilitychange', onVisible)
  })
  return codes
}
