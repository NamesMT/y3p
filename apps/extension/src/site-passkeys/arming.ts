import { websiteAddress } from '@y3p/core'
import { askEverywhere, canWorkEverywhere, EVERYWHERE, forgetEverywhere, isEverywhere, leaveEverywhere, rememberEverywhere } from '../permissions'
import { allCalls, leaveFrame } from './waiting'

// The passkey scripts and the optional field button run on demand or with always-on access. The offer to save logins runs only
// with that.

const BRIDGE = 'passkey-bridge.js'
const PAGE = 'passkey-page.js'
const EVERY = 'every'
const CLICK = 'click'
const QUICK = 'quick-field'
const SAVE = 'save-login'

type Script = chrome.scripting.RegisteredContentScript

/** In this order: the script of the page asks whether the bridge is there. */
function scripts(name: string, matches: string[], isPersistent: boolean): Script[] {
  const both = {
    matches,
    allFrames: true,
    runAt: 'document_start' as const,
    persistAcrossSessions: isPersistent,
  }
  return [
    {
      ...both,
      id: `${name}-bridge`,
      js: [BRIDGE],
    },
    {
      ...both,
      id: `${name}-page`,
      js: [PAGE],
      world: 'MAIN',
    },
  ]
}

async function registered(prefix: string): Promise<string[]> {
  return (await chrome.scripting.getRegisteredContentScripts()).map(({ id }) => id).filter(id => id.startsWith(prefix))
}
async function unregister(prefix: string): Promise<void> {
  const ids = await registered(prefix)
  if (ids.length)
    await chrome.scripting.unregisterContentScripts({ ids })
}

/** The popup and the background worker can do it at the same time. */
const alone = <T>(run: () => Promise<T>): Promise<T> => navigator.locks.request('passkey-scripts', run)

async function register(name: string, matches: string[], isPersistent: boolean): Promise<void> {
  if ((await registered(`${name}-`)).length !== 2) {
    await unregister(`${name}-`)
    await chrome.scripting.registerContentScripts(scripts(name, matches, isPersistent))
  }
}

/**
 * After the click on the button of y3p, its shortcut or its right-click item. In Chrome the scripts also run in the next pages of
 * the same origin in this tab, for as long as Chrome leaves y3p the access. `needsClick`: there is none.
 */
export async function armTab(tab: chrome.tabs.Tab): Promise<'armed' | 'needsClick' | 'notAllowed'> {
  const { url } = await chrome.tabs.get(tab.id!).catch(() => tab)
  if (!url)
    return 'needsClick'
  const address = websiteAddress(url)
  // activeTab is enough for this document, independently of automatic passkey detection.
  if (address) {
    await alone(async () => {
      if (await quickEnabled())
        await run(tab.id!, `${QUICK}.js`)
    }).catch(() => {})
  }
  const { protocol, hostname, origin } = new URL(url)
  // An IP address can have no passkeys.
  if (!address || /^[\d.]+$|:/.test(hostname))
    return 'notAllowed'
  try {
    // By origin, not by tab: two tabs of one website would get each script twice. Firefox has no access after a reload.
    if (!import.meta.env.FIREFOX) {
      await alone(async () => {
        if (!await isEverywhere())
          await register(`${CLICK}-${origin}`, [`${protocol}//${hostname}/*`], false)
      })
    }
    for (const script of [BRIDGE, PAGE])
      await run(tab.id!, script)
    return 'armed'
  }
  catch {
    return 'notAllowed'
  }
}

/** Both do nothing where they are already. */
async function run(tabId: number, file: string): Promise<void> {
  for (let tries = 1; ; tries++) {
    try {
      await chrome.scripting.executeScript({
        target: { tabId, allFrames: file !== `${QUICK}.js` && !import.meta.env.FIREFOX },
        files: [file],
        world: file === PAGE
          ? 'MAIN'
          : 'ISOLATED',
        injectImmediately: true,
      })
      return
    }
    catch (error) {
      // As in `line.ts`: the process of a new page may not know of the access yet.
      if (tries === 5 || !/Cannot access contents of the page/.test(String(error)))
        throw error
      await new Promise(resolve => setTimeout(resolve, 100))
    }
  }
}

