import type { Browser, Page, Site } from '@local/browser-tests'
import type { Asked, Checked } from './site-passkeys'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { ANY_SITE, launch } from '@local/browser-tests'
import { axe } from '@local/browser-tests/axe'
import { cutOff } from '@local/browser-tests/cut-off'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { answer, closePopup, give, goToSettings, openPopup, prepare, press, show, shows, text, unlockWith } from './daily-help'
import { ask, calm, choose, HTML, outcome, passkeyWindow, RELOAD } from './site-passkeys'
import { PASSWORD } from './vault-help'

// Passkeys of websites in the shipped extension, as a person uses them. The website checks every answer.

let profile: string
let browser: Browser
let site: Site
/** The full page */
let app: Page
let shop: Page
const opened: Page[] = []

const visit = (host = 'shop.example') => browser.page(site.url('/', host))

beforeAll(async () => {
  profile = mkdtempSync(path.join(tmpdir(), 'y3p-site-passkeys-'))
  await prepare(profile, ['Home', 'Work'], async (page) => {
    await page.eval(() => vaults.run(1, 'addEntries', [
      {
        kind: 'password',
        edits: [
          { type: 'name', value: 'My shop' },
          { type: 'account', value: 'alex' },
          { type: 'addWebsite', address: 'https://shop.example', subdomains: true },
          {
            type: 'password',
            value: modules.toUtf8('invented password'),
          },
        ],
      },
    ]))
  })
  browser = await launch({
    extension: 'shipped',
    chrome: 'current',
    profile,
    args: ANY_SITE,
  })
  site = await browser.site({ '/': HTML, '/reload': RELOAD, '/other': '<title>Other</title>' }, { secure: true })
})
beforeEach(async () => {
  if (shop)
    return
  app = await browser.page('vault.html#1')
  await unlockWith(app, PASSWORD)
  await shows(app, 'Passwords')
  await expect.poll(() => app.eval(async () => Object.keys(await chrome.storage.session.get('open-1')))).toContain('open-1')
  shop = await visit()
  await arm(shop)
})
afterEach(async () => {
  for (const page of opened.splice(0))
    await page.close()
})
afterAll(async () => {
  await browser?.close()
  rmSync(profile, { recursive: true, force: true })
})

/** Opening the popup puts y3p into the page. */
async function arm(page: Page): Promise<void> {
  const popup = await openPopup(browser, page)
  await expect.poll(() => page.eval(() => navigator.credentials.get.toString().includes('conditional'))).toBe(false)
  await closePopup(popup)
}

/** Asks, and does what the user does in the window. */
async function answered(type: 'get' | 'create', asked: Asked, use: (page: Page) => Promise<unknown>, page = shop): Promise<Checked | { error: string }> {
  const number = await ask(page, type, asked)
  const window = await passkeyWindow(browser)
  await use(window)
  const found = await outcome(page, number)
  await window.closed()
  return found
}
async function signed(asked: Asked, use: (page: Page) => Promise<unknown>, page = shop): Promise<Checked> {
  const found = await answered('get', asked, use, page)
  expect(found).not.toHaveProperty('error')
  return found as Checked
}
/** The actual width and height of the window depend on Chrome. */
async function readable(page: Page): Promise<void> {
  expect(await axe(page)).toEqual([])
  expect(await cutOff(page)).toEqual([])
}

/** The question of the window who the user is */
async function confirm(page: Page): Promise<void> {
  await shows(page, 'Confirm it’s you', '[role=dialog]')
  await shows(page, 'My shop', '[role=dialog]')
  await shows(page, 'alex', '[role=dialog]')
  await calm()
  await give(page)
}
const signIn = (page: Page) => choose(page, 'Sign in')
const known = () => shop.eval(() => Object.keys(globalThis.known))

