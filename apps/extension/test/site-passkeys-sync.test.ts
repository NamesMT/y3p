import type { Browser, Page } from '@local/browser-tests'
import type { Lab } from '@local/passkey-lab'
import type { OwnServer } from '@local/sync-lab/services'
import { ANY_SITE, launch } from '@local/browser-tests'
import { startLab } from '@local/passkey-lab'
import { startServer } from '@local/sync-lab/services'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { closePopup, give, openPopup, shows } from './daily-help'
import { calm, choose, passkeyWindow } from './site-passkeys'
import { create, openApp, PASSWORD, views } from './vault-help'

let server: OwnServer
let shop: Lab
let first: Browser
let second: Browser

function device() {
  return launch({
    extension: 'test',
    chrome: 'current',
    hosts: ['http://127.0.0.1/*'],
    args: ANY_SITE,
  })
}

beforeAll(async () => {
  server = await startServer()
  shop = await startLab()
  first = await device()
  second = await device()
}, 600_000)
afterAll(() => Promise.all([
  first?.close(),
  second?.close(),
  shop?.close(),
  server?.stop(),
]))

/** Both have the same empty vault before the website asks for a passkey. */
async function pair(laptop: Page, desktop: Page): Promise<void> {
  await create(laptop, 'Home')
  const pairing = await laptop.eval(async (address, invite, password) => {
    const typed = () => ({
      password: modules.toUtf8(password),
    })
    await vaults.connect(1, { type: 'server', address, invite }, 'first', typed())
    return vaults.pairing(1, typed())
  }, server.address, await server.invite(), PASSWORD)
  if (pairing.type !== 'code')
    throw new Error(pairing.type)
  expect(await desktop.eval(async (code, password, master) => {
    const joining = await vaults.prepareJoin({
      type: 'pairing',
      code: modules.toUtf8(code),
      password: modules.toUtf8(password),
    })
    return joining.join({
      password: modules.toUtf8(master),
    }, 'Desktop')
  }, pairing.code, pairing.password, PASSWORD)).toMatchObject({ type: 'joined', number: 1 })
}

/** Open y3p on the website and wait until it can take the request. */
async function visit(browser: Browser): Promise<Page> {
  const page = await browser.page(shop.url('/button'))
  const get = () => page.eval(() => navigator.credentials.get.toString())
  const native = await get()
  const popup = await openPopup(browser, page)
  await expect.poll(get, { timeout: 10_000 }).not.toBe(native)
  await closePopup(popup)
  return page
}

it('signs in on another device, also after the passkey gets the extra lock', async () => {
  const laptop = await openApp(first)
  const desktop = await openApp(second)
  await pair(laptop, desktop)

  const registration = await visit(first)
  await registration.click('#register')
  const createWindow = await passkeyWindow(first)
  await shows(createWindow, 'Create a passkey')
  await choose(createWindow, 'Create passkey')
  await shows(registration, 'Verified: alex', 'output')
  await createWindow.closed()
  expect(shop.answers[0]).toMatchObject({ kind: 'registration', verified: true, backedUp: false })
  const { credentialId } = shop.answers[0]!
  const entry = () => desktop.eval(() => vaults.entries(1).value[0])
  await expect.poll(entry, { timeout: 15_000 }).toMatchObject({
    sitePasskey: { credentialId },
    locked: false,
  })

  const login = await visit(second)
  await login.click('#sign-in')
  const signIn = await passkeyWindow(second)
  await shows(signIn, 'Sign in with a passkey')
  await choose(signIn, 'Sign in')
  await signIn.closed()
  const signed = {
    kind: 'authentication',
    verified: true,
    credentialId,
    userName: 'alex',
  }
  await expect.poll(() => shop.answers[1], { timeout: 10_000 }).toMatchObject({ ...signed, userVerified: false, backedUp: false })

  // Only visible pages sync. The laptop locks the entry and the desktop saves its kit.
  await laptop.send('Page.bringToFront')
  await desktop.send('Page.bringToFront')
  await laptop.eval(async (password) => {
    const { id } = vaults.entries(1).value[0]!
    await vaults.openEntry(1, id, {
      password: modules.toUtf8(password),
    })
    await vaults.run(1, 'lockEntry', id)
    await vaults.closeEntry(1, id)
  }, PASSWORD)
  await expect.poll(entry, { timeout: 15_000 }).toMatchObject({ locked: true })
  await desktop.eval(async (password) => {
    const { kit } = await vaults.run(1, 'newKit', {
      password: modules.toUtf8(password),
    }, 'normal')
    await vaults.run(1, 'confirmKit', kit.id)
  }, PASSWORD)
  await expect.poll(async () => (await views(desktop))[0]!.backup, { timeout: 15_000 }).toMatchObject({ state: 'synced' })

  await login.send('Page.bringToFront')
  await login.click('#sign-in')
  const locked = await passkeyWindow(second)
  await shows(locked, 'Extra lock')
  await choose(locked, 'Sign in')
  await shows(locked, shop.rpId, '[role=dialog]')
  await calm()
  expect(shop.answers).toHaveLength(2)
  await give(locked)
  await locked.closed()
  await expect.poll(() => shop.answers[2], { timeout: 10_000 }).toMatchObject({ ...signed, userVerified: true, backedUp: true })
})
