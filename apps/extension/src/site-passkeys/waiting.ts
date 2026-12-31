import type { FromBridge, SiteAnswer, ToBridge, WaitingCall } from '@local/app/site-passkeys/types'
import { canWorkEverywhere } from '../permissions'

// The requests of websites that wait for the user, in `chrome.storage.session`: the background worker can stop meanwhile. The window and the popup
// read them here, and answer.

type Ask = Extract<FromBridge, { sitePasskeys: 'ask' }>
/** `isForKey`: see `callOf`. `exists`: whether there is a vault, answered by a boolean. */
export type ToBackground = Exclude<FromBridge, Ask> | (Ask & { isForKey: boolean }) | { sitePasskeys: 'exists' } | { sitePasskeys: 'signal', method: string, options: unknown }
/** Whether the page still waits for it. */
export interface ToOpenBridge { sitePasskeys: 'still', id: string }

const PREFIX = 'site-call-'
const TAKEN = 'site-taken-'
const MISSED = 'site-missed-'
const WINDOW = 'site-window'
const nameOf = (id: string) => PREFIX + id
const { session } = chrome.storage

const isAutofill = ({ call }: WaitingCall): boolean => call.type === 'get' && call.isConditional

/** `false` also if the page has changed: its document has another id then. */
async function tell({ tabId, frameId, documentId }: WaitingCall['asker'], message: ToBridge | ToOpenBridge): Promise<boolean> {
  try {
    // With the document alone Chrome can wait for a page in the back/forward cache to come back.
    return await chrome.tabs.sendMessage(tabId, message, { frameId, documentId }) === true
  }
  catch {
    return false
  }
}

export async function allCalls(): Promise<WaitingCall[]> {
  const found = await session.get<Record<string, WaitingCall>>(null)
  return Object.keys(found).filter(name => name.startsWith(PREFIX)).map(name => found[name]!)
}

/** Whether the page waits for the answer. */
export async function isWaiting(waiting: WaitingCall): Promise<boolean> {
  const { id, asker } = waiting
  if ((asker.topOrigin || waiting.related) && !await canWorkEverywhere()) {
    await leaveFrame(waiting)
    return false
  }
  if (await tell(asker, { sitePasskeys: 'still', id }))
    return true
  await dropCall(waiting)
  return false
}

/** `fitting`: how many passkeys fit an autofill request, for the button of y3p. */
export async function keepCall(waiting: WaitingCall, fitting = 0): Promise<boolean> {
  await session.set({ [nameOf(waiting.id)]: waiting })
  await session.remove(MISSED + waiting.asker.tabId)
  if (isAutofill(waiting))
    await showNumber(waiting.asker.tabId, fitting)
  // The tab may have gone away while the worker was looking for a passkey.
  return await isWaiting(waiting)
}

/** For the window, whose address has the id. `null` if nobody waits for it any more, or its time is over. */
export async function readCall(id: string): Promise<WaitingCall | null> {
  const { [nameOf(id)]: waiting } = await session.get<Record<string, WaitingCall>>(nameOf(id))
  if (waiting && waiting.until <= Date.now()) {
    await dropCall(waiting)
    return null
  }
  return waiting ?? null
}

/** The autofill request of the page in a tab, for the popup. */
export async function heldFor(tabId: number): Promise<WaitingCall | null> {
  const held = (await allCalls()).filter(waiting => isAutofill(waiting) && waiting.asker.tabId === tabId)
  for (const waiting of held) {
    if (waiting.until <= Date.now())
      await dropCall(waiting)
    else if (await isWaiting(waiting))
      return waiting
  }
  return null
}

/** Without an answer: the page wants none. */
export async function dropCall(waiting: WaitingCall): Promise<void> {
  await session.remove(nameOf(waiting.id))
  if (isAutofill(waiting) && !(await allCalls()).some(other => isAutofill(other) && other.asker.tabId === waiting.asker.tabId))
    await showNumber(waiting.asker.tabId, 0)
}

