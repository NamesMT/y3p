import type { EntryView } from '@local/ui'
import type { Ref } from 'vue'
import type { SiteSignal } from './signals'
import { computed, onScopeDispose, shallowRef, watch } from 'vue'
import { concerns, readSignals, SIGNAL_LIFETIME, SIGNALS } from './signals'

export function useSignals(origin: Ref<string | null>, entries: Ref<readonly EntryView[]>) {
  const reports = shallowRef<SiteSignal[]>([])
  const refresh = () => readSignals().then(signals => reports.value = signals).catch(() => {})
  function changed(changes: Record<string, unknown>) {
    if (SIGNALS in changes)
      void refresh()
  }
  chrome.storage.session.onChanged.addListener(changed)
  onScopeDispose(() => chrome.storage.session.onChanged.removeListener(changed))
  void refresh()
  watch(reports, (signals, _, onCleanup) => {
    if (signals.length) {
      const soonest = Math.min(...signals.map(signal => signal.at)) + SIGNAL_LIFETIME
      const timer = window.setTimeout(refresh, Math.max(0, soonest - Date.now()))
      onCleanup(() => window.clearTimeout(timer))
    }
  })

  const notice = computed(() => {
    for (const signal of reports.value) {
      if (signal.origin !== origin.value)
        continue
      const affected = entries.value.filter(({ sitePasskey, inTrashSince }) => inTrashSince === null && sitePasskey && concerns(signal, sitePasskey))
      if (affected.length)
        return { affected, signal }
    }
    return null
  })

  function dismiss(id: string) {
    void readSignals(signals => signals.filter(signal => signal.id !== id)).catch(() => {})
  }
  return { notice, dismiss }
}
