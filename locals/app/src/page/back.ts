import type { Ref } from 'vue'
import { onBeforeUnmount, watch } from 'vue'

/**
 * On a narrow page, the back button and gesture of a phone lead out of what is in front of the list, and not out of the
 * app. As long as something is there, the history has one more entry than the list needs. Going back then presses the
 * last button on the screen with `data-back`: so it asks the same questions, and stays where there is no such button, as
 * with a new kit.
 */
export function useBack(isAway: Readonly<Ref<boolean>>, address: Readonly<Ref<string | null>>, follow: () => Promise<void>): void {
  const isMarked = () => !!history.state?.isAway
  const write = () => history.replaceState({
    isAway: isMarked(),
  }, '', address.value ?? location.href)
  let isReturning = false

  /** Makes the history as long as it has to be. */
  function settle(): void {
    if (isReturning || isAway.value === isMarked())
      return
    if (isAway.value) {
      history.pushState({ isAway: true }, '', address.value ?? location.href)
    }
    else {
      isReturning = true
      history.back()
    }
  }

  function onMove(): void {
    if (isReturning) {
      isReturning = false
      write()
      settle()
    }
    // An address that somebody typed has no state.
    else if (!history.state || (!isAway.value && !isMarked())) {
      void follow().then(write)
    }
    else {
      const isBack = isAway.value && !isMarked()
      settle()
      if (isBack)
        Array.from(document.querySelectorAll<HTMLElement>('[data-back]')).findLast(button => button.checkVisibility())?.click()
    }
  }

  write()
  watch(address, write)
  watch(isAway, settle, { immediate: true, flush: 'post' })
  addEventListener('popstate', onMove)
  onBeforeUnmount(() => removeEventListener('popstate', onMove))
}
