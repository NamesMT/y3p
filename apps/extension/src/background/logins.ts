import type { Login } from '../fill/login'
import type { FromBar, FromPage, Offer } from '../fill/save'
import type { FromPopup, WaitingLogin } from '../fill/waiting-login'
import type { Opened } from './fill'
import { siteOf } from '@local/app/fill/match'
import { numberOf } from '@local/app/session/keys'
import { markedNumbers } from '@local/app/vault/marks'
import { shows, viewOf } from '@local/app/vault/operations'
import { websiteAddress } from '@y3p/core'
import { entriesFor } from '../fill/known'
import { BAR } from '../fill/save'
import { canWorkEverywhere } from '../permissions'
import { savesLogins } from '../site-passkeys/arming'
import { openAll, openPopup } from './fill'

// A login that somebody typed waits here until the user has answered. It is only in a variable, never in a storage: if the
// browser stops this worker, the offer is gone. The bar in the page keeps the worker alive: see `fill/save.ts`.

/** In milliseconds */
const LIMIT = 5 * 60_000
/** The registrable domains where the user said "Not now", until the browser closes. In its memory only. */
const MUTED = 'login-muted'
/** The web app. Its master password is for no vault. */
const OURS = 'https://web.y3p.app'

interface Waiting extends WaitingLogin {
  tab: number
  site: string
  timer: ReturnType<typeof setTimeout>
  bar?: chrome.runtime.Port
  /** Whether to offer it. Not if it is saved already. */
  isOffered: Promise<boolean>
}
const waiting = new Map<number, Waiting>()

function forget(tab: number): void {
  const held = waiting.get(tab)
  if (!held)
    return
  clearTimeout(held.timer)
  waiting.delete(tab)
  held.bar?.disconnect()
  listen()
}

/** Only while something waits: each of these starts the worker. */
function listen(): void {
  const how = waiting.size
    ? 'addListener'
    : 'removeListener'
  chrome.tabs.onUpdated[how](onUpdated)
  chrome.tabs.onRemoved[how](forget)
}

function onUpdated(id: number, { status }: chrome.tabs.OnUpdatedInfo, { url }: chrome.tabs.Tab): void {
  const held = waiting.get(id)
  if (held && status === 'complete' && url)
    void offer(held, url).catch(() => {})
}
/** In the page after the login. On another website, such as one that only asked who the user is, it waits. */
async function offer(held: Waiting, url: string): Promise<void> {
  if (await siteOf(new URL(url).origin) !== held.site || !await held.isOffered || waiting.get(held.tab) !== held || held.bar)
    return
  await chrome.tabs.sendMessage(held.tab, { saveLogin: 'offer', isNew: held.login.isNew } satisfies Offer, { frameId: 0 })
}

/** The origin of a page that may send a login: the main frame of a tab, with our script in it */
function originOf({ id, tab, frameId, url }: chrome.runtime.MessageSender): string | null {
  const origin = url && URL.parse(url)?.origin
  return id === chrome.runtime.id && tab?.id !== undefined && !tab.incognito && frameId === 0 && origin && origin !== OURS && websiteAddress(origin) === origin
    ? origin
    : null
}

async function isWanted(origin: string): Promise<boolean> {
  if (!await savesLogins() || !await canWorkEverywhere() || !(await markedNumbers()).length)
    return false
  return !(await muted()).includes(await siteOf(origin))
}
async function muted(): Promise<string[]> {
  return (await chrome.storage.session.get<Record<string, string[]>>(MUTED))[MUTED] ?? []
}

/** The process of a page can be taken over, so its message is not trusted to have the right form. */
function loginIn(message: unknown): Login | null {
  const { account, password, isNew } = new Object(message) as Partial<Login>
  return typeof password === 'string' && password && password.length <= 1000 && (account === null || (typeof account === 'string' && account.length <= 1000))
    ? { account, password, isNew: isNew === true }
    : null
}

