import { shallowRef } from 'vue'

/** What `PageParts` lets a screen reader say. */
export const spoken = shallowRef<{ id: number, text: string }[]>([])

let last = 0

/**
 * Lets a screen reader say a text, also while a dialog is open. Never a secret: it stands in the page for a while.
 * Gives what takes it away before that.
 */
export function speak(text: string): () => void {
  const id = ++last
  spoken.value = [
    ...spoken.value,
    { id, text },
  ]
  const takeBack = () => void (spoken.value = spoken.value.filter(entry => entry.id !== id))
  setTimeout(takeBack, 5000)
  return takeBack
}
