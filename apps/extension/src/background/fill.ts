import type { Row } from '@local/app/store/second'
import type { Vault } from '@y3p/core'
import type { Fields, Values } from '../fill/page'
import type { ForPopup } from '../fill/problem'
import { hasSlept } from '@local/app/session/locking'
import { compareSaves } from '@local/app/store/compare'
import { openDatabase, readRow } from '@local/app/store/database'
import { newestOf, readFiles } from '@local/app/store/second'
import { readMark } from '@local/app/vault/marks'
import { shows, viewOf } from '@local/app/vault/operations'
import { wipe } from '@local/app/vault/protocol'
import { unlock } from '@local/app/vault/unlock'
import { loadCore } from '@y3p/core'
import { fillable, valuesOf } from '../fill/entry'
import { keepProblem, problemOf, takeProblem } from '../fill/problem'
import { fill } from '../fill/start'
import { openFullPage } from '../open'
import { canWorkEverywhere } from '../permissions'
import { armTab, quickEnabled } from '../site-passkeys/arming'
import { readKeys, readPlace } from './read'

// The shortcut and the right-click item. The shortcut fills by itself if it is clear what to fill, and otherwise opens
// the popup for the user to choose. The item always opens it. The background worker only reads the vaults, without their locks, and never saves.

/** The command in the manifest, and the item in the menu. */
const ID = 'fill'

/** The setting for the right-click item. */
interface MenuSetting {
  isWanted: () => Promise<boolean>
  /** Has to listen at once: a change starts the background worker. */
  onChange: (changed: () => void) => void
}

/** Listens at once, as Chrome demands of a background worker that it starts for an event. */
export function startFilling(setting: MenuSetting): void {
  chrome.runtime.onMessage.addListener((message, sender, reply) => {
    if (sender.id !== chrome.runtime.id || sender.frameId !== 0)
      return
    if (message === 'resumeQuickField') {
      void Promise.all([
        quickEnabled(),
        canWorkEverywhere(),
      ]).then(([enabled, automatic]) => reply(enabled && automatic), () => reply(false))
      return true
    }
    const kind = message?.quickField
    if (kind !== 'password' && kind !== 'code')
      return
    if (typeof message.token !== 'string' || !/^[0-9a-f-]{36}$/.test(message.token))
      return
    void fromField(sender, kind, message.token, message.generateOnly === true).catch(() => {})
  })
  const update = () => updateMenu(setting)
  chrome.commands.onCommand.addListener((command, tab) => {
    if (command === ID)
      void start(tab)
  })
  listenToMenu()
  chrome.permissions.onAdded.addListener(() => {
    listenToMenu()
    update()
  })
  chrome.runtime.onInstalled.addListener(update)
  chrome.runtime.onStartup.addListener(update)
  setting.onChange(update)
}

// A page can move the button under a click. Only the user's choice in the extension can release a secret.
async function fromField({ tab, url }: chrome.runtime.MessageSender, kind: 'password' | 'code', token: string, generateOnly: boolean) {
  if (!url || tab?.id === undefined || !await quickEnabled())
    return
  const active = await chrome.tabs.get(tab.id)
  if (!active.active || active.url !== url || !(await chrome.windows.get(active.windowId)).focused)
    return
  await openPopup(active.windowId, {
    kind,
    picks: !generateOnly,
    problem: null,
    quick: { tab: tab.id, origin: new URL(url).origin, token },
  })
}

// The right-click item.

/** Chrome has this only with the permission, which the user gives with the setting. */
const menus = (): typeof chrome.contextMenus | undefined => chrome.contextMenus

function onClicked({ menuItemId }: chrome.contextMenus.OnClickData, tab?: chrome.tabs.Tab): void {
  if (menuItemId === ID)
    void start(tab, true)
}

/** Again after the permission came. The same listener counts once. */
function listenToMenu(): void {
  menus()?.onClicked.addListener(onClicked)
}

let updating = Promise.resolve()

/** One after the other: otherwise two could make the item at once, or an old answer could win. */
function updateMenu({ isWanted }: MenuSetting): void {
  updating = updating.then(async () => {
    const hasItem = await isWanted()
    await menus()?.removeAll()
    if (hasItem) {
      menus()?.create({
        id: ID,
        title: chrome.i18n.getMessage('fill'),
        contexts: ['editable'],
      })
    }
  // The permission was taken away, and the item with it.
  }).catch(() => {})
}

// Filling.

let isRunning = false

