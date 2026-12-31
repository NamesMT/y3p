import type { EntryView } from '@local/ui'
import type { Ref } from 'vue'
import { shallowRef, watch } from 'vue'
import { companions } from './fitting'

/** The other entries of the same account, for the entry that is on the screen. Those of an entry before it never show. */
export function useCompanions(entries: Readonly<Ref<readonly EntryView[]>>, entry: Readonly<Ref<EntryView | null | undefined>>): Readonly<Ref<readonly EntryView[]>> {
  const found = shallowRef<readonly EntryView[]>([])
  watch([entries, entry], async ([entries, entry], [, before], onCleanup) => {
    let isLate = false
    onCleanup(() => isLate = true)
    if (entry?.id !== before?.id)
      found.value = []
    const now = entry
      ? await companions(entries, entry)
      : []
    if (!isLate)
      found.value = now
  }, { immediate: true, flush: 'sync' })
  return found
}
