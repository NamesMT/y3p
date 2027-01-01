import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { add, changeSettings, closePages, codeOf, create, isLockedIn, isOpenIn, lock, names, openApp, PASSWORD, problems, putDraft, reached, ready, rename, saveForm, stopAt, unlock, unlockFor, views } from './vault-help'

// Opening vaults although a frozen page keeps one, wrong passwords, and the settings.

describe('one browser', () => {
  let browser: Browser
  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: 'current' })
  })
  afterEach(closePages)
  afterAll(() => browser?.close())

  const settings = (page: Page, number: number) => page.eval(number => vaults.settings(number).value, number)

  describe('a frozen page that is saving', () => {
    it('does not keep another one from its codes', async () => {
      const page = await openApp(browser, { stops: true })
      const number = await create(page, 'Home')
      const id = await add(page, number, 'first')
      await putDraft(page, number, 'second')
      const worker = await stopAt(page, 'after the transaction')
      void saveForm(page, number, 'second').catch(() => {})
      await reached(worker, 'after the transaction')
      // In front, or it would not be hidden.
      const other = await openApp(browser, { waits: false })
      await browser.freeze(page)
      await ready(other)
      expect(await problems(other)).toEqual([])
      expect(await names(other, number)).toEqual(['first', 'second'])
      expect(await other.eval((number, id) => vaults.run(number, 'code', id), number, id)).toMatchObject({
        code: expect.any(String),
      })
      expect(await codeOf(rename(other, number, 'No'))).toBe('Busy')

      // Locking ends its worker, which frees the vault. The next save writes the second copy.
      await lock(other, number)
      await isLockedIn(page, number)
      await unlock(other, number)
      await rename(other, number, 'New name')
      expect(await problems(other)).toEqual([])
      expect(await names(await openApp(browser), number)).toEqual(['first', 'second'])
    })
  })

  describe('wrong passwords', () => {
    it('are counted before they are checked, so that closing the popup does not help', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      await lock(page, number)
      for (let tries = 1; tries <= 6; tries++) {
        const popup = await openApp(browser)
        const wait = await popup.eval(number => vaults.waitFor(number), number)
        expect(wait > 0).toBe(tries === 6)
        if (wait) {
          expect(wait).toBeLessThanOrEqual(2000)
          expect(await unlock(popup, number)).toEqual({
            type: 'wait',
            wait: expect.any(Number),
          })
          await expect.poll(() => popup.eval(number => vaults.waitFor(number), number), { timeout: 3000 }).toBe(0)
        }
        // Closed while it checks, which never ends here
        await popup.eval((number) => {
          Worker.prototype.postMessage = () => {}
          void vaults.unlock(number, {
            password: modules.toUtf8('another password'),
          }, 30)
        }, number)
        await expect.poll(() => page.eval(async (name) => {
          const { [name]: tries } = await chrome.storage.local.get<Record<string, number>>(name)
          return tries
        }, `tries-${number}`), { interval: 5 }).toBe(tries)
        await popup.close()
      }
      // From when this page was opened
      await expect.poll(() => page.eval(number => vaults.waitFor(number), number), { timeout: 5000 }).toBe(0)
      expect(await unlock(page, number, 'another password')).toEqual({ type: 'wrong', tries: 7, wait: 8000 })
      expect(await unlock(page, number)).toEqual({
        type: 'wait',
        wait: expect.any(Number),
      })
      expect(await page.eval(number => vaults.waitFor(number), number)).toBeGreaterThan(5000)
      await expect.poll(() => page.eval(number => vaults.waitFor(number), number), { timeout: 10_000 }).toBe(0)
      expect(await unlock(page, number)).toEqual({ type: 'open' })
      await lock(page, number)
      expect(await unlock(page, number, 'another password')).toEqual({ type: 'wrong', tries: 1, wait: 0 })
    })

    it('are counted for an open vault too, when it asks again', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      const check = (password: string) => page.eval((number, password) => vaults.checkPassword(number, modules.toUtf8(password)), number, password)
      for (const wait of [0, 0, 0, 0, 2000])
        expect(await check('another password')).toEqual({ type: 'wrong', wait })
      expect(await check(PASSWORD)).toEqual({
        type: 'wait',
        wait: expect.any(Number),
      })
      await expect.poll(() => page.eval(number => vaults.waitFor(number), number), { timeout: 5000 }).toBe(0)
      expect(await check(PASSWORD)).toEqual({ type: 'right' })
      expect(await check('no')).toEqual({ type: 'wrong', wait: 0 })
      expect((await views(page)).find(view => view.number === number)).toMatchObject({ open: true })
    })

    it('does not count a password that nobody could check', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Home')
      await lock(page, number)
      expect(await codeOf(page.eval(number => vaults.unlock(number, {
        kit: modules.toUtf8('not a kit'),
      }, 30), number))).not.toBeInstanceOf(Object)
      expect(await unlock(page, number, 'another password')).toMatchObject({ type: 'wrong', tries: 1 })
    })
  })

  it('says so if only the key could not be kept: the vault is open in this page alone', async () => {
    const page = await openApp(browser)
    const other = await openApp(browser)
    const number = await create(page, 'Home')
    await lock(page, number)
    await page.eval(() => {
      const { storage: { session } } = chrome
      session.set = () => Promise.reject(new Error('No space'))
    })
    expect(await codeOf(unlock(page, number))).toBe('OnlyHere')
    expect(await isOpenIn(page, number)).toBe(true)
    expect(await isOpenIn(other, number)).toBe(false)
    await lock(other, number)
    await isLockedIn(page, number)
  })

  describe('settings', () => {
    it('can be changed only while the vault is open', async () => {
      const page = await openApp(browser)
      const other = await openApp(browser)
      const number = await create(page, 'Home')
      expect(await settings(page, number)).toEqual({ lockAfter: 30, lockWithComputer: true, showName: false })
      await changeSettings(page, number, { lockAfter: 240, lockWithComputer: false })
      const changed = { lockAfter: 240, lockWithComputer: false, showName: false }
      expect(await settings(page, number)).toEqual(changed)
      await expect.poll(() => settings(other, number)).toEqual(changed)
      await lock(page, number)
      expect(await codeOf(changeSettings(page, number, { lockWithComputer: true }))).toBe('NotOpen')
      expect(await settings(await openApp(browser), number)).toEqual(changed)
      // Who can open it has chosen this on the lock screen.
      await unlockFor(page, number, 'everyTime')
      expect(await settings(page, number)).toEqual({ ...changed, lockAfter: 'everyTime' })
    })

    it('keeps the name of a locked vault only if the user wants it', async () => {
      const page = await openApp(browser)
      const number = await create(page, 'Invented name')
      const stored = () => page.eval(async () => JSON.stringify(await chrome.storage.local.get(null)))
      const nameIn = async (page: Page) => (await views(page)).at(-1)!.name
      expect(await stored()).not.toContain('Invented name')
      await changeSettings(page, number, { showName: true })
      await lock(page, number)
      expect(await nameIn(page)).toBe('Invented name')
      expect(await nameIn(await openApp(browser))).toBe('Invented name')
      await unlock(page, number)
      await rename(page, number, 'Another name')
      await lock(page, number)
      await expect.poll(() => nameIn(page)).toBe('Another name')
      expect(await stored()).not.toContain('Invented name')
      await unlock(page, number)
      await changeSettings(page, number, { showName: false })
      expect(await stored()).not.toContain('Another name')
      await rename(page, number, 'Third name')
      await lock(page, number)
      expect(await nameIn(page)).toBeNull()
      expect(await stored()).not.toContain('Third name')
    })

    it('of the device that can weaken something need an open vault', async () => {
      const page = await openApp(browser)
      const read = () => page.eval(() => modules.deviceSettings.getValue())
      const changeDevice = (changes: object) => page.eval(changes => vaults.changeDeviceSettings(changes), changes)
      const { clearAfter, showCodes } = await read()
      expect([clearAfter, showCodes]).toEqual([30, false])
      expect(await codeOf(changeDevice({ showCodes: true }))).toBe('NotOpen')
      expect(await codeOf(changeDevice({ buttonDelay: 0 }))).toBe('NotOpen')
      expect(await codeOf(changeDevice({ hideAfter: 120 }))).toBe('NotOpen')
      expect(await codeOf(changeDevice({ passwordReminder: null }))).toBe('NotOpen')
      await changeDevice({ rememberWebsites: false })
      await create(page, 'Home')
      await changeDevice({ clearAfter: 60 })
      expect(await read()).toEqual({
        showCodes: false,
        rememberWebsites: false,
        fillFromMenu: false,
        clearAfter: 60,
        buttonDelay: 500,
        hideAfter: 30,
        passwordReminder: 7,
      })
      await changeDevice({ clearAfter: 30, rememberWebsites: true })
    })

    it('are closed to web pages', async () => {
      const site = await browser.site({ '/': 'A page' })
      const page = await browser.page(site.url('/'))
      const app = await openApp(browser)
      await page.send('Page.bringToFront')
      await browser.click(page)
      const result = await app.eval(async () => {
        const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
        const [found] = await chrome.scripting.executeScript({
          target: { tabId: tab!.id! },
          func: async () => await Promise.all([chrome.storage.local, chrome.storage.session].map(area =>
            area.get(null).then(() => 'read', () => 'refused'))),
        })
        return found!.result
      })
      expect(result).toEqual(['refused', 'refused'])
      await page.close()
    })
  })

  it('leaves no key, name or password behind', async () => {
    const page = await openApp(browser)
    await page.eval(() => {
      globalThis.logged = []
      const { console: said } = globalThis as unknown as { console: Record<string, (...args: unknown[]) => void> }
      for (const [name, say] of Object.entries(said)) {
        said[name] = (...args) => {
          logged.push(args.map(String).join(' '))
          say(...args)
        }
      }
    })
    const number = await create(page, 'Invented vault')
    await add(page, number, 'Invented entry')
    const key = await page.eval(async (name) => {
      const { [name]: value } = await chrome.storage.session.get<Record<string, { key: ArrayBuffer }>>(name)
      return Array.from(new Uint8Array(value!.key))
    }, `open-${number}`)
    await lock(page, number)
    const left = await page.eval(async () => JSON.stringify([
      await chrome.storage.local.get(null),
      await chrome.storage.session.get(null),
      document.documentElement.outerHTML,
      location.href,
      document.title,
      logged,
      vaults.views.value,
    ]))
    for (const secret of [
      'Invented vault',
      'Invented entry',
      PASSWORD,
      key.join(','),
      ...['toHex', 'toBase64'].map(way => (Uint8Array.from(key) as any)[way]() as string),
    ])
      expect(left).not.toContain(secret)
  })
})

declare global {
  // eslint-disable-next-line vars-on-top
  var logged: string[]
}
