import type { Asker, AskReply, WaitingCall } from '@local/app/site-passkeys/types'
import type { EntryView } from '@local/ui'
import type { ToBackground } from '../site-passkeys/waiting'
import type { Opened } from './fill'
import { hasSlept } from '@local/app/session/locking'
import { fitting, rpIdOf } from '@local/app/site-passkeys/fitting'
import { withSitePasskeys } from '@local/app/site-passkeys/known'
import { markedNumbers } from '@local/app/vault/marks'
import { viewOf } from '@local/app/vault/operations'
import { websiteAddress } from '@y3p/core'
import { canWorkEverywhere } from '../permissions'
import { updateScripts } from '../site-passkeys/arming'
import { checkedCall, limitOf } from '../site-passkeys/asked'
import { limitedChecks } from '../site-passkeys/related'
import { keepSignal } from '../site-passkeys/signals'
import { answer, dropCall, forgetTab, keepCall, keepMissed, keepTaken, keepWindow, readCall, shownWindow } from '../site-passkeys/waiting'
import { canUnlock, openAll } from './fill'

// Decides who takes the request of a website for a passkey: the browser, or y3p, with its window or the popup. In doubt it is the browser.
// Nothing here signs or changes anything: that needs a click of the user in y3p.

type Ask = Extract<ToBackground, { sitePasskeys: 'ask' }>

/** In milliseconds, and less than the page waits: from then on the browser has the request. */
const LIMIT = 1200
const checkRelated = limitedChecks()
const SIZE = { width: 400, height: 560 }

async function hasVault(): Promise<boolean> {
  return (await markedNumbers()).length > 0
}

export function startSitePasskeys(): void {
  chrome.runtime.onMessage.addListener((message: ToBackground, sender, reply: (answer: AskReply | boolean) => void) => {
    // Only our own scripts, in a page of the web
    if (sender.id !== chrome.runtime.id || !message?.sitePasskeys)
      return
    const asker = askerOf(sender)
    switch (message.sitePasskeys) {
      case 'exists':
        void (asker
          ? hasVault()
          : Promise.resolve(false)).catch(() => false).then(reply)
        return true
      case 'signal':
        if (asker?.frameId === 0) {
          void keepSignal(asker.origin, message.method, message.options).then(() => reply(true), () => reply(false))
          return true
        }
        return
      case 'taken':
        if (asker)
          void keepTaken(asker)
        return
      case 'abort':
        // A page going into the back/forward cache may no longer be active.
        if (sender.documentId)
          void end(String(message.id), sender.documentId)
        return
      case 'ask':
        void takes(message, asker).catch(() => 'browser' as const).then(reply)
        return true
    }
  })
  // However the window is closed, the website gets an answer.
  chrome.windows.onRemoved.addListener(number => void closed(number))
  chrome.tabs.onRemoved.addListener(tab => void forgetTab(tab))

  const update = () => void updateScripts().catch(() => {})
  chrome.runtime.onInstalled.addListener(update)
  chrome.runtime.onStartup.addListener(update)
  chrome.permissions.onAdded.addListener(update)
  chrome.permissions.onRemoved.addListener(update)
}

/** Everything about the page comes from the browser here. `null`: y3p leaves this page alone. */
function askerOf({ tab, frameId, documentId, origin, documentLifecycle }: chrome.runtime.MessageSender): Asker | null {
  if (tab?.id === undefined || frameId === undefined || !documentId || !origin || websiteAddress(origin) !== origin)
    return null
  if (import.meta.env.FIREFOX
    ? frameId !== 0
    : documentLifecycle !== 'active') {
    return null
  }
  let topOrigin: string | null = null
  if (frameId !== 0) {
    // Without access to the page around it, nobody could tell the user its name.
    topOrigin = tab.url
      ? new URL(tab.url).origin
      : ''
    if (websiteAddress(topOrigin) !== topOrigin)
      return null
  }
  return {
    tabId: tab.id,
    windowId: tab.windowId,
    frameId,
    documentId,
    origin,
    topOrigin,
  }
}