/** Only the first answer reaches the page. `false`: the page is gone, or has stopped waiting. */
export async function answer(waiting: WaitingCall, answer: SiteAnswer): Promise<boolean> {
  await dropCall(waiting)
  // Access can change even while the user is answering.
  if ((waiting.asker.topOrigin || waiting.related) && !await canWorkEverywhere()) {
    await giveBack(waiting)
    return false
  }
  if (answer.type === 'credential' && waiting.until <= Date.now()) {
    await tell(waiting.asker, {
      sitePasskeys: 'answer',
      id: waiting.id,
      answer: { type: 'refused', name: 'NotAllowedError' },
    })
    return false
  }
  return await tell(waiting.asker, { sitePasskeys: 'answer', id: waiting.id, answer })
}

/** The user turned off access while a frame was waiting. Dismiss its question without reporting a refusal or a page change. */
async function giveBack({ id, asker }: WaitingCall): Promise<void> {
  await tell(asker, {
    sitePasskeys: 'answer',
    id,
    answer: { type: 'browser' },
  })
  const found = await shownWindow()
  if (found?.id === id)
    await chrome.windows.remove(found.number).catch(() => {})
}

export async function leaveFrame(waiting: WaitingCall): Promise<void> {
  await dropCall(waiting)
  await giveBack(waiting)
}

/** Chrome takes it away itself when the tab goes to another page. */
async function showNumber(tabId: number, count: number): Promise<void> {
  await chrome.action.setBadgeText({
    tabId,
    text: count
      ? String(count)
      : '',
  // The tab is closed.
  }).catch(() => {})
}

// What the popup says about the page of a tab. It holds for that document only.

type Frame = Pick<WaitingCall['asker'], 'frameId' | 'documentId'>
async function keepFor(name: string, { tabId, frameId, documentId }: WaitingCall['asker']): Promise<void> {
  await session.set({
    [name + tabId]: { frameId, documentId },
  })
}
export async function pageNotice(tabId: number): Promise<'taken' | 'missed' | null> {
  const notices = await session.get<Record<string, Frame>>([TAKEN + tabId, MISSED + tabId])
  const taken = notices[TAKEN + tabId]
  if (taken && await isThere(tabId, taken))
    return 'taken'
  const missed = notices[MISSED + tabId]
  return missed && await isThere(tabId, missed)
    ? 'missed'
    : null
}

/** Whether the bridge is in the page. Any answer is from it. */
export async function isThere(tabId: number, frame?: Frame): Promise<boolean> {
  return await chrome.tabs.sendMessage(tabId, { sitePasskeys: 'still', id: '' } satisfies ToOpenBridge, frame ?? { frameId: 0 }).then(() => true, () => false)
}

/** Another extension has fixed its own function in this page. */
export const keepTaken = (asker: WaitingCall['asker']): Promise<void> => keepFor(TAKEN, asker)
/** The page wanted a new passkey while all vaults were locked. The browser got the request. */
export const keepMissed = (asker: WaitingCall['asker']): Promise<void> => keepFor(MISSED, asker)

export async function forgetTab(tabId: number): Promise<void> {
  const calls = (await allCalls()).filter(({ asker }) => asker.tabId === tabId)
  await session.remove([
    TAKEN + tabId,
    MISSED + tabId,
    ...calls.map(({ id }) => nameOf(id)),
  ])
}

/** The window. There is only one, for one request. */
export interface Shown {
  id: string
  number: number
  /** It is saving a passkey, and closes by itself. */
  isHeld?: boolean
}
export async function shownWindow(): Promise<Shown | null> {
  const { [WINDOW]: found } = await session.get<Record<string, Shown>>(WINDOW)
  return found ?? null
}
export async function keepWindow(shown: Shown | null): Promise<void> {
  if (shown)
    await session.set({ [WINDOW]: shown })
  else
    await session.remove(WINDOW)
}
/** For the window itself */
export async function holdWindow(id: string, isHeld: boolean): Promise<void> {
  const found = await shownWindow()
  if (found?.id === id)
    await keepWindow({ ...found, isHeld })
}
