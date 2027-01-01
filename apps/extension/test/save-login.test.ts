import type { Browser, Page, Route, Site } from '@local/browser-tests'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { ANY_SITE, launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { readLogin } from '../src/fill/login'
import { closePopup, goToSettings, openPopup, prepare, press, rest, shows, text, unlockWith } from './daily-help'
import { PASSWORD, stopBackground } from './vault-help'

// Saving the login that somebody types on a website, with the shipped build. All logins are invented.

const USER = '<input id=user autocomplete=username>'
const PASS = '<input id=pass type=password autocomplete=current-password>'
const NEW = '<input id=new type=password autocomplete=new-password><input id=again type=password autocomplete=new-password>'
const form = (fields: string, to: string) => `<form method=post action="${to}">${fields}<button id=go>Go</button></form>`
const routes: Record<string, Route> = {
  '/login': form(USER + PASS, '/home'),
  '/wrong': form(USER + PASS, '/login'),
  '/home': '<p>Welcome</p>',
  '/second': form(`<input hidden name=who autocomplete=username value="alex@example.com">${PASS}`, '/home'),
  '/sign-up': form(USER + NEW, '/home'),
  '/change': form(PASS + NEW, '/home'),
  '/alone': `<div id=all>${USER + PASS}<button id=go>Go</button></div><script>go.onclick = () => history.pushState(null, '', '/home') || setTimeout(() => all.replaceWith('Welcome'), 300)</script>`,
  '/inside': `${form(`${USER}<my-password></my-password>`, '/home')}<script>customElements.define('my-password', class extends HTMLElement {
    connectedCallback() { this.attachShadow({ mode: 'open' }).innerHTML = '<input type=password>' }
  })</script>`,
  '/rejects': `${form(USER + PASS, '/home')}<script>document.forms[0].onsubmit = (event) => {
    event.preventDefault()
    pass.value = ''
  }</script>`,
  '/code': form('<input id=code type=password autocomplete=one-time-code>', '/home'),
  '/adds-code': `${form(USER + PASS, '/home')}<script>document.forms[0].addEventListener('submit', (event) => {
    event.preventDefault()
    document.forms[0].insertAdjacentHTML('beforeend', '<input autocomplete=one-time-code>')
    document.querySelector('[type=password]').value = ''
  }, { once: true })</script>`,
  '/to-code': form(USER + PASS, '/code'),
  '/inner': form(USER + PASS, '/home'),
}

let browser: Browser
let profile: string
let settings: Page
let site: Site
let page: Page | undefined

beforeAll(async () => {
  profile = mkdtempSync(path.join(tmpdir(), 'y3p-save-'))
  await prepare(profile, ['Home'])
  browser = await launch({
    extension: 'shipped',
    chrome: 'current',
    profile,
    args: ANY_SITE,
    hosts: ['https://*/*', 'http://localhost/*'],
  })
  site = await browser.site(routes, { secure: true })
  settings = await browser.page('vault.html#1')
})
afterEach(async () => {
  if (await page?.isOpen())
    await page!.close()
  page = undefined
})
afterAll(async () => {
  await browser?.close()
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
})

const runs = () => settings.eval(async () => (await chrome.scripting.getRegisteredContentScripts()).some(({ id }) => id === 'save-login'))

it('comes with the always-on access', async () => {
  await unlockWith(settings, PASSWORD)
  await goToSettings(settings, 'Filling')
  await shows(settings, 'Offer to save logins')
  await press(settings, 'Enable always-on site access')
  await expect.poll(runs).toBe(true)
  // Its button would stand where the bar does.
  await press(settings, 'Show input field quick button')
})

/** Each test has a website of its own, as "Not now" counts for all of it. */
async function visit(host: string, path: string): Promise<Page> {
  page = await browser.page(site.url(path, host))
  return page
}
async function type(page: Page, values: Record<string, string>): Promise<void> {
  for (const [field, value] of Object.entries(values)) {
    await page.click(`#${field}`)
    await page.type(value)
  }
}
const BAR = 'html > div'
const hasBar = (page: Page) => page.eval(selector => !!document.querySelector(selector), BAR)
const offers = (page: Page) => expect.poll(() => hasBar(page), { timeout: 15_000 }).toBe(true)
/** Long enough for the bar of a page that has loaded */
async function offersNothing(page: Page): Promise<void> {
  await new Promise(resolve => setTimeout(resolve, 1500))
  expect(await hasBar(page)).toBe(false)
}
/** Nothing reaches into the bar, so this clicks on a place: the buttons stand at its lower edge. */
async function inBar(page: Page, button: 'save' | 'notNow'): Promise<void> {
  // Its text comes a moment later, and moves them.
  await rest(page)
  const { left, bottom } = await page.eval((selector) => {
    const { left, bottom } = document.querySelector(selector)!.getBoundingClientRect()
    return { left, bottom }
  }, BAR)
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', {
      type,
      x: left + (button === 'save'
        ? 36
        : 130),
      y: bottom - 32,
      button: 'left',
      clickCount: 1,
    })
  }
}
const at = (page: Page, path: string) => expect.poll(() => page.eval(() => document.readyState === 'complete' && location.pathname), { timeout: 15_000 }).toBe(path)
const values = (popup: Page) => popup.eval(() => ['name', 'account', 'secret'].map(field => document.querySelector<HTMLInputElement>(`#entry-${field}`)?.value))
async function save(popup: Page): Promise<void> {
  await press(popup, 'Save')
  await expect.poll(() => popup.eval(() => !document.querySelector('#entry-secret')), { timeout: 15_000 }).toBe(true)
}
/** Saves a login as somebody does, for what comes after it. */
async function saved(host: string, password: string): Promise<void> {
  const page = await visit(host, '/login')
  await type(page, { user: 'alex@example.com', pass: password })
  await page.click('#go')
  await offers(page)
  await inBar(page, 'save')
  const popup = await browser.popup()
  await expect.poll(() => values(popup), { timeout: 15_000 }).toEqual([host, 'alex@example.com', password])
  await save(popup)
  await closePopup(popup)
  await page.close()
}