/** The page was faster. */
const aborted = new Set<string>()

async function takes({ id, call: given, isForKey, isAllowed, isCrossOrigin, hasGesture }: Ask, found: Asker | null): Promise<AskReply> {
  const call = checkedCall(given)
  if (!found || !call || isAllowed !== true || !/^[0-9a-f-]{36}$/.test(id))
    return 'browser'
  // A frame of the same website can also stand in a frame of another one.
  const isForeign = isCrossOrigin !== false || (found.topOrigin !== null && found.topOrigin !== found.origin)
  if (isForeign && (call.type === 'create' || found.topOrigin === null || !await canWorkEverywhere()))
    return 'browser'
  const asker = {
    ...found,
    topOrigin: isForeign
      ? found.topOrigin
      : null,
  }
  const waiting: WaitingCall = {
    id,
    call,
    asker,
    until: Date.now() + limitOf(call),
  }
  if (call.type === 'get' && call.isConditional) {
    const count = await inTime(look(waiting, isForKey))
    if (count === null || aborted.has(id))
      return 'browser'
    return await keepCall(waiting, count)
      ? { until: waiting.until }
      : 'browser'
  }
  return await inTurn(async () => {
    // Longer than that, the page waits for nobody.
    if (Date.now() - (waiting.until - limitOf(call)) > LIMIT || await hasWindow())
      return 'browser'
    const count = await inTime(look(waiting, isForKey))
    if (count === null || aborted.has(id) || !await mayOpen(asker, hasGesture === true))
      return 'browser'
    if (!await keepCall(waiting))
      return 'browser'
    // The page hears first that it has to wait.
    const isOpen = openWindow(waiting)
    void inTurn(() => isOpen)
    return { until: waiting.until }
  })
}

function inTime<T>(run: Promise<T | null>): Promise<T | null> {
  return Promise.race([
    run,
    new Promise<null>(resolve => setTimeout(resolve, LIMIT, null)),
  ])
}

let last: Promise<unknown> = Promise.resolve()
/** One after the other, or two requests could open two windows. */
function inTurn<T>(run: () => Promise<T>): Promise<T> {
  const next = last.then(run)
  last = next.catch(() => {})
  return next
}

/**
 * How many passkeys fit, or `null` if there is nothing for y3p to do. 0: a vault first has to be unlocked, or a new passkey can
 * be saved.
 */
async function look(waiting: WaitingCall, isForKey: boolean): Promise<number | null> {
  const { call, asker } = waiting
  let rpId = await rpIdOf(call, asker.origin)
  if (!rpId) {
    // Whether a particular passkey exists must not determine whether its domain sees a request.
    if (!call.rpId || asker.frameId !== 0 || !await hasVault() || !await checkRelated(asker.tabId, call.rpId, asker.origin))
      return null
    rpId = call.rpId
    waiting.related = { rpId, origin: asker.origin }
    waiting.until = Math.min(waiting.until, Date.now() + 300_000)
  }
  const opened: Opened[] = []
  try {
    // After a sleep, whoever shows a vault next locks all of them.
    if (!await hasSlept() && !await openAll(opened))
      return null
    if (call.type === 'create') {
      if (opened.some(({ vault }) => !vault.isReadOnly() && !vault.isRemoved()))
        return 0
    }
    else {
      const entries: EntryView[] = opened.flatMap(({ vault, row }) => viewOf(vault, row).entries)
      const count = fitting(entries, call, rpId).length
      if (count)
        return count
      // Nobody knows whether it is one of those that the website names.
      if (isForKey)
        return null
    }
    const canUnlockAny = async (numbers: number[]) => (await Promise.all(numbers
      .filter(number => !opened.some(({ row }) => row.number === number))
      .map(canUnlock))).includes(true)
    if (await canUnlockAny(await withSitePasskeys()))
      return 0
    // The popup says it then.
    if (call.type === 'create' && !opened.length && await canUnlockAny(await markedNumbers()))
      await keepMissed(asker)
    return null
  }
  finally {
    opened.forEach(({ vault }) => vault.lock())
  }
}