describe('one passkey', () => {
  let id: string

  it('is saved before the website has it, with the name of the login', async () => {
    const found = await answered('create', { prf: 'one' }, async (page) => {
      await shows(page, 'Create a passkey')
      expect(await text(page, 'body')).toContain('shop.example')
      await calm()
      expect(await page.eval(() => document.querySelector<HTMLInputElement>('input')!.value)).toBe('My shop')
      await readable(page)
      await press(page, 'Create passkey')
    }) as Checked
    expect(found).toMatchObject({ isVerified: true, crossOrigin: false })
    expect(found.secret).toHaveLength(44)
    ;({ id } = found)
    await show(app, 'Passwords', 'My shop')
    await shows(app, 'Same account')
    expect(await app.eval(() => document.querySelectorAll('[role=row]').length)).toBe(2)
  })

  it('shows a website report for review and still signs with the same passkey', async () => {
    await shop.eval(credentialId => PublicKeyCredential.signalUnknownCredential({ rpId: location.hostname, credentialId }), id)
    const popup = await openPopup(browser, shop)
    await shows(popup, 'This site says it no longer accepts this passkey.', 'body')
    await shows(popup, 'My shop', 'body')
    await choose(popup, 'Close')
    await expect.poll(() => text(popup, 'body')).not.toContain('no longer accepts')
    await closePopup(popup)
    expect(await signed({}, signIn)).toMatchObject({ id })
  })

  it('shows changed account details and an empty accepted list without changing the vault', async () => {
    await shop.eval(async () => {
      const rpId = location.hostname
      const userId = new TextEncoder().encode('id of alex').toBase64({ alphabet: 'base64url', omitPadding: true })
      await PublicKeyCredential.signalCurrentUserDetails({
        rpId,
        userId,
        name: 'new-alex',
        displayName: 'New Alex',
      })
    })
    const popup = await openPopup(browser, shop)
    await shows(popup, 'This site reports different account details.', 'body')
    await shows(popup, 'new-alex', 'body')
    await choose(popup, 'Close')
    await expect.poll(() => text(popup, 'body')).not.toContain('new-alex')
    await closePopup(popup)
    await shop.eval(async () => {
      const rpId = location.hostname
      const userId = new TextEncoder().encode('id of alex').toBase64({ alphabet: 'base64url', omitPadding: true })
      await PublicKeyCredential.signalAllAcceptedCredentials({ rpId, userId, allAcceptedCredentialIds: [] })
    })
    const again = await openPopup(browser, shop)
    await shows(again, 'This site says it no longer accepts this passkey.', 'body')
    await choose(again, 'Close')
    await expect.poll(() => text(again, 'body')).not.toContain('no longer accepts')
    await closePopup(again)
  })

  it('signs in', async () => {
    expect(await signed({}, signIn)).toEqual({
      id,
      isVerified: true,
      secret: null,
      handle: 'id of alex',
      crossOrigin: false,
    })
    // The website names it.
    expect(await signed({
      ids: [id],
      verification: 'discouraged',
    }, signIn)).toMatchObject({ id, isVerified: false })
  })

  it('needs only the click while the vault is open, also if the website requires verification or a secret', async () => {
    const secrets = []
    for (const asked of [
      { verification: 'required' },
      { prf: 'one' },
      { prf: 'one', verification: 'discouraged' },
    ] as const) {
      const { isVerified, secret } = await signed(asked, signIn)
      expect(isVerified).toBe(true)
      secrets.push(secret)
    }
    expect(secrets[0]).toBeNull()
    expect(secrets[1]).toBeTruthy()
    expect(secrets[2]).toBe(secrets[1])
  })

  it('goes to nobody without a click in the window', async () => {
    expect(await answered('get', {}, page => choose(page, 'Cancel'))).toEqual({ error: 'NotAllowedError' })
    expect(await answered('get', {}, page => choose(page, 'Use browser or security key'))).toEqual({ error: 'browser' })
    expect(await answered('get', {}, async (page) => {
      await shows(page, 'Sign in with a passkey')
      await calm()
      await page.key('Escape')
    })).toEqual({ error: 'NotAllowedError' })
    expect(await answered('get', {}, page => page.close())).toEqual({ error: 'NotAllowedError' })
  })

  it('takes no click that was meant for the page', async () => {
    expect(await signed({}, async (page) => {
      const click = () => page.eval(() => {
        const button = Array.from(document.querySelectorAll('button')).find(({ textContent }) => textContent.trim() === 'Sign in')!
        const { x, y, width, height } = button.getBoundingClientRect()
        return { x: x + width / 2, y: y + height / 2 }
      })
      const press = async (clickCount: number) => {
        const point = await click()
        for (const type of ['mousePressed', 'mouseReleased']) {
          await page.send('Input.dispatchMouseEvent', {
            type,
            ...point,
            button: 'left',
            clickCount,
          })
        }
      }
      await calm()
      // It comes to the front again.
      await page.eval(() => void window.dispatchEvent(new Event('focus')))
      await press(1)
      await page.eval(() => Array.from(document.querySelectorAll('button')).find(({ textContent }) => textContent.trim() === 'Sign in')!.focus())
      await page.key('Enter')
      await calm()
      // The second half of a double click, and a key that is held down
      await press(2)
      await page.send('Input.dispatchKeyEvent', {
        type: 'keyDown',
        key: 'Enter',
        code: 'Enter',
        text: '\r',
        windowsVirtualKeyCode: 13,
        nativeVirtualKeyCode: 36,
        autoRepeat: true,
      })
      await page.send('Input.dispatchKeyEvent', {
        type: 'keyUp',
        key: 'Enter',
        code: 'Enter',
        windowsVirtualKeyCode: 13,
        nativeVirtualKeyCode: 36,
      })
      await calm()
      expect(await page.isOpen()).toBe(true)
      expect(await shop.eval(() => outcomes.at(-1))).toBeNull()
      await press(1)
    })).toMatchObject({ id })
  })

  it('takes a click as soon as the user wants it', async () => {
    const settings = await browser.page('vault.html#1')
    opened.push(settings)
    await shows(settings, 'Passwords')
    await goToSettings(settings, 'Advanced')
    async function wait(before: string, now: string) {
      await settings.send('Page.bringToFront')
      await shows(settings, before)
      await settings.click('main [role=combobox]')
      await press(settings, now)
      await shows(settings, now)
      await shop.send('Page.bringToFront')
    }
    await wait('0.5 seconds', '2 seconds')
    await signed({}, async (page) => {
      await shows(page, 'Sign in', 'body')
      await calm()
      await press(page, 'Sign in')
      await calm()
      expect(await page.isOpen()).toBe(true)
      await new Promise(resolve => setTimeout(resolve, 1500))
      await press(page, 'Sign in')
    })
    await wait('2 seconds', 'No delay')
    await signed({}, async (page) => {
      await shows(page, 'Sign in', 'body')
      expect(await page.eval(() => document.querySelectorAll('[aria-disabled=true], :disabled').length)).toBe(0)
      await press(page, 'Sign in')
    })
    await wait('No delay', '0.5 seconds')
  })

  it('is not made twice', async () => {
    const count = await app.eval(() => document.querySelectorAll('[role=row]').length)
    expect(await answered('create', {
      ids: [id],
    }, async (page) => {
      await shows(page, 'You already have a passkey here')
      await choose(page, 'Done')
    })).toEqual({ error: 'InvalidStateError' })
    expect(await app.eval(() => document.querySelectorAll('[role=row]').length)).toBe(count)
  })

  it('says when the time is over, or the page is gone', async () => {
    const number = await ask(shop, 'get')
    const late = await passkeyWindow(browser)
    await shows(late, 'Sign in with a passkey')
    await late.eval(() => {
      const { now } = Date
      Date.now = () => now() + 60 * 60_000
    })
    await shows(late, 'The request timed out')
    expect(await outcome(shop, number)).toEqual({ error: 'NotAllowedError' })
    await choose(late, 'Close')
    await late.closed()

    const page = await visit()
    opened.push(page)
    await arm(page)
    await ask(page, 'get')
    const left = await passkeyWindow(browser)
    await shows(left, 'Sign in with a passkey')
    await page.send('Page.navigate', {
      url: site.url('/other', 'shop.example'),
    })
    // The bridge says so itself if it still can, and the window is closed.
    await expect.poll(async () => !await left.isOpen() || (await text(left, 'body')).includes('The page has changed'), { timeout: 5000 }).toBe(true)
    if (await left.isOpen()) {
      await choose(left, 'Close')
      await left.closed()
    }
  })

  it('needs the password with the extra lock', async () => {
    await app.eval(() => void (location.hash = '#1'))
    const passkey = await app.eval(() => {
      const rows = Array.from(document.querySelectorAll('[role=row]'))
      return rows.findIndex(row => row.textContent.includes('Passkey'))
    })
    expect(passkey).toBeGreaterThanOrEqual(0)
    await app.eval(at => document.querySelectorAll('[role=row]')[at]!.querySelector('button')!.click(), passkey)
    await shows(app, 'shop.example', 'article')
    // Never the key
    expect(await text(app, 'article')).not.toContain('••••')
    await press(app, 'Add extra lock')
    await shows(app, 'Lock the password of this account too', 'body')
    await answer(app, 'Continue')
    await give(app)
    await expect.poll(() => app.eval(() => !document.querySelector('[role=dialog], [role=alertdialog]') || document.body.textContent.includes('Done'))).toBe(true)
    if (await app.eval(() => !!document.querySelector('[role=dialog], [role=alertdialog]')))
      await press(app, 'Done')
    expect(await signed({ verification: 'discouraged' }, async (page) => {
      await shows(page, 'Extra lock')
      await signIn(page)
      await confirm(page)
    })).toMatchObject({ id, isVerified: true })
    // Each time, also after a wrong password
    expect(await signed({ verification: 'required' }, async (page) => {
      await signIn(page)
      await shows(page, 'Confirm it’s you', 'body')
      await calm()
      await give(page, 'wrong')
      await shows(page, 'This is not the master password', 'body')
      expect(await page.isOpen()).toBe(true)
      await give(page)
    })).toMatchObject({ id, isVerified: true })
  })
})