describe('readLogin', () => {
  const of = (type: string, value: string, autocomplete = '') => `<input type=${type} value="${value}" autocomplete="${autocomplete}">`
  it.each<[string, string, object | null]>([
    [
      'a login',
      of('text', 'alex') + of('password', 'one'),
      { account: 'alex', password: 'one', isNew: false },
    ],
    [
      'the marked account',
      of('email', 'a@b.example', 'username') + of('text', 'x') + of('password', 'one'),
      { account: 'a@b.example', password: 'one', isNew: false },
    ],
    [
      'an email among names',
      of('email', 'a@b.example') + of('text', 'Alex') + of('text', 'Smith') + of('password', 'one'),
      { account: 'a@b.example', password: 'one', isNew: false },
    ],
    [
      'no account from several',
      of('text', 'Alex') + of('text', 'Smith') + of('password', 'one'),
      { account: null, password: 'one', isNew: false },
    ],
    [
      'a hidden account',
      of('hidden', 'alex', 'username') + of('hidden', 'x') + of('password', 'one'),
      { account: 'alex', password: 'one', isNew: false },
    ],
    [
      'no shown password as the account',
      of('email', '') + of('text', 'one') + of('password', 'one'),
      { account: null, password: 'one', isNew: false },
    ],
    [
      'no shown old password as the account',
      of('text', 'old') + of('password', 'one') + of('password', 'one'),
      { account: null, password: 'one', isNew: true },
    ],
    [
      'no account',
      of('password', 'one'),
      { account: null, password: 'one', isNew: false },
    ],
    [
      'no account from a search',
      `<form>${of('search', 'shoes')}</form><form>${of('password', 'one')}</form>`,
      { account: null, password: 'one', isNew: false },
    ],
    [
      'a new account',
      of('text', 'alex', 'username') + of('password', 'one') + of('password', 'one'),
      { account: 'alex', password: 'one', isNew: true },
    ],
    [
      'a change',
      of('password', 'old') + of('password', 'one') + of('password', 'one'),
      { account: null, password: 'one', isNew: true },
    ],
    [
      'a marked change',
      of('password', 'old', 'current-password') + of('password', 'one', 'new-password'),
      { account: null, password: 'one', isNew: true },
    ],
    ['two different ones', of('password', 'one') + of('password', 'two'), null],
    ['a password that was not repeated', of('password', 'old') + of('password', 'one') + of('password', 'two'), null],
    ['a payment card', of('text', '4111', 'cc-number') + of('password', '123', 'cc-csc'), null],
    [
      'a one-time code',
      of('password', '123456', 'one-time-code'),
      null,
    ],
    [
      'one that the page shows',
      of('text', 'alex') + of('text', 'one', 'current-password'),
      { account: 'alex', password: 'one', isNew: false },
    ],
    ['a hidden field', `<div style="display:none">${of('password', 'one')}</div>`, null],
    [
      'one that is too long',
      of('password', 'x'.repeat(1001)),
      null,
    ],
    ['nothing', of('text', 'alex') + of('password', ''), null],
  ])('reads %s', async (_, fields, login) => {
    page = await browser.page('about:blank')
    await page.eval(fields => document.body.innerHTML = fields, fields)
    expect(await page.eval(readLogin, false, null)).toMatchObject({ login, isTyped: !!login })
    expect(await page.eval(readLogin, true, null)).toMatchObject({ login: null, isTyped: !!login })
  })
})

