import type { Ref } from 'vue'
import type { Vaults } from '../vault/client'
import { currentToast } from '@local/ui'
import { computed, onWatcherCleanup, ref, watch } from 'vue'
import { running } from '../attempts'
import { platform } from '../platform'

/** In milliseconds. What a lock still has to save takes less. */
const LONGEST_BLANK = 1500

/** Whether something is typed on the lock screen. */
const isTyping = (): boolean => !!document.querySelector<HTMLInputElement>('[data-unlock] input')?.value

/** Without the network, a website loads only from its service worker. */
const canLoad = (): boolean => !platform.isWebsite || navigator.onLine || !!navigator.serviceWorker?.controller

/**
 * Loads the page again when its last open vault was locked. So whatever somebody put into it, for example with the
 * developer tools, is gone before the next password is typed. `isQuiet`: only the lock screen is there, and nobody
 * has used it. While this gives `true`, the page has to show nothing: somebody could type into it in vain.
 */
export function renewWhenLocked(vaults: Vaults, isQuiet: () => boolean): Readonly<Ref<boolean>> {
  const isRenewing = ref(false)
  const isAnyOpen = computed(() => vaults.views.value.some(({ open }) => open))
  let isDue = false
  watch(isAnyOpen, now => isDue ||= now, { immediate: true, flush: 'sync' })
  const isLocked = computed(() => !isAnyOpen.value && !currentToast.value && !running.value && isQuiet())
  watch(isLocked, async (now) => {
    if (!now || !isDue || !canLoad())
      return
    // The user was faster. Not before the next lock, or a wrong password would load the page again.
    if (isTyping()) {
      isDue = false
      return
    }
    let isOver = false
    isRenewing.value = true
    const timer = setTimeout(() => isRenewing.value = false, LONGEST_BLANK)
    onWatcherCleanup(() => {
      isOver = true
      clearTimeout(timer)
      isRenewing.value = false
    })
    const isClean = await vaults.settled().catch(() => false)
    // A message about what was just saved comes right after it.
    await new Promise(resolve => setTimeout(resolve))
    if (isOver || !isLocked.value)
      return
    clearTimeout(timer)
    isDue = false
    isRenewing.value = isClean && !isTyping()
    if (isRenewing.value)
      location.reload()
  })
  return isRenewing
}