/** The switch "Enable always-on site access". Only in the click on it: the browser asks. Gives whether it is on now. */
export async function setEverywhere(isOn: boolean): Promise<boolean> {
  // The permission event can arrive before the click finishes. Serialize both writes with the event's read.
  if (isOn) {
    return askEverywhere(() => alone(async () => {
      try {
        await chrome.storage.local.set({ [SAVE]: await wouldSaveLogins() })
        await rememberEverywhere()
        await reconcile()
      }
      catch (error) {
        // All that was done before it failed. Each step alone: another one can fail too.
        for (const undo of [forgetEverywhere, reconcile, leaveEverywhere])
          await undo().catch(() => {})
        throw error
      }
      return canWorkEverywhere()
    }))
  }
  return alone(async () => {
    try {
      await forgetEverywhere()
      await reconcile()
    }
    finally {
      await leaveEverywhere()
    }
    return false
  })
}

/** The browser forgets them with an update of y3p, and the user can take the permission back in its settings. */
export async function updateScripts(): Promise<void> {
  await alone(reconcile)
}

async function reconcile(): Promise<void> {
  if (await canWorkEverywhere()) {
    // Otherwise a page would get both.
    await unregister(`${CLICK}-`)
    await register(EVERY, EVERYWHERE, true)
    await change(QUICK, await quickEnabled())
    await change(SAVE, await savesLogins())
  }
  else {
    // Turned off, or without the permission: then the switch must not look as if it was on.
    await forgetEverywhere()
    for (const waiting of await allCalls()) {
      if (waiting.asker.topOrigin || waiting.related)
        await leaveFrame(waiting)
    }
    await change(QUICK, false)
    await change(SAVE, false)
    await unregister(`${EVERY}-`)
  }
}

export async function quickEnabled(): Promise<boolean> {
  return (await chrome.storage.local.get(QUICK))[QUICK] !== false
}
/**
 * The switch "Offer to save logins". Turning on the access to all websites turns it on, if the user has not chosen
 * before: only then did the switch stand beside that.
 */
export async function savesLogins(): Promise<boolean> {
  return (await chrome.storage.local.get(SAVE))[SAVE] === true
}
/** What the switch shows: before the access is there, what would come with it */
export async function wouldSaveLogins(): Promise<boolean> {
  return (await chrome.storage.local.get<Record<string, boolean>>(SAVE))[SAVE] ?? !await isEverywhere()
}

const isOn = { [QUICK]: quickEnabled, [SAVE]: savesLogins }
/** What ends each of them in the pages where it runs */
const ends = { [QUICK]: 'stopQuickField', [SAVE]: 'stopSaveLogin' }

function set(name: keyof typeof isOn, enabled: boolean): Promise<void> {
  return alone(async () => {
    const everywhere = await canWorkEverywhere()
    const { [name]: before } = await chrome.storage.local.get<Record<string, boolean>>(name)
    await chrome.storage.local.set({ [name]: enabled })
    try {
      await change(name, enabled && everywhere, !enabled)
    }
    catch (error) {
      await (before === undefined
        ? chrome.storage.local.remove(name)
        : chrome.storage.local.set({ [name]: before }))
      await change(name, await isOn[name]() && everywhere)
      throw error
    }
  })
}
export const setQuick = (enabled: boolean): Promise<void> => set(QUICK, enabled)
export const setSavesLogins = (enabled: boolean): Promise<void> => set(SAVE, enabled)

/** `stopManual`: also where a click has started it */
async function change(name: keyof typeof isOn, enabled: boolean, stopManual = false) {
  const installed = (await registered(name)).includes(name)
  if (installed === enabled && !stopManual)
    return
  if (enabled) {
    await chrome.scripting.registerContentScripts([
      {
        id: name,
        js: [`${name}.js`],
        matches: EVERYWHERE,
        // Before the page is complete: then the background worker may have a login for it.
        runAt: 'document_end',
        persistAcrossSessions: true,
      },
    ])
  }
  else {
    await unregister(name)
  }
  // Registration only affects future documents.
  const tabs = await chrome.tabs.query({})
  await Promise.all(tabs.map(async ({ id, url }) => {
    if (id === undefined)
      return
    if (!enabled) {
      await chrome.tabs.sendMessage(id, ends[name], { frameId: 0 }).catch(() => {})
    }
    else if (url && /^(?:https:\/\/|http:\/\/localhost[:/])/.test(url)) {
      await chrome.scripting.executeScript({
        target: { tabId: id },
        files: [`${name}.js`],
      }).catch(() => {})
    }
  }))
}
