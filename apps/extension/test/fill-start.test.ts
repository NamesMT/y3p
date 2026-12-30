import type { Browser, Context, Page, Route } from '@local/browser-tests'
import type { PopupProblem } from '@local/ui'
import { setTimeout as sleep } from 'node:timers/promises'
import { ANY_SITE, launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { closePages, create, openApp, testWorker } from './vault-help'

// How filling starts: with the shortcut, pressed as a real key, with the right-click item, and with the button
// of the popup. What is filled into which fields is in `fill.test.ts`. All names and passwords are invented.

const LOGIN = '<form><input name=user autocomplete=username><input name=pass type=password></form>'
const CODE = '<input name=code autocomplete=one-time-code>'

interface NewEntry {
  kind?: 'code' | 'password'
  name?: string
  account?: string
  secret?: string
  website: string
  subdomains?: boolean
}

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  let browser: Browser
  let app: Page
  const opened: Page[] = []
  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: version, args: ANY_SITE })
  })
  afterEach(async () => {
    for (const page of opened.splice(0)) {
      if (await page.isOpen())
        await page.close()
    }
    await closePages()
  })
  afterAll(() => browser?.close())

  /** A new page of the app with one open vault. */
  async function start(...entries: NewEntry[]): Promise<number> {
    app = await openApp(browser)
    // The real popup would take the problem before the test can.
    await app.eval(() => chrome.action.setPopup({ popup: 'test.html' }))
    return await addVault(...entries)
  }

  async function addVault(...entries: NewEntry[]): Promise<number> {
    const number = await create(app, 'Home')
    for (const entry of entries)
      await addEntry(number, entry)
    return number
  }

  async function addEntry(number: number, entry: NewEntry): Promise<string> {
    return await app.eval(async (number, { kind = 'password', name = 'Shop', account, secret = 'invented password', website, subdomains = false }) => {
      const ids = () => vaults.entries(number).value.map(({ id }) => id)
      const before = new Set(ids())
      await vaults.run(number, 'addEntries', [
        {
          kind,
          edits: [
            { type: 'name', value: name },
            { type: 'addWebsite', address: website, subdomains },
            ...(account
              ? [
                  { type: 'account' as const, value: account },
                ]
              : []),
            kind === 'code'
              ? {
                  type: 'otp' as const,
                  secret: new Uint8Array(20).fill(7),
                  algorithm: 'sha1' as const,
                  digits: 6,
                  period: 30,
                }
              : {
                  type: 'password' as const,
                  value: modules.toUtf8(secret),
                },
          ],
        },
      ])
      return ids().find(id => !before.has(id))!
    }, number, entry)
  }

  /** A secure site, whose address the entries need before it is open. */
  async function siteOf(body: Route, host = 'shop.example'): Promise<{ website: string, visit: () => Promise<Page> }> {
    const site = await browser.site({ '/': body }, { secure: true })
    const url = site.url('/', host)
    return {
      website: new URL(url).origin,
      visit: () => visit(url),
    }
  }

  async function visit(url: string): Promise<Page> {
    const page = await browser.page(url)
    opened.push(page)
    return page
  }

  const press = (page: Page) => page.key('F', { alt: true, shift: true })

  function valuesIn(page: Page): Promise<Record<string, string>> {
    return page.eval(() => Object.fromEntries(Array.from(document.querySelectorAll('input'), input => [
      input.name,
      input.value,
    ])))
  }

  /** The popup that the background worker opened, and what it is to say. */
  async function openedPopup(): Promise<PopupProblem | null> {
    return (await openedFor())?.problem ?? null
  }
  async function openedFor() {
    const popup = await browser.popup('test.html')
    const given = await app.eval(() => modules.takeProblem())
    await popup.close()
    return given
  }

  async function hasPopup(): Promise<boolean> {
    return await app.eval(async () => (await chrome.runtime.getContexts({
      contextTypes: ['POPUP' as chrome.runtime.ContextType],
    })).length > 0)
  }

  const user = 'ada@mail.example'
  const pass = 'invented password'

  describe('the shortcut', () => {
    it('fills the account and the password of the only entry for the page', async () => {
      const { website, visit } = await siteOf(LOGIN)
      await start({ website, account: user }, { website: 'https://other.example', secret: 'another one' })
      const page = await visit()
      await press(page)
      await expect.poll(() => valuesIn(page)).toEqual({ user, pass })
      expect(await hasPopup()).toBe(false)
    })

    it('fills a code', async () => {
      const { website, visit } = await siteOf(CODE)
      const number = await start({ website, kind: 'code' }, { website, kind: 'password' })
      const page = await visit()
      const codeNow = () => app.eval(async (number) => {
        const { id } = vaults.entries(number).value.find(({ kind }) => kind === 'code')!
        return (await vaults.run(number, 'code', id) as { code: string }).code
      }, number)
      const before = await codeNow()
      await press(page)
      await expect.poll(async () => (await valuesIn(page)).code).toMatch(/^\d{6}$/)
      expect([before, await codeNow()]).toContain((await valuesIn(page)).code)
    })

    it('fills only the account if the page asks for that first', async () => {
      const { website, visit } = await siteOf('<input name=user autocomplete=username>')
      await start({ website, account: user })
      const page = await visit()
      await press(page)
      await expect.poll(() => valuesIn(page)).toEqual({ user })
    })

    it('does not say that the page has no field if the entry has no account for it', async () => {
      const { website, visit } = await siteOf('<input name=user autocomplete=username>')
      await start({ website })
      const page = await visit()
      await press(page)
      expect(await openedPopup()).toBeNull()
      expect(await valuesIn(page)).toEqual({ user: '' })
    })

    it('fills on a subdomain only if the entry says so', async () => {
      const { website, visit } = await siteOf(LOGIN, 'login.shop.example')
      const parent = website.replace('login.', '')
      await start({ website: parent })
      const page = await visit()
      await press(page)
      expect(await openedPopup()).toBeNull()
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })

      const { website: other, visit: visitOther } = await siteOf(LOGIN, 'login.shop.com')
      await addVault({
        website: other.replace('login.', ''),
        subdomains: true,
      })
      const second = await visitOther()
      await press(second)
      await expect.poll(() => valuesIn(second)).toEqual({ user: '', pass })
    })

    it('does not count entries in the trash, nor those of a locked or removed vault', async () => {
      const { website, visit } = await siteOf(LOGIN)
      const number = await start({ website })
      const id = await addEntry(number, { website, secret: 'in the trash' })
      await app.eval((number, id) => vaults.run(number, 'trash', [id]), number, id)
      const locked = await addVault({ website, secret: 'locked away' })
      await app.eval(number => vaults.lock(number), locked)
      const removed = await addVault({ website, secret: 'removed' })
      const worker = await testWorker(app)
      expect(await worker.eval(number => workerModules.store.remove(number), removed)).toMatchObject({ secondCopy: 'written' })
      const page = await visit()
      await press(page)
      await expect.poll(() => valuesIn(page)).toEqual({ user: '', pass })
    })

    it.each(['in one vault', 'in two vaults'])('opens the popup to choose between two entries %s', async (where) => {
      const { website, visit } = await siteOf(LOGIN)
      const number = await start({ website })
      await (where === 'in one vault'
        ? addEntry(number, { website })
        : addVault({ website }))
      const page = await visit()
      await press(page)
      expect(await openedFor()).toEqual({ problem: null, kind: 'password', picks: true })
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })

    it('opens the popup if the page has a login and a field for a code', async () => {
      const { website, visit } = await siteOf(`${LOGIN}${CODE}`)
      await start({ website })
      const page = await visit()
      await press(page)
      expect(await openedPopup()).toBeNull()
      expect(await valuesIn(page)).toEqual({ user: '', pass: '', code: '' })
    })

    it.each<[string, (number: number) => Promise<unknown>]>([
      [
        'is locked',
        number => app.eval(number => vaults.lock(number), number),
      ],
      [
        'has had its time',
        number => app.eval(async (number) => {
          const name = `open-${number}`
          const { [name]: value } = await chrome.storage.session.get<Record<string, object>>(name)
          await chrome.storage.session.set({
            [name]: { ...value, until: Date.now() - 1 },
          })
        }, number),
      ],
      [
        'is open "Every time", so that its key is only in its page',
        number => app.eval(async (number) => {
          const key = (await modules.readKeys()).get(number)!
          await modules.removeKey(number)
          await modules.writeKey(number, key, 'everyTime')
        }, number),
      ],
      [
        'went back to an older save',
        number => app.eval(async (number) => {
          const name = `mark-${number}`
          const { [name]: mark } = await chrome.storage.local.get<Record<string, { count: number }>>(name)
          await chrome.storage.local.set({
            [name]: { ...mark, count: mark!.count + 1 },
          })
        }, number),
      ],
      [
        'is damaged',
        number => app.eval(async (number) => {
          const db = await new Promise<IDBDatabase>((resolve) => {
            const request = indexedDB.open('y3p')
            request.onsuccess = () => resolve(request.result)
          })
          const transaction = db.transaction('vaults', 'readwrite')
          transaction.objectStore('vaults').put(new Uint8Array(100), number)
          await new Promise(resolve => transaction.oncomplete = resolve)
          db.close()
        }, number),
      ],
    ])('opens the popup if the vault %s', async (what, change) => {
      const { website, visit } = await siteOf(LOGIN)
      if (what === 'went back to an older save' || what === 'is damaged') {
        // Nobody knows whether an entry in it fits too, so the other vault is not enough.
        await change(await start({ website: 'https://other.example' }))
        await addVault({ website })
      }
      else {
        await change(await start({ website }))
      }
      const page = await visit()
      await press(page)
      expect(await openedPopup()).toBeNull()
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })

    it('fills nothing if the vault is locked while it is read', async () => {
      const { website, visit } = await siteOf(LOGIN)
      await start({ website })
      const page = await visit()
      const background = await browser.background()
      await background.eval(() => {
        const { session } = chrome.storage
        const get = session.get.bind(session)
        session.get = (async (name: null) => {
          const found = await get(name)
          session.get = get
          await session.clear()
          return found
        }) as typeof session.get
      })
      await press(page)
      expect(await openedPopup()).toBeNull()
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })

    it('fills nothing after a sleep that nobody has noticed yet', async () => {
      const { website, visit } = await siteOf(LOGIN)
      await start({ website })
      const page = await visit()
      const background = await browser.background()
      await background.eval(() => chrome.storage.session.set({ beat: Date.now() - 4 * 60_000 }))
      await press(page)
      await openedPopup()
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })

    it('wipes the keys also if the database cannot be opened', async () => {
      const { website, visit } = await siteOf(LOGIN)
      await start({ website })
      const page = await visit()
      const background = await browser.background()
      await background.eval(() => {
        const { session } = chrome.storage
        const get = session.get.bind(session)
        session.get = (async (name: null) => {
          // The beat is asked for first.
          if (name !== null)
            return await get(name)
          session.get = get
          const found = await get<Record<string, { key?: ArrayBuffer }>>(name)
          Object.assign(globalThis, {
            keysRead: Object.values(found).flatMap(({ key }) => key ?? []),
          })
          return found
        }) as typeof session.get
        navigator.storage.estimate = async () => ({ usage: 0, quota: 0 })
      })
      await press(page)
      expect(await openedPopup()).toBeNull()
      const keys = await background.eval(() => {
        // The one of the prototype is still there.
        delete (navigator.storage as Partial<StorageManager>).estimate
        const { keysRead } = globalThis as unknown as { keysRead: ArrayBuffer[] }
        return keysRead.map(key => new Uint8Array(key).toHex())
      })
      expect(keys).toEqual([
        expect.stringMatching(/^(00)+$/),
      ])
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })

    it('opens the popup without a database, and that fills from the second copy', async () => {
      const { website, visit } = await siteOf(LOGIN)
      const number = await start({ website, account: user })
      const page = await visit()
      await app.eval(() => chrome.storage.session.set({ stopped: 'restart' }))
      await press(page)
      expect(await openedPopup()).toBeNull()
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
      const without = await openApp(browser)
      expect(await without.eval(number => vaults.views.value.find(view => view.number === number), number)).toMatchObject({ open: true, readOnly: true })
      expect(await without.eval(async (number, website) => {
        const [tab] = await chrome.tabs.query({ url: `${website}/*` })
        return await modules.fillEntry(tab!.id!, vaults, number, vaults.entries(number).value[0]!, website)
      }, number, website)).toMatchObject({ state: 'filled' })
      expect(await valuesIn(page)).toEqual({ user, pass })
    })

    it('writes nothing, also if the second copy is behind', async () => {
      const { website, visit } = await siteOf(LOGIN)
      const number = await start({ website })
      const everything = () => app.eval(async (number) => {
        const names: string[] = []
        for await (const name of (await navigator.storage.getDirectory()).keys())
          names.push(name)
        const db = await new Promise<IDBDatabase>((resolve) => {
          const request = indexedDB.open('y3p')
          request.onsuccess = () => resolve(request.result)
        })
        const packed = await new Promise<Uint8Array<ArrayBuffer>>((resolve) => {
          const request = db.transaction('vaults').objectStore('vaults').get(number)
          request.onsuccess = () => resolve(request.result)
        })
        db.close()
        return {
          names: names.filter(name => name.startsWith(`vault-${number}.`)),
          row: packed.toHex(),
          local: await chrome.storage.local.get(null),
          session: Object.keys(await chrome.storage.session.get(null)),
        }
      }, number)
      await app.eval(async (number) => {
        const folder = await navigator.storage.getDirectory()
        await Promise.all(['a', 'b'].map(name => folder.removeEntry(`vault-${number}.${name}`).catch(() => {})))
      }, number)
      const before = await everything()
      expect(before.names).toEqual([])
      const page = await visit()
      await press(page)
      await expect.poll(() => valuesIn(page)).toEqual({ user: '', pass })
      expect(await everything()).toEqual(before)
    })

    it.each<[string, () => Promise<string>, PopupProblem]>([
      [
        'has nothing to fill',
        async () => (await siteOf('<p>Welcome</p>')).website,
        { type: 'noField' },
      ],
      [
        'has no https',
        async () => (await browser.site({ '/': LOGIN })).url('/', 'shop.example'),
        { type: 'notSecure' },
      ],
      [
        'belongs to Chrome',
        async () => 'chrome://version/',
        { type: 'closedPage' },
      ],
      [
        'has its login in a frame of another site',
        async () => (await siteOf(
          '<iframe src="https://login.example:1/" width=400 height=200></iframe>',
        )).website,
        { type: 'otherPart', address: 'https://login.example:1' },
      ],
    ])('says in the popup why a page is not filled that %s', async (_what, addressOf, problem) => {
      await start()
      await press(await visit(await addressOf()))
      expect(await openedPopup()).toEqual(problem)
      expect(await app.eval(() => modules.takeProblem())).toBeNull()
    })

    it('says it also if the keys were pressed twice', async () => {
      const { visit } = await siteOf('<p>Welcome</p>')
      await start()
      const page = await visit()
      await page.key('F', { alt: true, shift: true, repeats: 2 })
      expect(await openedPopup()).toEqual({ type: 'noField' })
    })

    it('says in the popup if Chrome gave no access to the page', async () => {
      const { website, visit } = await siteOf(LOGIN)
      await start({ website })
      const page = await visit()
      const background = await browser.background()
      await background.eval(async () => {
        const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true })
        const command = chrome.commands.onCommand as unknown as { dispatch: (name: string, tab?: chrome.tabs.Tab) => void }
        command.dispatch('fill', tab)
      })
      expect(await openedPopup()).toEqual({ type: 'noAccess' })
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })

    it('opens the full page from a window that can show no popup', async () => {
      const { website } = await siteOf(LOGIN)
      await start()
      const background = await browser.background()
      await background.eval(async (url) => {
        const window = await chrome.windows.create({ url, type: 'popup' })
        const [tab] = await chrome.tabs.query({ windowId: window!.id })
        const command = chrome.commands.onCommand as unknown as { dispatch: (name: string, tab?: chrome.tabs.Tab) => void }
        command.dispatch('fill', tab)
      }, website)
      opened.push(await browser.opened('vault.html'))
      expect(await app.eval(() => modules.takeProblem())).toBeNull()
      await background.eval(async () => {
        const tabs = await chrome.tabs.query({ windowType: 'popup' })
        await chrome.tabs.remove(tabs.map(({ id }) => id!))
      })
    })

    it('starts the background worker', async () => {
      const { website, visit } = await siteOf(LOGIN)
      await start({ website })
      const page = await visit()
      await app.send('ServiceWorker.enable')
      await app.send('ServiceWorker.stopAllWorkers')
      await vi.waitFor(async () => {
        const { targetInfos } = await browser.send('Target.getTargets')
        expect(targetInfos.some((target: any) => target.type === 'service_worker')).toBe(false)
      }, 10_000)
      await press(page)
      await expect.poll(() => valuesIn(page)).toEqual({ user: '', pass })
    })
  })

  describe('the right-click item', () => {
    /** Chrome gives no list of the items, but refuses to change one that is not there. */
    function hasItem(): Promise<boolean> {
      return app.eval(async () => await chrome.contextMenus?.update('fill', { title: 'Fill with y3p' })
        .then(() => true, () => false) ?? false)
    }

    async function setWanted(isWanted: boolean): Promise<void> {
      await app.eval(fillFromMenu => chrome.storage.local.set({
        settings: { fillFromMenu },
      }), isWanted)
    }

    async function allow(): Promise<void> {
      await app.eval(() => {
        const button = document.body.appendChild(document.createElement('button'))
        button.textContent = 'Allow'
        button.id = 'allow'
        button.onclick = async () => {
          button.disabled = await chrome.permissions.request({
            permissions: ['contextMenus'],
          })
        }
      })
      await app.click('#allow')
      await expect.poll(() => app.eval(() => document.querySelector<HTMLButtonElement>('#allow')!.disabled)).toBe(true)
    }

    it('is there as long as the user wants it and Chrome allows it', async () => {
      await start()
      expect(await hasItem()).toBe(false)
      await setWanted(true)
      await allow()
      await expect.poll(hasItem).toBe(true)
      await setWanted(false)
      await expect.poll(hasItem).toBe(false)
      // On and off so fast that the first change is still under way
      const background = await browser.background()
      await background.eval(() => {
        const menus = chrome.contextMenus
        const { removeAll } = menus
        menus.removeAll = (async () => {
          menus.removeAll = removeAll
          await new Promise(resolve => setTimeout(resolve, 300))
          await removeAll()
        }) as typeof removeAll
      })
      await setWanted(true)
      await sleep(100)
      await setWanted(false)
      await sleep(600)
      expect(await hasItem()).toBe(false)
    })

    it('fills nothing by itself, and opens the popup to choose', async () => {
      const { website, visit } = await siteOf(LOGIN)
      await start({ website })
      await allow()
      const page = await visit()
      // Nobody can click on it here, so the page gets the access that comes with that from the button.
      await browser.click(page)
      await (await browser.popup('test.html')).close()
      const background: Context = await browser.background()
      await background.eval(async () => {
        const [tab] = await chrome.tabs.query({ active: true, lastFocusedWindow: true })
        const clicked = chrome.contextMenus.onClicked as unknown as { dispatch: (info: object, tab?: chrome.tabs.Tab) => void }
        clicked.dispatch({ menuItemId: 'fill', editable: true }, tab)
      })
      expect(await openedFor()).toEqual({ problem: null, kind: 'password', picks: true })
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })
  })

  describe('the button of the popup', () => {
    async function fillEntry(number: number, website: string, index = 0, once = false) {
      return await app.eval(async (number, website, index, once) => {
        const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
        const run = vaults.run
        const asked: string[] = []
        const watched = {
          ...vaults,
          run: ((number, name, ...args) => {
            asked.push(name)
            return run(number, name, ...args)
          }) as typeof run,
        }
        const result = await modules.fillEntry(tab!.id!, watched, number, vaults.entries(number).value[index]!, website, once)
        return { result, asked }
      }, number, website, index, once)
    }

    async function clickOn(page: Page): Promise<Page> {
      await browser.click(page)
      await (await browser.popup('test.html')).close()
      return page
    }

    it('fills the entry that was chosen, also if others match', async () => {
      const { website, visit } = await siteOf(LOGIN)
      const number = await start({ website, account: user }, { website })
      const page = await clickOn(await visit())
      const index = await app.eval(number => vaults.entries(number).value.findIndex(({ account }) => account), number)
      expect(await fillEntry(number, website, index)).toEqual({
        result: { state: 'filled' },
        asked: ['secret'],
      })
      expect(await valuesIn(page)).toEqual({ user, pass })
    })

    it('does not ask for the secret if the page is another one now', async () => {
      const { visit } = await siteOf(LOGIN)
      const number = await start({ website: 'https://other.example' })
      const page = await clickOn(await visit())
      expect(await fillEntry(number, 'https://other.example')).toEqual({
        result: { state: 'pageChanged' },
        asked: [],
      })
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })

    it('does not ask for the secret if the page is at another address of the entry now', async () => {
      const { website, visit } = await siteOf(LOGIN)
      const number = await start({ website, account: user })
      const page = await clickOn(await visit())
      expect(await fillEntry(number, website.replace('//', '//before.'))).toEqual({
        result: { state: 'pageChanged' },
        asked: [],
      })
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    })

    it('fills once on a website that the entry does not know, but not on another one than was named', async () => {
      const { website, visit } = await siteOf(LOGIN)
      const number = await start({ website: 'https://other.example', account: user })
      const page = await clickOn(await visit())
      expect(await fillEntry(number, 'https://other.example', 0, true)).toEqual({
        result: { state: 'pageChanged' },
        asked: [],
      })
      expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
      expect(await fillEntry(number, website, 0, true)).toMatchObject({
        result: { state: 'filled' },
      })
      expect(await valuesIn(page)).toEqual({ user, pass })
      expect(await app.eval(number => vaults.entries(number).value[0]!.websites.map(({ address }) => address), number)).toEqual(['https://other.example'])
      await app.eval(number => vaults.run(number, 'trash', [vaults.entries(number).value[0]!.id]), number)
      expect(await fillEntry(number, website, 0, true)).toEqual({
        result: { state: 'pageChanged' },
        asked: [],
      })
    })

    it('does not ask for the password if the page wants only the account', async () => {
      const { website, visit } = await siteOf('<input name=user autocomplete=username>')
      const number = await start({ website, account: user })
      const page = await clickOn(await visit())
      expect(await fillEntry(number, website)).toEqual({
        result: { state: 'filled' },
        asked: [],
      })
      expect(await valuesIn(page)).toEqual({ user })
    })
  })

  it('allows a website for an entry after its code was copied there', async () => {
    const { website, visit } = await siteOf(CODE)
    const number = await start({ website: 'https://other.example', kind: 'code' })
    const page = await visit()
    const site = await app.eval(async (number, url) => {
      const [entry] = vaults.entries(number).value
      const site = await modules.siteToRemember(entry!, url, true)
      await vaults.run(number, 'addWebsite', entry!.id, site!)
      return site
    }, number, `${website}/login?next=1`)
    expect(site).toBe(website)
    await press(page)
    await expect.poll(async () => (await valuesIn(page)).code).toMatch(/^\d{6}$/)
  })
})
