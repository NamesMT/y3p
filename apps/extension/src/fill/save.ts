import type { Login } from './login'
import { readLogin } from './login'

// Offers to save a login that somebody has just typed. It runs beside the scripts of the page, in its main frame, only if
// the user turned it on. It reads the fields when they are sent, and the background worker keeps the login: see
// `background/logins.ts`. The bar in the page never says what y3p knows, and its button only opens the popup.

/** From the page to the background worker, which answers each with a boolean. */
export type FromPage
  /** Whether it wants a login of this page at all. Asked when a field for a password gets the focus. */
  = | { saveLogin: 'wanted' }
    | { saveLogin: 'typed', login: Login }
  /** The fields are gone without a new page: whether to offer it now. */
    | { saveLogin: 'done' }
  /** The page has emptied the field and asks again: the password was wrong. */
    | { saveLogin: 'failed' }
/** To the page, when it is the one after the login. */
export interface Offer { saveLogin: 'offer', isNew: boolean }
/** The line of the bar. While it is open, the worker keeps the login, for some minutes. */
export const BAR = 'save-login'
/** The web app. Its master password is for no vault. */
export const OURS = 'https://web.y3p.app'
export type FromBar = 'save' | 'no' | 'still'

/** In milliseconds */
const LOOK = 500
const LOOKS = 60
/** So many of them with an empty field are a failed try. */
const EMPTY = 10
/** Chrome stops a worker that hears nothing for 30 seconds. */
const BEAT = 20_000

declare global {
  // eslint-disable-next-line vars-on-top
  var stopY3pSave: (() => void) | undefined
}

