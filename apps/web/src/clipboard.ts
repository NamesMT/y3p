import type { ClipboardPlan } from '@local/app/clipboard'
import type { Values } from '@local/app/platform'

/** In `sessionStorage`, only from the end of a page to the start of the next one in this tab: when to clear. */
const NEXT = 'clear-clipboard-at'

/**
 * Empties the clipboard while this tab lives. No browser lets a page without the focus do that, and some want a click
 * or a key too: so what failed is done with the next one. A page that loads again goes on with it.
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

  async function plan(time: number | null): Promise<void> {
    clearTimeout(timer)
    due = time
    if (time !== null)
      timer = setTimeout(clear, time - Date.now() + 10)
  }

  try {
    const at = Number(sessionStorage.getItem(NEXT))
    sessionStorage.removeItem(NEXT)
    if (at > 0) {
      void session.set({
        clipboard: { at },
      } satisfies ClipboardPlan)
      void plan(at)
    }
  }
  catch {}
  addEventListener('pagehide', () => {
    try {
      if (due !== null)
        sessionStorage.setItem(NEXT, String(due))
      else
        sessionStorage.removeItem(NEXT)
    }
    catch {}
  })
  return plan
}
