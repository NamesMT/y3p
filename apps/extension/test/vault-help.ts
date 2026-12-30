import type { VaultProblem, Vaults } from '@local/app/vault/client'
import type { Browser, Context, Page } from '@local/browser-tests'
import type { LockAfter, VaultSettings, VaultView } from '@local/ui'
import { expect, vi } from 'vitest'

// For the tests of the vault worker. They use it as a page of the app does, through `openVaults`. All names,
// passwords and secrets are invented.

declare global {
  // eslint-disable-next-line vars-on-top
  var vaults: Vaults
}

export const PASSWORD = 'invented words for a test'

const opened: Page[] = []

/** So that no page of an earlier test hears of the saves of the next one, or opens its vaults. */
export async function closePages(): Promise<void> {
  for (const page of opened.splice(0)) {
    if (await page.isOpen()) {
      await page.eval(() => chrome.storage.session.clear())
      await page.close()
    }
  }
}

interface AppOptions {
  /** Its vault workers can be stopped at each step, see `stopAt`. */
  stops?: boolean
  /** Whether to wait until it knows its vaults. */
  waits?: boolean
  /** It hears nothing on the channel of the pages. */
  isDeaf?: boolean
  /** It does not hear when something changes in `chrome.storage`. */
  isBlind?: boolean
  /** By how many milliseconds its clock is ahead. */
  ahead?: number
}

/** A page of the app. */
export async function openApp(browser: Browser, options: AppOptions = {}): Promise<Page> {
  return await startApp(await browser.page('test.html'), options)
}

/** The same in the popup. */
export async function openPopup(browser: Browser): Promise<Page> {
  const page = await browser.page('test.html')
  opened.push(page)
  await page.eval(() => chrome.action.setPopup({ popup: 'test.html' }))
  await browser.click(page)
  return await startApp(await browser.popup('test.html'))
}

async function startApp(page: Page, { waits = true, ahead = 0, ...options }: AppOptions = {}): Promise<Page> {
  opened.push(page)
  await vi.waitFor(async () => expect(await page.eval(() => 'modules' in globalThis)).toBe(true), 10_000)
  if (ahead)
    await moveClock(page, ahead)
  await page.eval(({ stops, isDeaf, isBlind }) => {
    if (stops)
      modules.stoppable()
    if (isDeaf)
      globalThis.BroadcastChannel = class { postMessage() {} } as unknown as typeof BroadcastChannel
    if (isBlind) {
      chrome.storage.session.onChanged.addListener = () => {}
      chrome.storage.local.onChanged.addListener = () => {}
    }
    globalThis.vaults = modules.openVaults()
  }, options)
  if (waits)
    await ready(page)
  return page
}

export async function ready(page: Page): Promise<void> {
  await vi.waitFor(async () => expect(await page.eval(() => vaults.isReady.value)).toBe(true), 15_000)
}

/** Gives the code of an error. */
export async function codeOf<T>(run: Promise<T>): Promise<T | string> {
  try {
    return await run
  }
  catch (error) {
    return /VaultError: (\w+)/.exec(String(error))?.[1] ?? String(error)
  }
}

export function create(page: Page, name: string): Promise<number> {
  return page.eval((name, password) => vaults.create({
    name,
    device: 'Laptop',
    password: modules.toUtf8(password),
  }), name, PASSWORD)
}

export function unlock(page: Page, number: number, password = PASSWORD) {
  return page.eval((number, password) => vaults.unlock(number, {
    password: modules.toUtf8(password),
  }, 30), number, password)
}

/** A worker of the tests in this page, with the store open. */
export async function testWorker(page: Page): Promise<Context> {
  if (!page.workers('tests').length)
    await page.eval(() => void modules.startTestWorker())
  const worker = await page.worker('tests')
  await vi.waitFor(async () => expect(await worker.eval(() => 'workerModules' in globalThis)).toBe(true), 10_000)
  expect(await worker.eval(() => workerModules.store.open())).toBe('open')
  return worker
}

/** What the store has for a form. It is not sealed: nothing here reads it. */
export async function putDraft(page: Page, number: number, draft: string): Promise<void> {
  const worker = await testWorker(page)
  expect(await worker.eval((draft, number) => workerModules.store.putDraft(draft, number), draft, number)).toBe('put')
}

/** 20 bytes in base32 */
export const SETUP_KEY = 'A4DQOBYHA4DQOBYHA4DQOBYHA4DQOBYH'

/** Saves the form of a new code, and gives its id. Its draft must be there. */
export async function saveForm(page: Page, number: number, name: string): Promise<string | null> {
  const answer = await page.eval((number, name, secret) => vaults.run(number, 'saveForm', {
    draft: name,
    entry: null,
    kind: 'code',
    changes: { name, secret },
    start: null,
  }), number, name, SETUP_KEY)
  if (answer && answer.type !== 'saved')
    throw new Error(answer.type)
  return answer?.id ?? null
}