describe('in the popup', () => {
  it('signs in where the page waits in its field', async () => {
    const page = await visit()
    opened.push(page)
    await arm(page)
    const number = await ask(page, 'get', { mediation: 'conditional' })
    const popup = await openPopup(browser, page)
    await shows(popup, 'Sign in with a passkey', 'body')
    await choose(popup, 'Sign in with a passkey')
    await confirm(popup)
    expect(await outcome(page, number)).toMatchObject({ isVerified: true, handle: 'id of alex' })
  })

  it('takes no click that was meant for what stood there before the request', async () => {
    const page = await visit()
    opened.push(page)
    await arm(page)
    const popup = await openPopup(browser, page)
    await shows(popup, 'Reload the page and try again')
    await calm()
    // As a click that is on its way while the button changes
    await popup.eval(() => {
      const observer = new MutationObserver(() => {
        const button = Array.from(document.querySelectorAll('button')).find(({ textContent }) => textContent.trim() === 'Sign in with a passkey')
        if (!button)
          return
        observer.disconnect()
        // Vue ignores one in the same millisecond.
        setTimeout(() => {
          button.click()
          document.body.dataset.clicked = ''
        }, 100)
      })
      observer.observe(document.body, { subtree: true, childList: true, characterData: true })
    })
    const number = await ask(page, 'get', { mediation: 'conditional', verification: 'required' })
    await expect.poll(() => popup.eval(() => 'clicked' in document.body.dataset)).toBe(true)
    await calm()
    expect(await popup.eval(() => !!document.querySelector('[role=dialog]'))).toBe(false)
    await choose(popup, 'Sign in with a passkey')
    await confirm(popup)
    expect(await outcome(page, number)).toMatchObject({ isVerified: true })
  })

  it('says what to do on the page', async () => {
    const page = await browser.page(site.url('/reload', 'shop.example'))
    opened.push(page)
    let popup = await openPopup(browser, page)
    await shows(popup, 'Press the passkey button on the website.')
    // It was there already: perhaps the page asked before.
    await closePopup(popup)
    popup = await openPopup(browser, page)
    await shows(popup, 'Reload the page and try again')
    const before = await page.eval(() => performance.timeOrigin)
    await choose(popup, 'Reload page')
    await expect.poll(() => page.eval(() => document.readyState === 'complete' && performance.timeOrigin).catch(() => false), { timeout: 15_000 }).toBeGreaterThan(before)
    if (await popup.isOpen())
      await closePopup(popup)
    expect(await answered('get', {}, page => choose(page, 'Cancel'), page)).toEqual({ error: 'NotAllowedError' })
    // On a page without one of its passkeys, it says nothing.
    const other = await visit('other.example')
    opened.push(other)
    popup = await openPopup(browser, other)
    await shows(popup, 'No codes in Home yet')
    await press(popup, 'Passwords')
    await shows(popup, 'My shop')
    expect(await text(popup, 'body')).not.toContain('Press the passkey button')
    await closePopup(popup)
  })
})

