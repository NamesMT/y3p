import { onBeforeUnmount, onMounted, provide, readonly, ref } from 'vue'
import { earlyKey } from '../lib/early'
import { waits } from '../lib/waits'

/** A click intended for the website must not accept its request when this window appears over it. */
export function activationGuard() {
  let until = Infinity
  let heldSpace = false
  function focus() {
    until = performance.now() + waits.buttons
  }
  function capture(event: MouseEvent | KeyboardEvent | SubmitEvent) {
    if ('key' in event && !['Enter', ' ', 'Escape'].includes(event.key))
      return
    if ('key' in event && event.key === ' ' && event.target instanceof HTMLInputElement)
      return
    const blocked = performance.now() < until || ('detail' in event && event.detail > 1) || ('repeat' in event && event.repeat)
    // Space activates a button on release.
    if ('key' in event && event.key === ' ' && event.type === 'keydown')
      heldSpace = blocked
    if (blocked || ('key' in event && event.key === ' ' && heldSpace)) {
      event.preventDefault()
      event.stopImmediatePropagation()
    }
  }
  return { focus, capture }
}

/** The request has the whole window, including dialogs and menus. In the popup, protect only its own controls. */
export function useSafeButtons() {
  const { focus, capture } = activationGuard()
  // So that nobody wonders why a click does nothing. The guard itself never looks at this.
  const isEarly = ref(true)
  provide(earlyKey, readonly(isEarly))
  let timer: ReturnType<typeof setTimeout> | undefined
  function begin() {
    focus()
    isEarly.value = waits.buttons > 0
    clearTimeout(timer)
    timer = setTimeout(() => void (isEarly.value = false), waits.buttons)
  }
  onMounted(() => {
    begin()
    window.addEventListener('focus', begin)
  })
  onBeforeUnmount(() => {
    clearTimeout(timer)
    window.removeEventListener('focus', begin)
  })
  return capture
}

export function useSafeWindow() {
  const capture = useSafeButtons()
  const controller = new AbortController()
  onMounted(() => {
    const options = { capture: true, signal: controller.signal }
    window.addEventListener('click', capture, options)
    window.addEventListener('keydown', capture, options)
    window.addEventListener('keyup', capture, options)
    window.addEventListener('submit', capture, options)
  })
  onBeforeUnmount(() => controller.abort())
}
