import type { Login } from './login'

// Between the popup and the background worker, which alone holds a login that waits.

export interface WaitingLogin {
  /** From the browser, never from the page */
  origin: string
  login: Login
  /** The user pressed the button in the page. */
  isAsked: boolean
}
export interface FromPopup { saveLogin: 'take' | 'forget', tab: number }

/** `null` if nothing waits for this tab. */
export function takeLogin(tab: number): Promise<WaitingLogin | null> {
  return chrome.runtime.sendMessage({ saveLogin: 'take', tab } satisfies FromPopup)
}
export async function forgetLogin(tab: number): Promise<void> {
  await chrome.runtime.sendMessage({ saveLogin: 'forget', tab } satisfies FromPopup)
}