export function saveLogins(): void {
  if (globalThis.stopY3pSave || window !== window.top || !isSecureContext || location.origin === OURS)
    return
  const controller = new AbortController()
  const { signal } = controller
  let isWanted: boolean | null = null
  let looking: ReturnType<typeof setInterval> | undefined
  /** Another one after each login and each end: an answer to an earlier one is late. */
  let turn = 0
  let hide = () => {}

  const ask = (message: FromPage): Promise<boolean> => chrome.runtime.sendMessage(message).then(answer => answer === true, () => false)

  document.addEventListener('focusin', (event) => {
    const [field] = event.composedPath()
    if (field instanceof HTMLInputElement && field.type === 'password')
      void ask({ saveLogin: 'wanted' }).then(answer => isWanted = answer)
  }, { signal, capture: true })

  function take(form: HTMLFormElement | null): void {
    // Without an answer, the worker decides when it has it.
    if (isWanted === false || (isWanted === null && !document.querySelector('input[type=password]')))
      return
    const { login } = readLogin(false, form)
    if (!login)
      return
    hide()
    // Before the answer: until then an offer can come for this page, which is not the next one.
    look(login.isNew)
    const mine = turn
    void ask({ saveLogin: 'typed', login }).then((isKept) => {
      if (!isKept && turn === mine)
        endLook()
    })
  }
  function endLook(): void {
    turn++
    clearInterval(looking)
    looking = undefined
  }
  /** Many pages sign in without loading another one. */
  function look(isNew: boolean): void {
    let looks = 0
    let empty = 0
    endLook()
    looking = setInterval(() => {
      const { hasField, isEmpty } = readLogin(true)
      // After a failed try the old password is often taken out of its field. A new one is, when it was taken.
      const isDone = isNew
        ? !hasField || isEmpty
        : !hasField
      empty = isEmpty
        ? empty + 1
        : 0
      const hasFailed = !isDone && empty === EMPTY
      if (!isDone && !hasFailed && ++looks < LOOKS)
        return
      endLook()
      if (hasFailed)
        void ask({ saveLogin: 'failed' })
      if (isDone) {
        const mine = turn
        void ask({ saveLogin: 'done' }).then((isOffered) => {
          if (isOffered && turn === mine && !signal.aborted)
            show()
        })
      }
    }, LOOK)
  }

  window.addEventListener('submit', (event) => {
    if (event.isTrusted && event.target instanceof HTMLFormElement)
      take(event.target)
  }, { signal, capture: true })
  window.addEventListener('keydown', (event) => {
    const [field] = event.composedPath()
    if (event.isTrusted && event.key === 'Enter' && !event.isComposing && field instanceof HTMLInputElement)
      take(field.form)
  }, { signal, capture: true })
  window.addEventListener('click', (event) => {
    const [target] = event.composedPath()
    const button = target instanceof Element && target.closest('button, input[type=button], input[type=submit], input[type=image], [role=button]')
    if (!event.isTrusted || !button)
      return
    const { left, right, top, bottom } = button.getBoundingClientRect()
    const [x, y] = [(left + right) / 2, (top + bottom) / 2] as const
    const form = button.closest('form')
    // One that only shows the password stands in its field. One that sends a form is heard above.
    const isInField = Array.from((form ?? document).querySelectorAll('input[type=password]')).some((field) => {
      const box = field.getBoundingClientRect()
      return box.left < x && x < box.right && box.top < y && y < box.bottom
    })
    if (!isInField)
      take(form)
  }, { signal, capture: true })

  function show(): void {
    hide()
    const port = chrome.runtime.connect({ name: BAR })
    const beat = setInterval(() => port.postMessage('still' satisfies FromBar), BEAT)
    const host = document.createElement('div')
    const root = host.attachShadow({ mode: 'closed' })
    hide = () => {
      clearInterval(beat)
      port.disconnect()
      host.remove()
      hide = () => {}
    }
    port.onDisconnect.addListener(() => {
      // Asked for, or Chrome warns in the console of the page.
      void chrome.runtime.lastError
      hide()
    })

    host.style.cssText = 'all:initial!important;position:fixed!important;z-index:2147483647!important;top:12px!important;right:12px!important;max-width:min(340px,calc(100vw - 24px))!important'
    const box = document.createElement('div')
    box.setAttribute('role', 'group')
    box.style.cssText = 'box-sizing:border-box;padding:14px 16px;border:1px solid #6f4a3b;border-radius:12px;background:#fff8f3;color:#35211a;box-shadow:0 4px 18px #0004;font:15px/1.4 system-ui,sans-serif'
    const text = document.createElement('p')
    text.setAttribute('role', 'status')
    text.style.cssText = 'margin:0 0 12px;font-weight:600'
    root.append(box)
    box.append(text)
    for (const [name, said, colours] of [
      ['save', 'save', 'background:#9c4520;color:#fff'],
      ['notNow', 'no', 'background:none;color:#35211a'],
    ] as const) {
      const button = document.createElement('button')
      button.type = 'button'
      button.textContent = chrome.i18n.getMessage(name)
      button.style.cssText = `margin:0 8px 0 0;padding:8px 14px;border:1px solid #6f4a3b;border-radius:8px;font:inherit;font-weight:600;cursor:pointer;${colours}`
      button.addEventListener('click', (event) => {
        if (!event.isTrusted || !document.hasFocus())
          return
        port.postMessage(said satisfies FromBar)
        if (said === 'no')
          hide()
      })
      box.append(button)
    }
    document.documentElement.append(host)
    // Later, or a screen reader says nothing.
    setTimeout(() => text.textContent = chrome.i18n.getMessage('saveLogin'), 50)
  }

  // The next page shows it again. This one can come back with the back button.
  window.addEventListener('pagehide', () => {
    hide()
    endLook()
  }, { signal })

  function receive(message: unknown, _: unknown, reply: (isShown: boolean) => void): void {
    if (message === 'stopSaveLogin')
      return stop()
    const { saveLogin, isNew } = new Object(message) as Partial<Offer>
    // Only the address has changed, and `look` says what comes of it.
    if (saveLogin !== 'offer' || looking)
      return
    // Still a login page: it has probably failed.
    const isShown = isNew === true || !readLogin(true).hasField
    if (isShown)
      show()
    reply(isShown)
  }
  function stop(): void {
    globalThis.stopY3pSave = undefined
    controller.abort()
    endLook()
    hide()
    chrome.runtime.onMessage.removeListener(receive)
  }
  chrome.runtime.onMessage.addListener(receive)
  globalThis.stopY3pSave = stop
}
