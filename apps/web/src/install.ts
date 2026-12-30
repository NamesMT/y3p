import type { Installation } from '@local/ui'
import { computed, shallowRef } from 'vue'

interface Prompt extends Event {
  prompt: () => Promise<unknown>
}

export function safariSteps(agent: string, touchPoints: number): Installation {
  if (/iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && touchPoints > 1))
    return 'home'
  return /Macintosh.*Version\/.*Safari\//.test(agent)
    ? 'dock'
    : 'none'
}

export function installation() {
  const mode = matchMedia('(display-mode: standalone)')
  const installed = shallowRef(mode.matches || !!(navigator as Navigator & { standalone?: boolean }).standalone)
  const offer = shallowRef<Prompt>()
  mode.addEventListener('change', () => {
    installed.value = mode.matches
  })
  window.addEventListener('appinstalled', () => {
    installed.value = true
  })
  window.addEventListener('beforeinstallprompt', (event) => {
    event.preventDefault()
    offer.value = event as Prompt
  })
  return {
    state: computed((): Installation => installed.value
      ? 'installed'
      : offer.value
        ? 'prompt'
        : safariSteps(navigator.userAgent, navigator.maxTouchPoints)),
    install() {
      const event = offer.value
      offer.value = undefined
      return event?.prompt()
    },
  }
}