describe('with an open vault', () => {
  it('saves a login, knows it, and updates its password', async () => {
    await saved('first.example', 'invented 1')

    let page = await visit('first.example', '/login')
    await type(page, { user: 'Alex@example.com', pass: 'invented 1' })
    await page.click('#go')
    await at(page, '/home')
    await offersNothing(page)
    await page.close()

    page = await visit('first.example', '/change')
    await type(page, { pass: 'invented 1', new: 'invented 2', again: 'invented 2' })
    await page.click('#go')
    await offers(page)
    await inBar(page, 'save')
    const popup = await browser.popup()
    await press(popup, 'Update first.example · alex@example.com')
    await expect.poll(() => values(popup), { timeout: 15_000 }).toEqual(['first.example', 'alex@example.com', 'invented 2'])
    await save(popup)
    expect(await hasBar(page)).toBe(false)
    await closePopup(popup)
  })

  it('saves one that was typed in two steps', async () => {
    const page = await visit('steps.example', '/second')
    await type(page, { pass: 'invented' })
    await page.key('Enter')
    await offers(page)
    await inBar(page, 'save')
    const popup = await browser.popup()
    await expect.poll(() => values(popup), { timeout: 15_000 }).toEqual(['steps.example', 'alex@example.com', 'invented'])
    await closePopup(popup)
  })

  it('saves a new account', async () => {
    const page = await visit('new.example', '/sign-up')
    await type(page, { user: 'alex', new: 'invented', again: 'invented' })
    await page.click('#go')
    await offers(page)
  })

  it('offers it when a page signs in without loading another one', async () => {
    const page = await visit('alone.example', '/alone')
    await type(page, { user: 'alex', pass: 'invented' })
    await page.click('#go')
    await offers(page)
  })

  it('offers nothing after a failed try, and then the right one', async () => {
    const page = await visit('failed.example', '/wrong')
    await type(page, { user: 'alex', pass: 'wrong' })
    await page.click('#go')
    await at(page, '/login')
    await offersNothing(page)
    await page.send('Page.navigate', {
      url: site.url('/home', 'failed.example'),
    })
    await at(page, '/home')
    await offersNothing(page)
    await page.send('Page.navigate', {
      url: site.url('/login', 'failed.example'),
    })
    await at(page, '/login')
    await type(page, { user: 'alex', pass: 'right' })
    await page.click('#go')
    await offers(page)
    await inBar(page, 'save')
    const popup = await browser.popup()
    await expect.poll(() => values(popup), { timeout: 15_000 }).toEqual(['failed.example', 'alex', 'right'])
    await closePopup(popup)
  })

  it('forgets what a page rejects without loading another one', async () => {
    const page = await visit('rejects.example', '/rejects')
    await type(page, { user: 'alex', pass: 'wrong' })
    await page.click('#go')
    await new Promise(resolve => setTimeout(resolve, 6000))
    await page.send('Page.navigate', {
      url: site.url('/home', 'rejects.example'),
    })
    await at(page, '/home')
    await offersNothing(page)
  })

  it('keeps it while the website asks for a code', async () => {
    const page = await visit('code.example', '/to-code')
    await type(page, { user: 'alex', pass: 'invented' })
    await page.click('#go')
    await at(page, '/code')
    await offers(page)
  })

  it('keeps it while the same form also asks for a code', async () => {
    const page = await visit('adds-code.example', '/adds-code')
    await type(page, { user: 'alex', pass: 'invented' })
    await page.click('#go')
    await new Promise(resolve => setTimeout(resolve, 6000))
    await page.send('Page.navigate', {
      url: site.url('/home', 'adds-code.example'),
    })
    await at(page, '/home')
    await offers(page)
  })

  it('asks no more on a website after "Not now"', async () => {
    for (const isAsked of [true, false]) {
      const page = await visit('never.example', '/login')
      await type(page, { user: 'alex', pass: 'invented' })
      await page.click('#go')
      await at(page, '/home')
      if (isAsked) {
        await offers(page)
        await inBar(page, 'notNow')
        await expect.poll(() => hasBar(page)).toBe(false)
      }
      else {
        await offersNothing(page)
      }
      await page.close()
    }
  })

  it('reads nothing that only a page does, and nothing in a frame', async () => {
    const page = await visit('tricks.example', '/login')
    await page.eval(() => {
      document.querySelector<HTMLInputElement>('#user')!.value = 'alex'
      document.querySelector<HTMLInputElement>('#pass')!.value = 'invented'
      const form = document.querySelector('form')!
      form.addEventListener('submit', event => event.preventDefault())
      form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }))
      document.querySelector('#pass')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
      postMessage({ saveLogin: 'offer', isNew: true }, '*')
      form.remove()
    })
    await offersNothing(page)
    await page.eval((url) => {
      document.body.innerHTML = `<iframe src="${url}" width=600 height=300></iframe>`
    }, site.url('/inner', 'other.example'))
    await rest(page)
    await page.click('iframe')
    await page.key('Tab')
    await page.type('invented')
    await page.key('Enter')
    await offersNothing(page)
  })

  it('offers it on another website that the sign-in leads to, and leaves it when the browser stops the background worker', async () => {
    const page = await visit('left.example', '/login')
    await type(page, { user: 'alex', pass: 'invented' })
    await page.click('#go')
    await offers(page)
    await page.send('Page.navigate', {
      url: site.url('/home', 'elsewhere.example'),
    })
    await at(page, '/home')
    await offers(page)
    await inBar(page, 'save')
    const popup = await browser.popup()
    await expect.poll(() => values(popup), { timeout: 15_000 }).toEqual(['left.example', 'alex', 'invented'])
    await closePopup(popup)
    await page.close()

    const stopped = await visit('stopped.example', '/login')
    await type(stopped, { user: 'alex', pass: 'invented' })
    await stopped.click('#go')
    await offers(stopped)
    await stopBackground(browser)
    await expect.poll(() => hasBar(stopped)).toBe(false)
  })

  it('reads fields inside of an element of the page', async () => {
    const page = await visit('inside.example', '/inside')
    await type(page, { user: 'alex' })
    await page.click('my-password')
    await page.type('invented')
    await page.click('#go')
    await offers(page)
    await inBar(page, 'save')
    const popup = await browser.popup()
    await expect.poll(() => values(popup), { timeout: 15_000 }).toEqual(['inside.example', 'alex', 'invented'])
    await closePopup(popup)
  })

  it('reads what is typed on the page after a click in the popup', async () => {
    const page = await visit('by-hand.example', '/login')
    await type(page, { user: 'alex', pass: 'invented' })
    const popup = await openPopup(browser, page)
    await press(popup, 'Save the login on this page')
    await expect.poll(() => values(popup), { timeout: 15_000 }).toEqual(['by-hand.example', 'alex', 'invented'])
    await save(popup)
    await closePopup(popup)
  })
})