async function keep(tab: number, origin: string, login: Login): Promise<boolean> {
  const isOffered = Promise.withResolvers<boolean>()
  forget(tab)
  // At once: the next page can be there before anything else is known.
  const held: Waiting = {
    tab,
    origin,
    site: '',
    login,
    isAsked: false,
    timer: setTimeout(forget, LIMIT, tab),
    isOffered: isOffered.promise,
  }
  waiting.set(tab, held)
  listen()
  const isKept = await siteOf(origin)
    .then(site => held.site = site)
    .then(async () => await isWanted(origin) && !await isKnown(origin, login))
    .catch(() => false)
  isOffered.resolve(isKept)
  if (!isKept && waiting.get(tab) === held)
    forget(tab)
  return isKept
}

/**
 * Whether an open vault has it already, or has an entry for it that nobody can compare without the extra lock: y3p would
 * offer that after every login. Nobody knows what a locked vault has.
 */
async function isKnown(origin: string, login: Login): Promise<boolean> {
  const opened: Opened[] = []
  try {
    await openAll(opened)
    for (const { vault, row } of opened) {
      const found = await entriesFor(viewOf(vault, row).entries, origin, login)
      if (found.some(({ id }) => shows.hasPassword(vault, id, login.password) !== false))
        return true
    }
  }
  catch {
    // The popup finds out what is wrong with them.
  }
  finally {
    opened.forEach(({ vault }) => vault.lock())
  }
  return false
}

async function onBar(held: Waiting, windowId: number, said: FromBar): Promise<void> {
  if (said === 'no') {
    forget(held.tab)
    await chrome.storage.session.set({
      [MUTED]: [
        ...new Set([
          ...await muted(),
          held.site,
        ]),
      ],
    })
  }
  else if (said === 'save' && (await chrome.tabs.get(held.tab)).active) {
    held.isAsked = true
    await openPopup(windowId, { problem: null, kind: null })
  }
}

/** Listens at once, as Chrome demands of a background worker that it starts for an event. */
export function startLogins(): void {
  chrome.runtime.onMessage.addListener((message: FromPage | FromPopup, sender, reply) => {
    if (!message?.saveLogin)
      return
    if (message.saveLogin === 'take' || message.saveLogin === 'forget') {
      // Only the pages of the extension
      if (sender.id !== chrome.runtime.id || !sender.url?.startsWith(chrome.runtime.getURL('')))
        return
      if (message.saveLogin === 'forget') {
        forget(message.tab)
        return
      }
      void take(message.tab).then(reply, () => reply(null))
      return true
    }
    const origin = originOf(sender)
    const tab = sender.tab?.id
    if (!origin || tab === undefined)
      return
    const login = message.saveLogin === 'typed' && loginIn(message.login)
    const answer = message.saveLogin === 'wanted'
      ? isWanted(origin)
      : login
        ? keep(tab, origin, login)
        : message.saveLogin === 'done' && waiting.get(tab)?.origin === origin && waiting.get(tab)!.isOffered
    void Promise.resolve(answer).then(reply, () => reply(false))
    return true
  })
  chrome.runtime.onConnect.addListener((port) => {
    if (port.name !== BAR)
      return
    const { sender } = port
    const held = waiting.get(sender?.tab?.id ?? -1)
    const origin = sender && originOf(sender)
    if (!held || !origin)
      return port.disconnect()
    held.bar?.disconnect()
    held.bar = port
    port.onDisconnect.addListener(() => {
      void chrome.runtime.lastError
      if (held.bar === port)
        held.bar = undefined
    })
    port.onMessage.addListener((said: FromBar) => {
      if (waiting.get(held.tab) === held && held.bar === port)
        void onBar(held, sender.tab!.windowId, said).catch(() => {})
    })
  })
  // Whoever locks a vault wants nothing secret left. A vault that was locked before changes nothing here.
  chrome.storage.session.onChanged.addListener((changes) => {
    if (waiting.size && Object.entries(changes).some(([name, { newValue }]) => numberOf(name) !== null && newValue === undefined)) {
      [
        ...waiting.keys(),
      ].forEach(forget)
    }
  })
}

/** For the popup, while the tab is still on that website. */
async function take(tab: number): Promise<WaitingLogin | null> {
  const held = waiting.get(tab)
  const { url } = await chrome.tabs.get(tab)
  if (!held || !url || !await held.isOffered || await siteOf(new URL(url).origin) !== held.site)
    return null
  const { origin, login, isAsked } = held
  return { origin, login, isAsked }
}
