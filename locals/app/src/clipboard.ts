import type { Ref } from 'vue'
import { ref } from 'vue'
import { platform } from './platform'
import { deviceSettings } from './settings'

// Copying, for pages. The platform clears.

/** In `platform.session`. Whoever clears writes `clipboardCleared` when it is done. */
export interface ClipboardPlan {
  /** When to clear it. */
  clipboard?: { at: number }
  /** The `at` of the last plan that was carried out. */
  clipboardCleared?: number
}

/** In milliseconds: an alarm can be that late. */
const LATE = 5000

/**
 * Whether the text is on the clipboard: only then does the page say "Copied". The clearing is planned before
 * that, because a popup can close at any moment. If copying fails, the plan stays: it may be that of an earlier
 * copy. What has to be fetched first is given as a promise, right in the click: if that fails, nothing is copied.
 */
export async function copy(text: string | Promise<string>): Promise<boolean> {
  let isPlanned = false
  async function ready(): Promise<string> {
    const given = await text
    isPlanned = await planClearing()
    return given
  }
  try {
    // Safari takes it only in the click itself, where this can still be a promise.
    if (platform.isWebsite) {
      await navigator.clipboard.write([
        new ClipboardItem({
          'text/plain': ready(),
        }),
      ])
    }
    else {
      await navigator.clipboard.writeText(await ready())
    }
    if (!isPlanned)
      void forgetPlan().catch(() => {})
    return true
  }
  catch {
    return false
  }
}

/** Also for what the user copied with the keyboard. `false` if the user wants no clearing. */
export async function planClearing(): Promise<boolean> {
  const { clearAfter } = await deviceSettings.getValue()
  if (clearAfter === null)
    return false
  const at = Date.now() + clearAfter * 1000
  await platform.session.set({
    clipboard: { at },
  } satisfies ClipboardPlan)
  await platform.clearClipboardAt(at)
  return true
}

/** After a copy that replaced what the plan was for. */
async function forgetPlan(): Promise<void> {
  await platform.session.remove('clipboard')
  await platform.clearClipboardAt(null)
}

/** `notCleared`: what was copied last may still be there, although its time is over. Until `forget`. */
export function watchClipboard(): { notCleared: Readonly<Ref<boolean>>, forget: () => Promise<void> } {
  const notCleared = ref(false)
  let timer: ReturnType<typeof setTimeout> | undefined

  async function look(): Promise<void> {
    clearTimeout(timer)
    const { clipboard, clipboardCleared } = await platform.session.get<ClipboardPlan>(['clipboard', 'clipboardCleared'])
    const isDone = !clipboard || clipboardCleared === clipboard.at
    const left = isDone
      ? 0
      : clipboard.at + LATE - Date.now()
    notCleared.value = !isDone && left <= 0
    if (left > 0) {
      clearTimeout(timer)
      timer = setTimeout(look, left)
    }
  }
  platform.session.watch((changes) => {
    if ('clipboard' in changes || 'clipboardCleared' in changes)
      void look()
  })
  void look()

  return {
    notCleared,
    async forget() {
      notCleared.value = false
      await forgetPlan()
    },
  }
}
