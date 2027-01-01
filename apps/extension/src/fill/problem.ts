import type { PopupProblem } from '@local/ui'
import type { EntryType } from '@y3p/core'
import type { FillResult } from './start'

/** What the popup says about it. `null` if it was filled, or if nothing was chosen: whoever did that knows why. */
export function problemOf(result: FillResult): PopupProblem | null {
  switch (result.state) {
    case 'filled':
    case 'notChosen':
      return null
    case 'noFields':
      return { type: 'noField' }
    case 'foreignFrame':
      return { type: 'otherPart', address: `https://${result.host}` }
    case 'notAllowed':
      return { type: 'closedPage' }
    case 'needsClick':
      return { type: 'noAccess' }
    case 'notSecure':
    case 'pageChanged':
    case 'noAnswer':
      return { type: result.state }
  }
}

// From the background worker to the popup that it opens, in `chrome.storage.session`.

const NAME = 'fillProblem'
/** In milliseconds. A popup that closed before it read this leaves it, and the next one is about something else. */
const LIMIT = 10_000

/**
 * `kind`: what the page asks for, if something can be chosen for it. `picks`: the page can be filled, so the next
 * click on an entry is for that.
 */
export interface ForPopup {
  problem: PopupProblem | null
  kind: EntryType | null
  picks?: boolean
  quick?: { tab: number, origin: string, token: string }
}

export async function keepProblem(given: ForPopup): Promise<void> {
  await chrome.storage.session.set({
    [NAME]: {
      ...given,
      at: Date.now(),
    },
  })
}

/** The popup calls this once when it opens. */
export async function takeProblem(): Promise<ForPopup | null> {
  const { [NAME]: kept } = await chrome.storage.session.get<Record<string, ForPopup & { at: number }>>(NAME)
  await chrome.storage.session.remove(NAME)
  return kept && Math.abs(Date.now() - kept.at) < LIMIT
    ? {
        problem: kept.problem,
        kind: kept.kind,
        picks: kept.picks,
        quick: kept.quick,
      }
    : null
}