describe('more than one', () => {
  it('lets the user choose the account, also from two vaults', async () => {
    const work = await browser.page('vault.html#2')
    opened.push(work)
    await unlockWith(work, PASSWORD)
    await shows(work, 'Lock Work')
    await expect.poll(() => app.eval(async () => Object.keys(await chrome.storage.session.get('open-2')))).toContain('open-2')
    // Two vaults can take it. Home has the login of alex, but not of sam.
    const sam = await answered('create', { user: 'sam' }, async (page) => {
      await shows(page, 'Create a passkey')
      await shows(page, 'sam')
      await choose(page, 'Create passkey')
    }) as Checked
    expect(sam.isVerified).toBe(true)
    expect(await known()).toHaveLength(2)
    expect(await signed({}, async (page) => {
      await shows(page, 'Which account?')
      await readable(page)
      await choose(page, '\u2068sam\u2069')
      await signIn(page)
    })).toMatchObject({ id: sam.id, handle: 'id of sam' })
  })

  it('says that y3p keeps the earlier one', async () => {
    const before = await known()
    await answered('create', { user: 'sam' }, async (page) => {
      await shows(page, 'y3p keeps both passkeys')
      await choose(page, 'Create passkey')
    })
    expect(await known()).toHaveLength(before.length + 1)
  })
})

