import type { Browser, Page } from '@local/browser-tests'
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { hasSmallDisks, launch } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { closePopup, fill, hasTitle, lockLast, openPopup, placeOf, prepare, press, removeFrom, shows, text, unlockWith } from './daily-help'
import { profileFolder } from './store-help'
import { add, PASSWORD } from './vault-help'

// The shipped popup and full page, used as a person does. What they cannot make yet, the build for tests has made
// before, in the same profile.

const OTHER = 'other invented words here'
const NO_VAULT = 'There is no vault on this device yet.'

async function fullPages(browser: Browser): Promise<number> {
  const { targetInfos } = await browser.send('Target.getTargets')
  return targetInfos.filter(({ type, url }: any) => type === 'page' && url.startsWith(browser.url('vault.html'))).length
}

/** What is saved outside of the database, without the times of the settings. */
const kept = (page: Page) => page.eval(() => chrome.storage.local.get(null))
const databases = (page: Page) => page.eval(async () => (await indexedDB.databases()).map(({ name }) => name))

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  /** A browser with the shipped build, for a profile that `prepare` made. */
  const start = (profile?: string, options = {}) => launch({
    extension: 'shipped',
    chrome: version,
    profile,
    ...options,
  })

  describe('from an empty profile', () => {
    let browser: Browser
    let web: Page
    let page: Page
    beforeAll(async () => {
      browser = await start()
      web = await browser.page('about:blank')
    })
    afterAll(() => browser?.close())

    /** Opens the popup, looks at it, and closes it again. */
    async function popupShows(part: string): Promise<void> {
      const popup = await openPopup(browser, page ?? web)
      await shows(popup, part)
      await closePopup(popup)
    }

    it('leads from the popup to the first run in the full page', async () => {
      const popup = await openPopup(browser, web)
      await shows(popup, NO_VAULT)
      await press(popup, 'Set up y3p')
      await popup.closed()
      page = await browser.opened('vault.html')
      await hasTitle(page, 'Welcome to y3p')
    })

    it('leads to the same page the next time, and not to a second one', async () => {
      const popup = await openPopup(browser, web)
      await press(popup, 'Set up y3p')
      await popup.closed()
      expect(await fullPages(browser)).toBe(1)
    })

    it('makes two vaults, with the popup opened and closed at every step', async () => {
      // The browser client needs a tab that it opened itself for a click on the toolbar button.
      const address = await page.eval(() => location.href)
      await page.close()
      page = await browser.page(address)

      await hasTitle(page, 'Welcome to y3p')
      await press(page, 'Compact')
      await expect.poll(() => page.eval(() => document.documentElement.dataset.look)).toBe('compact')
      const popup = await openPopup(browser, page)
      await shows(popup, NO_VAULT)
      expect(await popup.eval(() => document.documentElement.dataset.look)).toBe('compact')
      await closePopup(popup)

      await press(page, 'Create a vault')
      await hasTitle(page, 'Your first vault')
      await popupShows(NO_VAULT)
      await fill(page, 'Vault name', 'Personal')
      await fill(page, 'Master password', PASSWORD)
      await fill(page, 'Confirm password', PASSWORD)
      await press(page, 'Set up a separate passwords vault next')
      await popupShows(NO_VAULT)
      // What was typed is still there.
      await press(page, 'Create vault')
      await hasTitle(page, 'Choose a recovery kit')
      await press(page, 'Skip for now')
      await press(page, 'Skip without saving')

      await hasTitle(page, 'Your passwords vault')
      await popupShows('No codes in Personal yet')
      await fill(page, 'Master password', OTHER)
      await fill(page, 'Confirm password', OTHER)
      await press(page, 'Create vault')
      await hasTitle(page, 'Choose a recovery kit')
      await press(page, 'Skip for now')
      await press(page, 'Skip without saving')
      await shows(page, 'No codes in Passwords yet')
      expect(await placeOf(page)).toBe('#2')
      await popupShows('No codes in Passwords yet')
      await shows(page, 'Not backed up')
    })

    it('shows the vault that was used last, in the popup and in the page', async () => {
      const popup = await openPopup(browser, page)
      await shows(popup, 'No codes in Passwords yet')
      await popup.click('h1 button')
      await press(popup, '01 Personal Unlocked')
      await shows(popup, 'No codes in Personal yet')
      // Each page stays where it is.
      await shows(page, 'No codes in Passwords yet')
      await closePopup(popup)
      await popupShows('No codes in Personal yet')

      await page.eval(() => location.reload())
      await shows(page, 'No codes in Passwords yet')
      await press(page, 'Personal 01')
      await shows(page, 'No codes in Personal yet')
      expect(await placeOf(page)).toBe('#1')
    })

    it('locks in one page, and the other shows it', async () => {
      const popup = await openPopup(browser, page)
      await press(popup, 'Lock Personal')
      await hasTitle(popup, 'Unlock Vault 01')
      await hasTitle(page, 'Unlock Vault 01')
      // The other vault stays open.
      await popup.click('h1 button')
      await press(popup, '02 Passwords Unlocked')
      await shows(popup, 'No codes in Passwords yet')
      await closePopup(popup)

      await unlockWith(page, PASSWORD)
      await shows(page, 'No codes in Personal yet')
      await popupShows('No codes in Personal yet')
      await press(page, 'Lock Personal')
      await hasTitle(page, 'Unlock Vault 01')
      await popupShows('Master password')
    })

    it('loads the page again when its last vault was locked', async () => {
      await unlockWith(page, PASSWORD)
      await shows(page, 'No codes in Personal yet')
      await page.eval(() => void Object.assign(globalThis, { planted: true }))
      await press(page, 'Lock Personal')
      await hasTitle(page, 'Unlock Vault 01')
      // The other vault is still open.
      expect(await page.eval(() => 'planted' in globalThis)).toBe(true)
      await press(page, 'Passwords 02')
      await lockLast(page, 'Passwords')
      await hasTitle(page, 'Unlock Vault 02')
      await unlockWith(page, OTHER)
      await shows(page, 'No codes in Passwords yet')
      await press(page, 'Vault 01 locked')
      await hasTitle(page, 'Unlock Vault 01')
      await unlockWith(page, PASSWORD)
      await shows(page, 'No codes in Personal yet')
    })

    it('keeps what is typed for one vault when the last open one is locked elsewhere', async () => {
      await press(page, 'Passwords 02')
      await press(page, 'Lock Passwords')
      await hasTitle(page, 'Unlock Vault 02')
      await fill(page, 'Master password', OTHER)
      await page.eval(async () => {
        await chrome.storage.session.remove('open-1')
        new BroadcastChannel('y3p').postMessage({ lock: 1 })
      })
      await shows(page, 'Vault 01 locked')
      await new Promise(resolve => setTimeout(resolve, 1000))
      await page.key('Enter')
      await shows(page, 'No codes in Passwords yet')
      await press(page, 'Vault 01 locked')
      await unlockWith(page, PASSWORD)
      await shows(page, 'No codes in Personal yet')
    })

    it('unlocks long after everything was locked', async () => {
      await page.eval(async () => {
        const names = Object.keys(await chrome.storage.session.get(null)).filter(name => /^(?:open|own)-/.test(name))
        await chrome.storage.session.remove(names)
        // The last one of when a vault was open
        await chrome.storage.session.set({ beat: Date.now() - 4 * 60_000 })
      })
      await hasTitle(page, 'Unlock Vault 01')
      await unlockWith(page, PASSWORD)
      await shows(page, 'No codes in Personal yet')
      // As before
      await press(page, 'Vault 02 locked')
      await unlockWith(page, OTHER)
      await shows(page, 'No codes in Passwords yet')
      await press(page, 'Personal 01')
      await press(page, 'Lock Personal')
      await hasTitle(page, 'Unlock Vault 01')
    })

    it('drops what a password for another vault gave', async () => {
      await unlockWith(page, 'not the right one')
      await page.click('h1 button')
      await press(page, '02 Passwords Unlocked')
      await press(page, 'Lock Passwords')
      await hasTitle(page, 'Unlock Vault 02')
      await new Promise(resolve => setTimeout(resolve, 3000))
      expect(await text(page)).not.toContain('Couldn’t unlock')
    })

    it('waits after five wrong passwords in a row, also in the next popup', async () => {
      for (let i = 0; i < 5; i++) {
        await shows(page, 'Unlock')
        await unlockWith(page, `wrong ${i}`)
        await expect.poll(() => page.eval(async () => (await chrome.storage.local.get<Record<string, number>>('tries-2'))['tries-2']), { timeout: 15_000 }).toBe(i + 1)
        await expect.poll(() => page.eval(() => document.querySelector('form [type=submit]')!.textContent.trim()), { timeout: 15_000 }).not.toBe('Unlocking')
      }
      await shows(page, 'Couldn’t unlock. Check the vault and password.')
      await shows(page, 'Try again in 1 second')
      const popup = await openPopup(browser, page)
      await shows(popup, 'Try again in 2 seconds')
      await expect.poll(() => popup.eval(() => document.querySelector('form [type=submit]')?.textContent.trim()), { timeout: 5000 }).toBe('Unlock')
      await unlockWith(popup, OTHER)
      await shows(popup, 'No codes in Passwords yet')
      await shows(page, 'No codes in Passwords yet')
      await closePopup(popup)
    })

    it('says that a vault was locked while its password was checked, and that trying again works', async () => {
      await press(page, 'Lock Passwords')
      await fill(page, 'Master password', OTHER)
      await page.eval(() => {
        document.querySelector<HTMLElement>('form [type=submit]')!.click()
        new BroadcastChannel('y3p').postMessage({ lock: 2 })
        setTimeout(() => new BroadcastChannel('y3p').postMessage({ lock: 2 }), 100)
      })
      await shows(page, 'This vault was locked while y3p checked the password. Try again.')
      await unlockWith(page, OTHER)
      await shows(page, 'No codes in Passwords yet')
    })

    it('shows a vault that is open only there, and says so', async () => {
      await lockLast(page, 'Passwords')
      await page.eval(() => {
        const { storage: { session } } = chrome
        session.set = () => Promise.reject(new Error('No space'))
      })
      await unlockWith(page, OTHER)
      await shows(page, 'This vault is open only on this page.')
      await press(page, 'Vault 01 locked')
      await hasTitle(page, 'Unlock Vault 01')
      await press(page, 'Passwords 02')
      await shows(page, 'This vault is open only on this page.')
      await press(page, 'OK')
      await expect.poll(() => text(page)).not.toContain('open only on this page')
      await shows(page, 'No codes in Passwords yet')
    })
  })

  describe('with entries', () => {
    let browser: Browser
    let page: Page
    let first: string
    let second: string
    // Not `profileFolder`: that one goes after the first test.
    const profile = mkdtempSync(path.join(tmpdir(), 'y3p-daily-'))
    beforeAll(async () => {
      const ids = await prepare(profile, ['Personal', 'Work'], async page => [
        await add(page, 1, 'GitHub'),
        await add(page, 2, 'GitLab'),
        await add(page, 1, 'Google'),
      ], version)
      ;[first, second] = ids as [string, string]
      browser = await start(profile)
    })
    afterAll(async () => {
      await browser?.close()
      rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
    })

    it('ignores an entry for a missing startup vault', async () => {
      const tab = await browser.page(`vault.html#99/${first}`)
      await hasTitle(tab, 'Unlock Vault 01')
      expect(await placeOf(tab)).toBe('#1')
      await tab.close()
    })

    it('searches in the popup, and opens an entry in the full page', async () => {
      page = await browser.page('vault.html')
      await unlockWith(page, PASSWORD)
      await shows(page, 'GitHub')
      expect(await text(page)).not.toContain('GitLab')
      await shows(page, 'Codes 2')
      expect(await placeOf(page)).toBe('#1')
      await page.click('[role=row] button')
      await expect.poll(() => placeOf(page)).toBe(`#1/${first}`)
      await shows(page, 'GitHub', 'main')

      const popup = await openPopup(browser, page)
      await shows(popup, 'Google')
      await popup.type('goo')
      await expect.poll(() => text(popup)).not.toContain('GitHub')
      await shows(popup, 'Google')
      await closePopup(popup)
    })

    it('shows the entry in the address, also after unlocking, and keeps no name there', async () => {
      const other = await browser.page(`vault.html#2/${second}`)
      await hasTitle(other, 'Unlock Vault 02')
      expect(await placeOf(other)).toBe(`#2/${second}`)
      await unlockWith(other, PASSWORD)
      await shows(other, 'GitLab', 'main')
      expect(await other.eval(() => document.title)).toBe('y3p')
      await other.close()
    })

    it('takes a place from outside, but it changes nothing', async () => {
      // The vault of the last test is the one that was used last.
      const before = await kept(page)
      const other = await browser.page(`vault.html#1/${first}`)
      await shows(other, 'GitHub', 'main')
      await other.eval(id => void (location.hash = `#2/${id}`), second)
      await shows(other, 'GitLab', 'main')
      for (const place of [
        '#7',
        '#1x',
        `#2/${first}/trash`,
        '#2/../1',
        '#%',
      ]) {
        await other.eval(place => void (location.hash = place), place)
        await expect.poll(() => placeOf(other), { message: place }).toBe(`#2/${second}`)
      }
      // An entry that is not there
      await other.eval(id => void (location.hash = `#1/${id}`), second)
      await expect.poll(() => placeOf(other)).toBe('#1')
      // Also from the list, when no entry was open.
      await other.eval(id => void (location.hash = `#1/${id}`), second)
      await expect.poll(() => placeOf(other)).toBe('#1')
      expect(await kept(other)).toEqual(before)
      await other.close()
    })

    it('leads from the popup to the vault that it shows', async () => {
      const popup = await openPopup(browser, page)
      await shows(popup, 'GitLab')
      await press(popup, 'Open full page')
      await popup.closed()
      const opened = await browser.opened('vault.html')
      await shows(opened, 'GitLab')
      expect(await placeOf(opened)).toBe('#2')
      await opened.close()
    })
  })

  describe('a kit code', () => {
    let browser: Browser
    let page: Page
    let kits: { number: number, code: string }[]
    // Not `profileFolder`: that one goes after the first test.
    const profile = mkdtempSync(path.join(tmpdir(), 'y3p-daily-'))
    beforeAll(async () => {
      kits = (await prepare(profile, [], async (page) => {
        await page.eval(() => void modules.startTestWorker())
        const worker = await page.worker('tests')
        await vi.waitFor(async () => expect(await worker.eval(() => 'workerModules' in globalThis)).toBe(true), 10_000)
        await worker.eval(() => workerModules.store.open())
        return await worker.eval(async (password) => {
          const made = []
          for (const kind of ['normal', 'strict'] as const)
            made.push(await workerModules.store.createWithKit(kind, password))
          return made
        }, PASSWORD)
      }, version))!
      browser = await start(profile)
      page = await browser.page('about:blank')
    })
    afterAll(async () => {
      await browser?.close()
      rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
    })

    it.each([
      { lock: 2 },
      { computer: 'locked' },
    ])('clears revealed credentials even without a key on %j', async (message) => {
      const locked = await browser.page('vault.html#2')
      const strict = await browser.page('vault.html#recover=2')
      await fill(strict, 'Kit code', kits[1]!.code)
      await strict.key('Enter')
      await shows(strict, 'This is a strict kit.')
      for (const tab of [locked, strict]) {
        await fill(tab, 'Master password', PASSWORD)
        await tab.click('button[aria-label=Show]')
      }
      const fields = () => Promise.all([locked, strict].map(tab => tab.eval(() => {
        const input = document.querySelector('form input')!
        return [
          input.getAttribute('type'),
          (input as HTMLInputElement).value.length,
        ]
      })))
      const send = (message: object) => locked.eval(message => new Promise<void>((resolve) => {
        const channel = new BroadcastChannel('y3p')
        channel.onmessage = () => {
          channel.close()
          resolve()
        }
        new BroadcastChannel('y3p').postMessage(message)
      }), message)
      await send({ lock: 1 })
      expect(await fields()).toEqual(Array.from({ length: 2 }, () => ['text', PASSWORD.length]))
      await send(message)
      await expect.poll(fields).toEqual([
        ['password', 0],
        ['password', 0],
      ])
      await shows(strict, 'Kit code')
      expect(await text(strict)).toContain('Every time')
      await locked.close()
      await strict.close()
    })

    it('ignores recovery for a missing startup vault', async () => {
      const tab = await browser.page('vault.html#recover=99')
      await expect.poll(() => placeOf(tab)).toBe('#1')
      expect(await text(tab)).toContain('Unlock Vault 01')
      await tab.close()
    })

    it('ignores a computer lock during unlock when this vault opts out', async () => {
      const tab = await browser.page('vault.html#2')
      await tab.eval(() => chrome.storage.local.set({
        'settings-2': { lockWithComputer: false, lockAfter: 'everyTime' },
      }))
      await shows(tab, 'Every time')
      await fill(tab, 'Master password', PASSWORD)
      await tab.eval(() => {
        document.querySelector('form')!.requestSubmit()
        new BroadcastChannel('y3p').postMessage({ computer: 'locked' })
      })
      await shows(tab, 'No codes in With a strict kit yet')
      await tab.eval(() => chrome.storage.local.remove('settings-2'))
      await tab.close()
    })

    it('does not weaken Every time when cancelled in the settings queue', async () => {
      // Keep the settings queue and the read in a page that will not reload on lock.
      const observer = await browser.page('vault.html#2')
      const tab = await browser.page('vault.html#1')
      try {
        // Opening this vault must not queue a separate write for the site passkey flag.
        await observer.eval(() => chrome.storage.local.set({
          'settings-1': { lockAfter: 'everyTime', hasSitePasskeys: false },
        }))
        await shows(tab, 'Every time')
        await press(tab, 'Use a recovery kit code')
        await tab.click('[role=combobox]')
        await press(tab, '30 minutes')
        await fill(tab, 'Kit code', kits[0]!.code)
        await observer.eval(() => {
          void navigator.locks.request('settings-1', () => new Promise(resolve => addEventListener('release', resolve, { once: true })))
        })
        await tab.key('Enter')
        await expect.poll(() => tab.eval(async () => (await navigator.locks.query()).pending?.some(lock => lock.name === 'settings-1'))).toBe(true)
        await tab.eval(() => void (location.hash = '#2'))
        await hasTitle(tab, 'Unlock Vault 02')
        const saved = await observer.eval(async () => {
          dispatchEvent(new Event('release'))
          return await navigator.locks.request('settings-1', () => chrome.storage.local.get('settings-1'))
        })
        // The vault was open for a moment, so the page loads again.
        await expect.poll(() => tab.eval(() => performance.getEntriesByType('navigation').some(entry => (entry as PerformanceNavigationTiming).type === 'reload')).catch(() => false), { timeout: 5000 }).toBe(true)
        await hasTitle(tab, 'Unlock Vault 02')
        expect(saved['settings-1']).toMatchObject({ lockAfter: 'everyTime' })
      }
      finally {
        await tab.close()
        await observer.eval(() => chrome.storage.local.remove('settings-1'))
        await observer.close()
      }
    })

    it.each(['navigation', 'Not now', 'close'])('drops a timed normal kit on leaving the password prompt by %s', async (how) => {
      const tab = await browser.page('vault.html#1')
      await press(tab, 'Use a recovery kit code')
      await shows(tab, '30 minutes')
      await fill(tab, 'Kit code', kits[0]!.code)
      await tab.key('Enter')
      await hasTitle(tab, 'Set a new master password')
      const other = await browser.page('vault.html#1')
      await hasTitle(other, 'Unlock Vault 01')
      if (how === 'navigation') {
        await tab.eval(() => void (location.hash = '#2'))
        await hasTitle(tab, 'Unlock Vault 02')
        await tab.eval(() => void (location.hash = '#1'))
      }
      if (how === 'Not now')
        await press(tab, 'Not now')
      if (how !== 'close')
        await hasTitle(tab, 'Unlock Vault 01')
      await tab.close()
      await other.eval(() => location.reload())
      await hasTitle(other, 'Unlock Vault 01')
      await other.close()
    })

    it.each(['local', 'session'] as const)('cancels recovery during the %s write', async (area) => {
      const observer = await browser.page('vault.html#1')
      await hasTitle(observer, 'Unlock Vault 01')
      const tab = await browser.page('vault.html#1')
      await hasTitle(tab, 'Unlock Vault 01')
      if (area === 'local') {
        await tab.click('[role=combobox]')
        await press(tab, '5 minutes')
        await shows(tab, '5 minutes')
      }
      await press(tab, 'Use a recovery kit code')
      if (area === 'session') {
        await tab.click('[role=combobox]')
        await press(tab, '30 minutes')
        await shows(tab, '30 minutes')
      }
      await fill(tab, 'Kit code', kits[0]!.code)
      await tab.eval((area) => {
        const store = chrome.storage[area]
        const set = store.set.bind(store)
        const name = area === 'local'
          ? 'settings-1'
          : 'beat'
        store.set = async (items) => {
          // Chrome has the value, but the caller is still waiting for the reply.
          await set(items)
          if (name in items) {
            document.title = 'paused'
            await new Promise(resolve => addEventListener('resume', resolve, { once: true }))
            document.title = 'written'
          }
        }
      }, area)
      await tab.key('Enter')
      await expect.poll(() => tab.eval(() => document.title), { timeout: 15_000 }).toBe('paused')
      await tab.eval(() => void (location.hash = '#2'))
      await hasTitle(tab, 'Unlock Vault 02')
      expect(await text(observer)).toContain('Unlock Vault 01')
      if (area === 'session') {
        // Closing the writer releases its Web Locks without running any cleanup.
        await tab.close()
        const fresh = await browser.page('vault.html#1')
        expect(await observer.eval(async () => 'open-1' in await chrome.storage.session.get('open-1'))).toBe(false)
        await hasTitle(fresh, 'Unlock Vault 01')
        await fresh.close()
        await observer.close()
        return
      }
      await tab.eval(() => dispatchEvent(new Event('resume')))
      await expect.poll(() => tab.eval(() => document.title)).not.toBe('paused')
      // The page loads again, and can lose an address that it gets at that moment.
      await expect.poll(async () => {
        await tab.eval(() => void (location.hash = '#1'))
        return await text(tab)
      }, { timeout: 5000 }).toContain('Unlock Vault 01')
      await expect.poll(() => tab.eval(async () => 'open-1' in await chrome.storage.session.get('open-1'))).toBe(false)
      await observer.close()
      await tab.close()
    })

    it('does not unlock after Cancel, even with the right kit', async () => {
      const other = await browser.page('vault.html#recover=1')
      await fill(other, 'Kit code', kits[0]!.code)
      await other.eval(() => {
        document.querySelector('form')!.requestSubmit()
        Array.from(document.querySelectorAll('button')).find(button => button.textContent.trim() === 'Cancel')!.click()
      })
      await hasTitle(other, 'Unlock Vault 01')
      // The worker found the key and the count of wrong tries was reset.
      await expect.poll(() => other.eval(async () => (await chrome.storage.local.get('tries-1'))['tries-1']), { timeout: 15_000 }).toBe(0)
      await other.eval(() => new Promise(resolve => setTimeout(resolve, 500)))
      expect(await text(other)).toContain('Unlock Vault 01')
      await other.close()
    })

    async function recoverWithOtherOpen() {
      const tab = await browser.page('vault.html#2')
      await unlockWith(tab, PASSWORD)
      await shows(tab, 'No codes in With a strict kit yet')
      await tab.eval(() => void (location.hash = '#1'))
      await hasTitle(tab, 'Unlock Vault 01')
      await tab.click('[role=combobox]')
      await press(tab, '30 minutes')
      await press(tab, 'Use a recovery kit code')
      await fill(tab, 'Kit code', kits[0]!.code)
      await tab.key('Enter')
      await hasTitle(tab, 'Set a new master password')
      return tab
    }

    it('drops the password prompt when switching between open vaults', async () => {
      const tab = await recoverWithOtherOpen()
      await tab.eval(() => void (location.hash = '#2'))
      await shows(tab, 'No codes in With a strict kit yet')
      const other = await browser.page('vault.html#1')
      await unlockWith(other, PASSWORD)
      await shows(other, 'No codes in With a normal kit yet')
      await tab.eval(() => void (location.hash = '#1'))
      await shows(tab, 'No codes in With a normal kit yet')
      await press(tab, 'Lock With a normal kit')
      await hasTitle(tab, 'Unlock Vault 01')
      await tab.eval(() => void (location.hash = '#2'))
      await press(tab, 'Lock With a strict kit')
      await hasTitle(tab, 'Unlock Vault 02')
      await other.close()
      await tab.close()
    })

    it('never shares a key on the strength of another page’s password change', async () => {
      const tab = await recoverWithOtherOpen()
      await fill(tab, 'Master password', OTHER)
      await fill(tab, 'Confirm password', OTHER)
      // Leave the request pending on the page without delivering it to the worker.
      await tab.eval(() => {
        const send = Worker.prototype.postMessage
        Worker.prototype.postMessage = function (message, ...args: any[]) {
          if (message.name === 'run' && message.args[1] === 'changePassword')
            document.title = 'pending'
          else
            send.call(this, message, ...args)
        }
      })
      await tab.key('Enter')
      await expect.poll(() => tab.eval(() => document.title)).toBe('pending')
      const other = await browser.page('vault.html#recover=1')
      await shows(other, 'Every time')
      await fill(other, 'Kit code', kits[0]!.code)
      await other.key('Enter')
      await hasTitle(other, 'Set a new master password')
      await fill(other, 'Master password', 'different words on the other page')
      await fill(other, 'Confirm password', 'different words on the other page')
      await other.key('Enter')
      await hasTitle(other, 'Master password changed')
      await other.eval(() => new BroadcastChannel('y3p').postMessage({ lock: 2 }))
      // The new worker must reopen the other vault and check whether this page saved.
      await expect.poll(() => text(tab), { timeout: 15_000 }).toMatch(/interrupted|lost the reply/)
      expect(await tab.eval(async () => 'open-1' in await chrome.storage.session.get('open-1'))).toBe(false)
      await shows(tab, 'check which password opens the vault')
      await press(tab, 'Not now')
      await hasTitle(tab, 'Unlock Vault 01')
      await other.close()
      await tab.close()
    })

    it('finishes a confirmed password save when the worker reply is lost', async () => {
      const tab = await recoverWithOtherOpen()
      await fill(tab, 'Master password', OTHER)
      await fill(tab, 'Confirm password', OTHER)
      // Locking the other open vault restarts the worker after the save, before its answer arrives.
      await (await tab.worker('vault')).eval(() => {
        const send = globalThis.postMessage.bind(globalThis)
        globalThis.postMessage = (message: any, ...args: any[]) => {
          if (message.type === 'answer' && typeof message.result === 'number')
            new BroadcastChannel('y3p').postMessage({ lock: 2 })
          else
            send(message, ...args)
        }
      })
      await tab.key('Enter')
      await shows(tab, 'lost the reply')
      expect(await text(tab)).not.toContain('Not now')
      expect(await tab.eval(() => document.querySelectorAll('input[type=password]').length)).toBe(0)
      await press(tab, 'Done')
      await shows(tab, 'No codes in With a normal kit yet')
      await press(tab, 'Lock With a normal kit')
      await hasTitle(tab, 'Unlock Vault 01')
      await tab.close()
    })

    it('of a normal kit opens the vault, and the user sets a new password', async () => {
      const popup = await openPopup(browser, page)
      await shows(popup, '30 minutes')
      await popup.click('[role=combobox]')
      await press(popup, 'Every time')
      await shows(popup, 'Every time')
      await press(popup, 'Use a recovery kit code')
      await popup.closed()
      page = await browser.opened('vault.html')
      await hasTitle(page, 'Use a recovery kit code')
      await shows(page, 'Every time')
      expect(await placeOf(page)).toBe('#1')

      const [{ code }, { code: strict }] = kits as [typeof kits[number], typeof kits[number]]
      // Change just the last symbol.
      const mistyped = code.slice(0, -1) + (code.endsWith('Z')
        ? '0'
        : 'Z')
      await fill(page, 'Kit code', mistyped)
      await page.key('Enter')
      await shows(page, 'There is a typing mistake in the code.')
      // Right in itself, but that of the other vault: it is a strict one, so it needs a password first.
      await fill(page, 'Kit code', strict)
      await page.key('Enter')
      await shows(page, 'This is a strict kit.')
      await unlockWith(page, PASSWORD)
      await shows(page, 'This kit and this password don’t open this vault together.')
      await press(page, 'Use another kit')

      await fill(page, 'Kit code', code.toLowerCase().replaceAll('-', ' '))
      await page.key('Enter')
      await hasTitle(page, 'Set a new master password')
      await fill(page, 'Master password', OTHER)
      await fill(page, 'Confirm password', OTHER)
      await page.key('Enter')
      await hasTitle(page, 'Master password changed')
      await press(page, 'Done')
      await shows(page, 'No codes in With a normal kit yet')
      const other = await browser.page('vault.html#1')
      await hasTitle(other, 'Unlock Vault 01')
      await page.close()
      await other.eval(() => location.reload())
      await hasTitle(other, 'Unlock Vault 01')
      // The page of the popup's link only offered the other.
      await shows(other, '30 minutes')
      page = other
      await unlockWith(page, OTHER)
      await shows(page, 'No codes in With a normal kit yet')
    })

    it('commits a strict kit before sharing the key and still obeys Lock while waiting for the reply', async () => {
      const tab = await browser.page('vault.html#2')
      // The test about a computer lock removes this setting, but a save of y3p that was on its way can bring it back.
      await tab.eval(() => chrome.storage.local.set({
        'settings-2': { lockAfter: 30 },
      }))
      await shows(tab, '30 minutes')
      await press(tab, 'Use a recovery kit code')
      await fill(tab, 'Kit code', kits[1]!.code)
      await tab.key('Enter')
      await shows(tab, 'This is a strict kit.')
      await tab.eval(() => {
        const store = chrome.storage.session
        const set = store.set.bind(store)
        store.set = async (items) => {
          await set(items)
          if ('open-2' in items) {
            document.title = 'shared'
            await new Promise(resolve => addEventListener('resume', resolve, { once: true }))
          }
        }
      })
      await unlockWith(tab, PASSWORD)
      await expect.poll(() => tab.eval(() => document.title), { timeout: 15_000 }).toBe('shared')
      expect(await text(tab)).not.toContain('Cancel')
      const reader = await browser.page('vault.html#2')
      await shows(reader, 'No codes in With a strict kit yet')
      await press(reader, 'Lock With a strict kit')
      await hasTitle(reader, 'Unlock Vault 02')
      await tab.eval(() => dispatchEvent(new Event('resume')))
      await shows(tab, 'This vault was locked')
      expect(await reader.eval(async () => 'open-2' in await chrome.storage.session.get('open-2'))).toBe(false)
      await tab.close()
      await reader.close()
    })

    it('of a strict kit opens the vault with its password', async () => {
      await press(page, 'Vault 02 locked')
      await press(page, 'Use a recovery kit code')
      await fill(page, 'Kit code', kits[1]!.code)
      await page.key('Enter')
      await shows(page, 'This is a strict kit.')
      await unlockWith(page, PASSWORD)
      await shows(page, 'No codes in With a strict kit yet')
    })
  })

  describe('a damaged database', () => {
    /** The popup and the full page of a new browser */
    async function open(profile: string) {
      const browser = await start(profile)
      const page = await browser.page('vault.html')
      const popup = await openPopup(browser, page)
      return { browser, page, popup }
    }

    it.each([
      ['with its second copy', false, 'and has your last changes'],
      ['without any copy', true, 'There is no second copy on this device either.'],
    ])('that is missing, %s, is never a first run, and nothing is written over it', async (_, isAll, says) => {
      const profile = profileFolder()
      await prepare(profile, ['Personal'], async page => void await add(page, 1, 'GitHub'), version)
      removeFrom(profile, 'IndexedDB')
      if (isAll)
        removeFrom(profile, 'File System')
      let before
      for (let i = 0; i < 2; i++) {
        const { browser, page, popup } = await open(profile)
        for (const shown of [page, popup]) {
          await hasTitle(shown, 'Vault 01 is missing')
          await shows(shown, says)
          expect(await text(shown)).not.toContain('Welcome')
        }
        before ??= await kept(page)
        expect(await kept(page)).toEqual(before)
        await browser.close()
      }
    })

    it('has a way to the other vaults if only one is missing', async () => {
      const profile = profileFolder()
      await prepare(profile, ['Personal', 'Work'], async page => await page.eval(async () => {
        const db = await new Promise<IDBDatabase>((resolve) => {
          const request = indexedDB.open('y3p')
          request.onsuccess = () => resolve(request.result)
        })
        const transaction = db.transaction('vaults', 'readwrite', { durability: 'strict' })
        transaction.objectStore('vaults').delete(1)
        await new Promise(resolve => transaction.oncomplete = resolve)
        db.close()
        await chrome.storage.local.set({ last: 1 })
      }), version)
      const { browser, page, popup } = await open(profile)
      await hasTitle(popup, 'Vault 01 is missing')
      await popup.click('header button')
      await press(popup, 'Vault 02 Locked')
      await hasTitle(popup, 'Unlock Vault 02')
      await unlockWith(popup, PASSWORD)
      await shows(popup, 'No codes in Work yet')

      await hasTitle(page, 'Vault 01 is missing')
      await press(page, 'Work 02')
      await shows(page, 'No codes in Work yet')
      await press(page, 'Vault 01 locked')
      await hasTitle(page, 'Vault 01 is missing')
      await browser.close()
    })

    it('that does not open still shows the codes, and is replaced only after a new start of Chrome', async () => {
      const profile = profileFolder()
      await prepare(profile, ['Personal'], async (page) => {
        await add(page, 1, 'GitHub')
        await page.eval(async (secret) => {
          const form = {
            draft: 'Forum',
            entry: null,
            kind: 'password' as const,
            changes: { name: 'Forum', secret },
            start: null,
          }
          await vaults.run(1, 'putDraft', form)
          await vaults.run(1, 'saveForm', form)
        }, 'an invented secret')
      }, version)
      const folder = path.join(profile, 'Default/IndexedDB')
      for (const file of readdirSync(folder, { recursive: true, withFileTypes: true })) {
        if (!file.isFile())
          continue
        const name = path.join(file.parentPath, file.name)
        writeFileSync(name, readFileSync(name).fill(0xA5, 0, 100))
      }
      const { browser, page, popup } = await open(profile)
      for (const shown of [popup, page]) {
        await hasTitle(shown, 'The database doesn’t open')
        await shows(shown, 'Close Chrome and start it again.')
        expect(await text(shown)).not.toContain('Make a new database')
      }
      const { url } = await browser.site({ '/': 'A page' })
      await browser.send('Browser.grantPermissions', {
        origin: url('').replace(/\/$/, ''),
        permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'],
      })
      const site = await browser.page(url('/'))
      await site.send('Emulation.setFocusEmulationEnabled', { enabled: true })
      const clipboard = () => site.eval(() => navigator.clipboard.readText())
      await page.send('Page.bringToFront')

      await press(page, 'Show my codes')
      await unlockWith(page, PASSWORD)
      await shows(page, 'GitHub')
      await page.click('[role=row] button')
      await press(page, 'Copy')
      await expect.poll(clipboard, { timeout: 15_000 }).toMatch(/^\d{6}$/)
      await press(page, 'Passwords 1')
      await shows(page, 'Forum')
      await page.click('[role=row] button')
      await press(page, 'Copy')
      await expect.poll(clipboard, { timeout: 15_000 }).toBe('an invented secret')
      const next = await openPopup(browser, page)
      await press(next, 'Show my codes')
      await shows(next, 'GitHub')
      await browser.close()

      const again = await open(profile)
      await hasTitle(again.page, 'The database doesn’t open')
      await hasTitle(again.popup, 'The database doesn’t open')
      await shows(again.page, 'all earlier copies, and changes in forms that you did not save')
      await press(again.page, 'Make a new database')
      await unlockWith(again.page, PASSWORD)
      await shows(again.page, 'GitHub')
      await shows(await openPopup(again.browser, again.page), 'GitHub')
      expect(await databases(again.page)).toContain('y3p-2')
      await again.browser.close()
    })

    it('of a newer y3p is an error, and no first run', async () => {
      const browser = await start()
      const page = await browser.page('about:blank')
      const app = await browser.page('popup.html')
      await shows(app, NO_VAULT)
      await app.eval(() => new Promise((resolve, reject) => {
        const request = indexedDB.open('y3p', 7)
        request.onsuccess = resolve
        request.onerror = reject
      }))
      await app.close()
      const popup = await openPopup(browser, page)
      await hasTitle(popup, 'These vaults are from a newer y3p')
      expect(await text(popup)).not.toContain(NO_VAULT)
      await press(popup, 'Try again')
      await hasTitle(popup, 'These vaults are from a newer y3p')
      await browser.close()
    })

    it.runIf(hasSmallDisks())('that has no space left still shows the codes', async () => {
      const profile = profileFolder()
      await prepare(profile, ['Personal'], async page => void await add(page, 1, 'GitHub'), version)
      const browser = await start(profile, { disk: 100 })
      const page = await browser.page('vault.html')
      await hasTitle(page, 'Unlock')
      // Not from the start: with no space at all then, Chrome itself sometimes ends.
      browser.fillDisk(600)
      await page.eval(() => location.reload())
      await hasTitle(page, 'No space left on this device')
      const popup = await openPopup(browser, page)
      await hasTitle(popup, 'No space left on this device')
      await press(popup, 'Show my codes')
      await unlockWith(popup, PASSWORD)
      await shows(popup, 'GitHub')
      await hasTitle(page, 'No space left on this device')
      await press(page, 'Show my codes')
      await shows(page, 'GitHub')
      await browser.close()
    })
  })
})