/** `picks`: the user chooses in the popup, also if only one entry fits. */
async function start(tab?: chrome.tabs.Tab, picks = false): Promise<void> {
  // The keys can be held down.
  if (isRunning || tab?.id === undefined)
    return
  isRunning = true
  // The same click lets the page use a passkey: see `site-passkeys/arming.ts`.
  void armTab(tab).catch(() => {})
  let kind: ForPopup['kind'] = null
  try {
    const result = await fill(tab.id, (origin, fields) => {
      kind = kindOf(fields)
      return picks
        ? null
        : choose(origin, fields)
    })
    if (result.state !== 'filled') {
      const problem = problemOf(result)
      await openPopup(tab.windowId, {
        problem,
        kind,
        picks: !problem,
      })
    }
  }
  catch {
    // The vaults cannot be read now, and the popup finds out why. Or the entry has nothing for this page, or the extra
    // lock: then the popup asks for what opens it.
    await openPopup(tab.windowId, { problem: null, kind, picks: picks || kind !== null })
  }
  finally {
    isRunning = false
  }
}

/** With what it has to say, or as it is. */
export async function openPopup(windowId: number, given: ForPopup): Promise<void> {
  if (given.problem || given.kind || given.picks)
    await keepProblem(given)
  try {
    await chrome.action.openPopup({ windowId })
  }
  catch {
    await takeProblem()
    const [popup] = await chrome.runtime.getContexts({
      contextTypes: [chrome.runtime.ContextType.POPUP],
    })
    // A window without a toolbar, such as that of an installed website: there the user can only copy.
    if (!popup)
      await openFullPage()
  }
}

/** An open vault. */
export interface Opened {
  vault: Vault
  row: Row
}

/** `null` if the page asks for both. */
function kindOf({ login, code }: Fields): 'password' | 'code' | null {
  if (login && code)
    return null
  return login
    ? 'password'
    : 'code'
}

/** The values of the only entry that fits the page. */
async function choose(origin: string, fields: Fields): Promise<Values | null> {
  const kind = kindOf(fields)
  if (!kind)
    return null
  const opened: Opened[] = []
  try {
    if (!await openAll(opened))
      return null
    const found = (await Promise.all(opened.map(async ({ vault, row }) => {
      const entries = viewOf(vault, row).entries.filter(entry => entry.kind === kind)
      return (await fillable(entries, origin)).map(entry => ({ number: row.number, vault, entry }))
    }))).flat()
    const [only] = found
    if (!only || found.length > 1)
      return null
    const { number, vault, entry } = only
    const values = await valuesOf(entry, fields, {
      code: () => shows.code(vault, entry.id),
      password: () => shows.secret(vault, entry.id, 'password'),
    })
    // The user may have locked it meanwhile.
    return await isStillOpen(number)
      ? values
      : null
  }
  finally {
    opened.forEach(({ vault }) => vault.lock())
  }
}

async function isStillOpen(number: number): Promise<boolean> {
  const keys = await readKeys()
  wipe([
    ...keys.values(),
  ])
  return keys.has(number)
}

/**
 * Opens the vaults whose keys are there for every part of the extension. `false` if one of them is not as it
 * was saved last: the user has to look at that first. Or if they should be locked by now.
 */
export async function openAll(opened: Opened[]): Promise<boolean> {
  // The popup then locks them.
  if (await hasSlept())
    return false
  const keys = await readKeys()
  if (!keys.size)
    return true
  let db: IDBDatabase | undefined
  try {
    const place = await readPlace()
    // The popup has the second copies.
    if (!place)
      return false
    const core = await loadCore()
    db = await openDatabase(place)
    for (const [number, key] of keys) {
      const row = await readLast(db, number)
      if (!row)
        return false
      if (row.removedAt !== null)
        continue
      opened.push({
        vault: unlock(core, row, { type: 'sessionKey', key }),
        row,
      })
    }
    return true
  }
  finally {
    db?.close()
    wipe([
      ...keys.values(),
    ])
  }
}

/** Whether a locked vault can be unlocked, as far as anybody knows. */
export async function canUnlock(number: number): Promise<boolean> {
  const place = await readPlace()
  if (!place)
    return false
  const db = await openDatabase(place)
  try {
    const row = await readLast(db, number)
    return !!row && row.removedAt === null
  }
  finally {
    db.close()
  }
}

/** What is saved, if nothing newer is known. */
async function readLast(db: IDBDatabase, number: number): Promise<Row | null> {
  // In this order: see `compareSaves`.
  const mark = await readMark(number)
  const copy = newestOf(await readFiles(number))?.row ?? null
  const { row } = await readRow(db, number)
  const verdict = compareSaves(row, copy, mark)
  return verdict === 'fine' || verdict === 'copyBehind'
    ? row
    : null
}
