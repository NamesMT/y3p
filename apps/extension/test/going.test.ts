import type { Browser, Page } from '@local/browser-tests'
import type { OwnServer } from '@local/sync-lab/services'
import { launch } from '@local/browser-tests'
import { startServer } from '@local/sync-lab/services'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { goToSettings, hasTitle, press, shows } from './daily-help'
import { add, create, names, openApp, PASSWORD } from './vault-help'

// Another device removes many entries, and the user has several pages open that sync the vault.

let server: OwnServer
let first: Browser
let second: Browser
/** Of the tests */
let app: Page
let desktop: Page

beforeAll(async () => {
  server = await startServer();
  [first, second] = await Promise.all([1, 2].map(() => launch({
    extension: 'test',
    chrome: 'current',
    hosts: ['http://127.0.0.1/*'],
  }))) as [Browser, Browser]
  app = await openApp(first)
  await create(app, 'Home')
  for (let i = 0; i < 39; i++)
    await add(app, 1, `Entry ${i}`)
  const made = await app.eval(async (address, invite, password) => {
    const typed = () => ({
      password: modules.toUtf8(password),
    })
    await vaults.connect(1, { type: 'server', address, invite }, 'first', typed())
    return await vaults.pairing(1, typed())
  }, server.address, await server.invite(), PASSWORD)
  if (made.type !== 'code')
    throw new Error(made.type)
  desktop = await openApp(second)
  await desktop.eval(async (code, password, master) => {
    const joining = await vaults.prepareJoin({
      type: 'pairing',
      code: modules.toUtf8(code),
      password: modules.toUtf8(password),
    })
    await joining.join({
      password: modules.toUtf8(master),
    }, 'Desktop')
  }, made.code, made.password, PASSWORD)
}, 600_000)
afterAll(() => Promise.all([
  first?.close(),
  second?.close(),
  server?.stop(),
]))

const stateOf = (page: Page) => page.eval(() => vaults.sync(1).value?.state)
const PAUSED = { type: 'paused', why: 'ask' }

/** Only the tab in front syncs. */
const toFront = () => app.send('Page.bringToFront')

/** The desktop puts these into its trash, and this device hears of it. */
async function trash(count: number): Promise<void> {
  await desktop.eval((count) => {
    const ids = vaults.entries(1).value.filter(({ inTrashSince }) => inTrashSince === null).slice(0, count).map(({ id }) => id)
    return vaults.run(1, 'trash', ids)
  }, count)
  await expect.poll(() => stateOf(app), { timeout: 15_000 }).toEqual(PAUSED)
}
async function lookAtThem(): Promise<Page> {
  const page = await first.page('vault.html#1')
  await goToSettings(page, 'Sync')
  await press(page, 'Look at them')
  return page
}
async function review(title: string): Promise<Page> {
  const page = await lookAtThem()
  await hasTitle(page, title)
  return page
}

it('removes nothing in another page before the user has answered', async () => {
  await trash(10)
  const asking = await review('Remove 10 entries')
  await toFront()
  // Now ten are exactly a quarter, so nobody would have to ask.
  await add(app, 1, 'One more')
  expect(await app.eval(() => vaults.syncNow(1))).toEqual({ type: 'ask', entries: [], tooLarge: false })
  expect(await names(app, 1)).toHaveLength(40)
  expect(await stateOf(app)).toEqual(PAUSED)

  // The user has lost sight of that page. A new question would find that there is nothing to ask.
  const other = await lookAtThem()
  await shows(other, 'Another page of y3p asks about these entries already', 'body')
  expect(await names(app, 1)).toHaveLength(40)
  await other.close()
  await asking.send('Page.bringToFront')
  await press(asking, 'Keep all')
  await shows(asking, 'Synced')
  await toFront()
  await expect.poll(() => stateOf(app), { timeout: 15_000 }).toEqual({ type: 'synced' })
  expect(await names(app, 1)).toHaveLength(40)
  await expect.poll(() => names(desktop, 1), { timeout: 15_000 }).toHaveLength(40)
  await asking.close()
})

it('goes on once the page that asks is closed', async () => {
  await trash(11)
  const page = await review('Remove 11 entries')
  await toFront()
  for (let i = 0; i < 4; i++)
    await add(app, 1, `Another ${i}`)
  expect(await app.eval(() => vaults.syncNow(1))).toMatchObject({ type: 'ask' })
  await page.close()
  // Eleven of 44 are not many.
  await expect.poll(() => names(app, 1), { timeout: 15_000 }).toHaveLength(33)
  await expect.poll(() => stateOf(app), { timeout: 15_000 }).toEqual({ type: 'synced' })
})