// A page that nobody has clicked can open one window, and no more, also not after it has loaded itself again. A click counts for the
// website in this tab.

const QUIET = 'site-quiet'

async function mayOpen({ tabId, origin }: Asker, hasGesture: boolean): Promise<boolean> {
  const { [QUIET]: seen = [] } = await chrome.storage.session.get<Record<string, string[]>>(QUIET)
  const name = `${tabId} ${origin}`
  const others = seen.filter(other => other !== name)
  if (!hasGesture && others.length !== seen.length)
    return false
  await chrome.storage.session.set({
    [QUIET]: hasGesture
      ? others
      : [...others, name].slice(-1000),
  })
  return true
}

// The window. There is only one, for one request.

const isThere = (number: number): Promise<boolean> => chrome.windows.get(number).then(() => true, () => false)

/** One whose request is over only still says so. It gives way to the next request. */
async function hasWindow(): Promise<boolean> {
  const found = await shownWindow()
  if (!found || !await isThere(found.number))
    return false
  if (found.isHeld || await readCall(found.id))
    return true
  await chrome.windows.remove(found.number).catch(() => {})
  return false
}

/** Firefox never answers `windows.create` if the window is closed while it opens. This gives its number then, too. */
async function create(options: chrome.windows.CreateData): Promise<number> {
  const number = chrome.windows.create(options).then(made => made!.id!)
  if (!import.meta.env.FIREFOX)
    return number
  const opened = new Set<number>()
  const gone = Promise.withResolvers<number>()
  const onCreated = ({ id, type }: chrome.windows.Window) => void (type === 'popup' && opened.add(id!))
  const onRemoved = (number: number) => void (opened.has(number) && gone.resolve(number))
  chrome.windows.onCreated.addListener(onCreated)
  chrome.windows.onRemoved.addListener(onRemoved)
  try {
    return await Promise.race([number, gone.promise])
  }
  finally {
    chrome.windows.onCreated.removeListener(onCreated)
    chrome.windows.onRemoved.removeListener(onRemoved)
  }
}

async function openWindow(waiting: WaitingCall): Promise<void> {
  const { id, asker } = waiting
  const options = {
    ...SIZE,
    type: 'popup' as const,
    url: `passkey.html#${id}`,
  }
  try {
    const { left = 0, top = 0, width = 0 } = await chrome.windows.get(asker.windowId)
    const place = {
      left: Math.max(left, left + width - SIZE.width - 20),
      top: top + 60,
    }
    // The browser refuses a place that is not on the screen.
    const number = await create({
      ...options,
      ...place,
    }).catch(() => create(options))
    await keepWindow({ id, number })
    if (!await isThere(number))
      return await closed(number)
    if (aborted.has(id) || ((asker.topOrigin || waiting.related) && !await readCall(id)))
      await chrome.windows.remove(number)
  }
  catch {
    await answer(waiting, { type: 'browser' })
  }
}

async function closed(number: number): Promise<void> {
  const found = await shownWindow()
  if (found?.number !== number)
    return
  await keepWindow(null)
  const waiting = await readCall(found.id)
  if (waiting)
    await answer(waiting, { type: 'refused', name: 'NotAllowedError' })
}

/** The page does not want it any more. It can only end its own. */
async function end(id: string, documentId: string): Promise<void> {
  aborted.add(id)
  // It can still be on its way.
  setTimeout(() => aborted.delete(id), 10_000)
  const waiting = await readCall(id)
  if (!waiting || waiting.asker.documentId !== documentId)
    return
  await dropCall(waiting)
  const found = await shownWindow()
  // What it saves would be lost, or nobody would say that it is there.
  if (found?.id === id && !found.isHeld)
    await chrome.windows.remove(found.number).catch(() => {})
}
