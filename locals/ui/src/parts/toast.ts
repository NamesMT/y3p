import { t } from '@local/locales'
import { shallowRef } from 'vue'
import { speak } from '../lib/speak'

export interface ToastAction {
  label: string
  /** It may move the focus. Otherwise the focus goes back to where it was before the toast. */
  run: () => void
}

/** One at a time: the popup has no room for more. */
export const current = shallowRef<{ id: number, text: string, action?: ToastAction }>()

/** The places for toasts in the open dialogs, the topmost last. */
export const hosts = shallowRef<HTMLElement[]>([])

let last = 0

/** Shows a text for some seconds, and lets a screen reader say it. Gives what takes it away before that. */
export function toast(text: string, action?: ToastAction): () => void {
  const id = ++last
  current.value = { id, text, action }
  // The first Tab goes to the toast itself.
  const takeBack = speak(action
    ? t('page.toastKeys', {
        text: text.replace(/[.。]$/, ''),
        action: action.label,
      })
    : text)
  return () => {
    if (current.value?.id === id)
      current.value = undefined
    takeBack()
  }
}
