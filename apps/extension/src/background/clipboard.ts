import type { ClipboardPlan } from '@local/app/clipboard'

/** In milliseconds: the longest time that a page plans, and a bit more. */
const LONGEST = 70_000

/** Clears what a page has copied, when its time is over. */
export function clearClipboard(): void {
  chrome.alarms.onAlarm.addListener(({ name }) => {
    if (name === 'clipboard')
      void clear()
  })
}

/** If it fails, nothing says that it was cleared, and the next page tells the user. */
async function clear(): Promise<void> {
  const { clipboard } = await chrome.storage.session.get<ClipboardPlan>('clipboard')
  // An alarm from before Chrome was closed.
  if (!clipboard)
    return
  const left = clipboard.at - Date.now()
  // Something else was copied just now. With more time left than any plan has, the clock has jumped.
  if (left > 1000 && left < LONGEST) {
    await chrome.alarms.create('clipboard', { when: clipboard.at })
    return
  }
  await navigator.clipboard.writeText('')
  await chrome.storage.session.set({ clipboardCleared: clipboard.at } satisfies ClipboardPlan)
}