it('offers it while all vaults are locked, and forgets it when one gets locked', async () => {
  const waits = await visit('before.example', '/login')
  await type(waits, { user: 'alex', pass: 'invented' })
  await waits.click('#go')
  await offers(waits)
  await settings.send('Page.bringToFront')
  await press(settings, 'Lock Home')
  await expect.poll(() => hasBar(waits)).toBe(false)
  await waits.close()

  const page = await visit('locked.example', '/login')
  await type(page, { user: 'alex', pass: 'invented' })
  await page.click('#go')
  await offers(page)
  await inBar(page, 'save')
  const popup = await browser.popup()
  await shows(popup, 'Unlock a vault to save it.')
  await unlockWith(popup, PASSWORD)
  await expect.poll(() => values(popup), { timeout: 15_000 }).toEqual(['locked.example', 'alex', 'invented'])
  await save(popup)
  await closePopup(popup)
})

it('ends in every page when the user turns it off', async () => {
  const page = await visit('off.example', '/login')
  await type(page, { user: 'alex', pass: 'invented' })
  await page.click('#go')
  await offers(page)
  await goToSettings(settings, 'Filling')
  await press(settings, 'Offer to save logins')
  await expect.poll(runs).toBe(false)
  await expect.poll(() => hasBar(page)).toBe(false)
  const popup = await openPopup(browser, page)
  await shows(popup, 'Home')
  await rest(popup)
  expect(await text(popup)).not.toContain('Save this login?')
  await closePopup(popup)
})
