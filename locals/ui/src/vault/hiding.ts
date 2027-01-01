import { onBeforeUnmount, watch } from 'vue'
import { waits } from '../lib/waits'

/**
 * Hides a secret some time after it was shown. `shown` says which one is, and nothing if none is. It is the
 * same for the next code of an entry, so that this does not make the time longer.
 */
export function useHiding(shown: () => string | boolean | undefined, hide: () => void): void {
  let timer: ReturnType<typeof setTimeout> | undefined
  watch(shown, (now) => {
    clearTimeout(timer)
    if (now)
      timer = setTimeout(hide, waits.shown)
  }, { immediate: true })
  // Also tells the app that the secret is no longer needed.
  onBeforeUnmount(() => {
    clearTimeout(timer)
    if (shown())
      hide()
  })
}
