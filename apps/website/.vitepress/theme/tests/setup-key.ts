import { onMounted, onUnmounted, ref } from 'vue'
import { onRemembered, recall, remember, toBase32 } from './values'

const SAVED = 'y3p-test-code'

/** For `TestQr` and `TestCode`. Empty until the page runs in a browser. */
export const setupKey = ref('')

/** The one of this browser, or a new one. It stays, or an entry from an earlier visit would be wrong. */
function look(): void {
  const saved = recall<unknown>(SAVED)
  if (typeof saved === 'string' && /^[A-Z2-7]{32}$/.test(saved))
    setupKey.value = saved
  else if (!setupKey.value)
    renewSetupKey()
}
export function renewSetupKey(): void {
  setupKey.value = toBase32(crypto.getRandomValues(new Uint8Array(20)))
  remember(SAVED, setupKey.value)
}

/** For the `setup` of both components: whichever is there first makes the key. */
export function useSetupKey(): void {
  let stop: (() => void) | undefined
  onMounted(() => {
    look()
    stop = onRemembered(SAVED, look)
  })
  onUnmounted(() => stop?.())
}
