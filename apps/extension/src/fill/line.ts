import type { Fields, Order, Outcome, Values } from './page'
import { page } from './page'

/** In milliseconds: for the script to say what it sees, and to fill. */
const CHECK_LIMIT = 3000
const FILL_LIMIT = 2000

export type LineProblem
  /** Nothing was filled. */
  = | 'pageChanged'
  /** Nobody knows whether something was filled. */
    | 'noAnswer'
  /** Chrome keeps extensions out of this page, or it has no origin of its own. */
    | 'notAllowed'
  /**
   * Chrome gives access only after a click on the button of the extension, or its shortcut. For a few pages,
   * such as `about:blank`, it gives none even then, and does not say so.
   */
    | 'needsClick'

export class LineError extends Error {
  override name = 'LineError'

  constructor(readonly problem: LineProblem) {
    super(problem)
  }
}

export interface Line {
  /** From Chrome, never from the page */
  origin: string
  fields: Fields
  /** Works once. */
  fill: (values: Values) => Promise<Outcome>
  close: () => void
}

/**
 * Puts the script into the page of a tab, which opens a direct line from exactly that document. The line
 * ends when the page is replaced. So does a document id, but Chrome runs scripts in the next page for an old one.
 *
 * Chrome shows every new port to all parts of the extension that listen. Those have to leave ports alone whose
 * names they do not know, as this does.
 */
export async function openLine(tabId: number, target = ''): Promise<Line> {
  const name = `fill-${crypto.randomUUID()}`
  const messages: unknown[] = []
  let port: chrome.runtime.Port | undefined
  let problem: LineProblem | undefined
  let wake = () => {}

  function close(why: LineProblem = 'pageChanged'): void {
    problem ??= why
    chrome.runtime.onConnect.removeListener(connect)
    port?.disconnect()
    wake()
  }

  function connect(other: chrome.runtime.Port): void {
    if (other.name !== name)
      return
    const { tab, frameId, origin, documentLifecycle } = other.sender ?? {}
    // Chrome may already keep the page for the back button, and then gives it another frame id.
    if (import.meta.env.FIREFOX
      ? !tab?.active
      : documentLifecycle !== 'active') {
      other.disconnect()
      close('pageChanged')
      return
    }
    if (port || tab?.id !== tabId || frameId !== 0 || !origin || origin === 'null') {
      other.disconnect()
      close('notAllowed')
      return
    }
    port = other
    port.onMessage.addListener((message) => {
      messages.push(message)
      wake()
    })
    port.onDisconnect.addListener(() => {
      // Asked for, or Chrome warns in the console.
      void chrome.runtime.lastError
      close()
    })
  }

  async function next(until: number): Promise<unknown> {
    while (messages.length === 0) {
      if (problem)
        throw new LineError(problem)
      const rest = until - Date.now()
      if (rest <= 0)
        throw new LineError('noAnswer')
      await new Promise<void>((resolve) => {
        const timer = setTimeout(resolve, rest)
        wake = () => {
          clearTimeout(timer)
          resolve()
        }
      })
    }
    return messages.shift()
  }

  chrome.runtime.onConnect.addListener(connect)
  const injected = putInto(tabId, name, target).catch(async error => close(await reasonFor(tabId, error)))

  try {
    const fields = readFields(await next(Date.now() + CHECK_LIMIT))
    // Firefox has no documentLifecycle. Check the browser's document id on both ends.
    if (import.meta.env.FIREFOX) {
      const id = await injected
      if (!id || id !== port?.sender?.documentId || problem)
        throw new LineError('pageChanged')
    }
    const origin = port!.sender!.origin!
    return {
      origin,
      fields,
      close,
      async fill(values) {
        if (problem)
          throw new LineError(problem)
        const until = Date.now() + FILL_LIMIT
        port!.postMessage({ until, origin, values } satisfies Order)
        try {
          const outcome = await next(until)
          return typeof outcome === 'number'
            ? outcome
            : null
        }
        catch {
          // Also if the line ended: that may have been after the page got the values.
          throw new LineError('noAnswer')
        }
        finally {
          close()
        }
      },
    }
  }
  catch (error) {
    close()
    throw error
  }
}

async function putInto(tabId: number, name: string, target: string): Promise<string | undefined> {
  for (let tries = 1; ; tries++) {
    try {
      const result = await chrome.scripting.executeScript({
        target: { tabId },
        func: page,
        args: [name, target],
        // Otherwise it waits for a page that never finishes loading.
        injectImmediately: true,
      })
      return import.meta.env.FIREFOX
        ? result[0]?.documentId
        : undefined
    }
    catch (error) {
      // For a moment after a page was loaded, its process may not know yet of the access that a shortcut gave.
      // Chrome itself knows, and tells the address.
      const isEarly = /Cannot access contents of the page/.test(String(error))
        && (await chrome.tabs.get(tabId).catch(() => null))?.url !== undefined
      if (!isEarly || tries === 5)
        throw error
      await new Promise(resolve => setTimeout(resolve, 100))
    }
  }
}

/** Why Chrome did not run the script */
async function reasonFor(tabId: number, error: unknown): Promise<LineProblem> {
  const tab = await chrome.tabs.get(tabId).catch(() => null)
  if (!tab || /\b(?:removed|closed)\b|No frame/i.test(String(error)))
    return 'pageChanged'
  // Chrome tells the address only of a page to which the extension has access.
  return tab.url !== undefined || /chrome:\/\/|gallery/.test(String(error))
    ? 'notAllowed'
    : 'needsClick'
}

/** The process of a page can be taken over, so its message is not trusted to have the right form. */
function readFields(message: unknown): Fields {
  const { login, password, code, foreign } = new Object(message) as Partial<Fields>
  return {
    login: login === true,
    password: password === true,
    code: code === true,
    foreign: Array.isArray(foreign)
      ? foreign.filter(host => typeof host === 'string')
      : [],
  }
}
