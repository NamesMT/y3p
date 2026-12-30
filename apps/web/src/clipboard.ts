import type { ClipboardPlan } from '@local/app/clipboard'
import type { Values } from '@local/app/platform'

/**
 * Empties the clipboard while this tab lives. No browser lets a page without the focus do that, and some want a click
 * or a key too: so what failed is done with the next one.
 */
export function clearing(session: Values): (time: number | null) => Promise<void> {
  let due: number | null = null
  let timer: ReturnType<typeof setTimeout> | undefined

  async function clear(): Promise<void> {
    const time = due
    if (time === null || time > Date.now())
      return
    try {
      await navigator.clipboard.writeText('')
      await session.set({ clipboardCleared: time } satisfies ClipboardPlan)
      if (due === time)
        due = null
    }
    catch {}
  }
  // First, so that what a button copies comes after it.
  for (const event of ['focus', 'click', 'keydown'])
    addEventListener(event, clear, { capture: true })

  return async (time) => {
    clearTimeout(timer)
    due = time
    if (time !== null)
      timer = setTimeout(clear, time - Date.now() + 10)
  }
}