describe('a locked vault', () => {
  it('opens in the window, and that also says who the user is', async () => {
    for (const verification of ['required', 'discouraged'] as const) {
      await app.eval(() => chrome.storage.session.get(null).then(all => chrome.storage.session.remove(Object.keys(all).filter(name => name.startsWith('open-') || name.startsWith('own-')))))
      await expect.poll(() => text(app, 'body'), { timeout: 15_000 }).toContain('Master password')
      const found = await signed({ verification }, async (page) => {
        await shows(page, 'is asking for a passkey')
        await calm()
        await unlockWith(page, PASSWORD)
        await shows(page, 'Which account?')
        await choose(page, '\u2068alex\u2069')
        await signIn(page)
      })
      // Nobody has to type it twice.
      expect(found).toMatchObject({ isVerified: true, handle: 'id of alex' })
    }
  })

  it('keeps the request for the browser if nobody wants to unlock it', async () => {
    await app.eval(() => chrome.storage.session.get(null).then(all => chrome.storage.session.remove(Object.keys(all).filter(name => name.startsWith('open-') || name.startsWith('own-')))))
    await expect.poll(() => text(app, 'body'), { timeout: 15_000 }).toContain('Master password')
    expect(await answered('get', {}, page => choose(page, 'Use browser or security key'))).toEqual({ error: 'browser' })
  })
})
