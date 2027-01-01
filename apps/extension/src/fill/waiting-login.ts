import type { Login } from './login'

// Between the popup and the background worker, which alone holds a login that waits.

export interface WaitingLogin {
  /** From the browser, never from the page */
  origin: string
  login: Login
  /** When it is forgotten */
  until: number
  /** The user pressed the button in the page. */
  isAsked: boolean
}
/** In milliseconds. How long a login is kept before the user has chosen to save it. */
export const LIMIT = 5 * 60_000
export interface FromPopup { saveLogin: 'take' | 'forget', tab: number }

/** `null` if nothing waits for this tab. */
export function takeLogin(tab: number): Promise<WaitingLogin | null> {
  return chrome.runtime.sendMessage({ saveLogin: 'take', tab } satisfies FromPopup)
}
export async function forgetLogin(tab: number): Promise<void> {
  await chrome.runtime.sendMessage({ saveLogin: 'forget', tab } satisfies FromPopup)
}