/** With its draft. */
export function changePassword(page: Page, number: number, next: string, old = PASSWORD): Promise<number | null> {
  return page.eval((number, next, old) => vaults.run(number, 'changePassword', {
    password: modules.toUtf8(old),
  }, modules.toUtf8(next)), number, next, old)
}

export async function add(page: Page, number: number, name: string): Promise<string> {
  await putDraft(page, number, name)
  return (await saveForm(page, number, name))!
}

export function views(page: Page): Promise<VaultView[]> {
  return page.eval(() => vaults.views.value)
}
export function problems(page: Page): Promise<VaultProblem[]> {
  return page.eval(() => vaults.problems.value)
}
/** The names in the list of a page, sorted. */
export async function names(page: Page, number: number, { trash = false } = {}): Promise<string[]> {
  return (await page.eval((number, trash) => vaults.entries(number).value.filter(({ inTrashSince }) => (inTrashSince !== null) === trash).map(({ name }) => name), number, trash)).sort()
}

/** The steps of a save, with the numbers of `page/steps.ts`. */
export const STEPS = [
  'under the lock',
  'after comparing',
  'before the transaction',
  'in the transaction',
  'after the transaction',
  'half of a file',
  'a file written',
]

/** The worker with the open vaults. */
export const vaultWorker = (page: Page): Promise<Context> => page.worker('vault')

/** Lets the vault worker of this page stand still at a step. Without one, only the steps are written down. */
export async function stopAt(page: Page, step?: string): Promise<Context> {
  const worker = await vaultWorker(page)
  // It may have started just now.
  await expect.poll(() => worker.eval(() => 'vaultStops' in globalThis)).toBe(true)
  await worker.eval(step => vaultStops.stop(step), step)
  return worker
}
export async function reached(worker: Context, step: string): Promise<void> {
  await expect.poll(() => worker.eval(() => vaultStops.steps().at(-1)), { timeout: 10_000 }).toBe(step)
}

// Locking.

/** Unlocks, and gives until when the vault stays open. */
export async function unlockFor(page: Page, number: number, lockAfter: LockAfter): Promise<number> {
  expect(await page.eval((number, password, lockAfter) => vaults.unlock(number, {
    password: modules.toUtf8(password),
  }, lockAfter), number, PASSWORD, lockAfter)).toEqual({ type: 'open' })
  const times = await kept(page, number)
  return Math.max(...times.map(({ until }) => until))
}

/** What `chrome.storage.session` has of a vault, without the key. */
export async function kept(page: Page, number: number): Promise<{ name: string, until: number }[]> {
  return await page.eval(async number =>
    Object.entries(await chrome.storage.session.get<Record<string, { until: number }>>(null))
      .filter(([name]) => new RegExp(`^(open|own)-${number}(-|$)`).test(name))
      .map(([name, { until }]) => ({ name, until })), number)
}

/**
 * Lets the time of a vault be over in so many milliseconds, as if it had been unlocked earlier. `from` is any
 * page that may write there. Without a name, it changes the time for every page.
 */
export async function endIn(from: Page, number: number, ms: number, name = `open-${number}`): Promise<void> {
  await from.eval(async (name, ms) => {
    const { [name]: value } = await chrome.storage.session.get<Record<string, { key?: ArrayBuffer, until: number }>>(name)
    if (!value)
      throw new Error('Not open')
    await chrome.storage.session.set({
      [name]: {
        ...(value.key && {
          key: new Uint8Array(value.key),
        }),
        until: Date.now() + ms,
      },
    })
  }, name, ms)
}

export function lock(page: Page, number: number): Promise<void> {
  return page.eval(number => vaults.lock(number), number)
}
export function changeSettings(page: Page, number: number, changes: Partial<VaultSettings>): Promise<void> {
  return page.eval((number, changes) => vaults.changeSettings(number, changes), number, changes)
}
export function rename(page: Page, number: number, name: string) {
  return page.eval((number, name) => vaults.run(number, 'renameVault', name), number, name)
}

/** Within a second. */
export async function isLockedIn(page: Page, number: number): Promise<void> {
  await expect.poll(() => isOpenIn(page, number), { timeout: 1000 }).toBe(false)
}
export async function isUnlockedIn(page: Page, number: number): Promise<void> {
  await expect.poll(() => isOpenIn(page, number)).toBe(true)
}

/** Moves the clock that a page sees. */
export async function moveClock(page: Page, ms: number): Promise<void> {
  await page.eval((ms) => {
    const { now } = Date
    Date.now = () => now() + ms
  }, ms)
}

export async function isOpenIn(page: Page, number: number): Promise<boolean> {
  return (await views(page)).some(view => view.number === number && view.open)
}

/** Ends the background worker, as Chrome does after 30 seconds. An event starts it again. */
export async function stopBackground(browser: Browser): Promise<void> {
  const find = async () => {
    const { targetInfos } = await browser.send('Target.getTargets')
    return targetInfos.find(({ type, url }: any) => type === 'service_worker' && url.startsWith(browser.url('')))
  }
  const worker = await find()
  if (worker)
    await browser.send('Target.closeTarget', { targetId: worker.targetId })
  await expect.poll(find).toBe(undefined)
}
