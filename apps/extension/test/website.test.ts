import type { Browser, Page, Route } from '@local/browser-tests'
import { globSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { ANY_SITE, launch, tested } from '@local/browser-tests'
import { axe } from '@local/browser-tests/axe'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { closePopup, fill, openPopup, prepare, press, shows, text, unlockWith } from './daily-help'
import { choose, passkeyWindow } from './site-passkeys'
import { PASSWORD } from './vault-help'

// The pages under “Tests” of y3p.app, as they are built, with the shipped extension. Each test does what its page says.

const SITE = path.join(import.meta.dirname, '../../website/dist')
const TYPES: Record<string, string> = {
  '.css': 'text/css',
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript',
  '.json': 'application/json',
  '.svg': 'image/svg+xml',
  '.woff2': 'font/woff2',
}

/** With the policy that Cloudflare sends */
function routes(): Record<string, Route> {
  const policy = /Content-Security-Policy: (.*)/.exec(readFileSync(path.join(SITE, '_headers'), 'utf8'))![1]!
  return Object.fromEntries(globSync('{*.*,assets/**/*.*,tests/*.*,de/tests/*.*}', { cwd: SITE }).map((file) => {
    const address = `/${file.replaceAll(path.sep, '/').replace(/(?:index)?\.html$/, '')}`
    return [
      address,
      (_, response) => void response.writeHead(200, {
        'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream',
        'content-security-policy': policy,
      }).end(readFileSync(path.join(SITE, file))),
    ]
  }))
}

let profile: string
let browser: Browser
let page: Page

const says = (part: string) => shows(page, part, '.test [role=status]')
const valueOf = (selector: string) => page.eval(selector => document.querySelector<HTMLInputElement>(selector)!.value, selector)

beforeEach(async () => {
  profile = mkdtempSync(path.join(tmpdir(), 'y3p-website-'))
  await prepare(profile, ['Home'])
  browser = await launch({
    extension: 'shipped',
    chrome: tested,
    profile,
    args: ANY_SITE,
  })
})
afterEach(async () => {
  await browser.close()
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
})

/** Of VitePress: the name of its button for searching lacks the keys that stand on it. */
const wrong = async () => (await axe(page)).filter(found => !found.includes('DocSearch'))

async function open(name: string): Promise<void> {
  const site = await browser.site(routes(), { secure: true })
  page = await browser.page(site.url('/', 'y3p.app'))
  // As a visitor does. So nothing of these pages comes from the server with its HTML: what is there also works.
  for (const [address, link] of [
    ['/tests/', 'header a[href="/tests/"]'],
    [`/tests/${name}`, `main .tests a[href="./${name}"]`],
  ] as const) {
    await expect.poll(() => page.eval((address, link) => {
      if (location.pathname === address)
        return true
      document.querySelector<HTMLAnchorElement>(link)?.click()
      return false
    }, address, link), { timeout: 15_000 }).toBe(true)
  }
  await expect.poll(() => page.eval(() => !!document.querySelector('.test button:not(:disabled)')), { timeout: 15_000 }).toBe(true)
}
async function unlocked(): Promise<Page> {
  const popup = await openPopup(browser, page)
  await unlockWith(popup, PASSWORD)
  await shows(popup, 'Home', 'body')
  return popup
}

it('scans the code and fills it in with the popup, the shortcut and the quick button', async () => {
  await open('code')
  await page.eval(() => document.querySelector('.qr')!.scrollIntoView({ block: 'center' }))
  const popup = await unlocked()
  await press(popup, 'Scan this page')
  const host = await page.eval(() => location.host)
  await press(popup, `Allow filling on ${host}`)
  await press(popup, 'Save')
  await shows(popup, 'y3p test', '[role=row]')
  await closePopup(popup)

  const again = await openPopup(browser, page)
  await press(again, `Fill on ${host}: y3p test, alex`)
  await says('That’s the right code.')
  if (await again.isOpen())
    await closePopup(again)

  await press(page, 'Try the next way')
  expect(await valueOf('#test-code')).toBe('')
  await page.key('F', { alt: true, shift: true })
  await says('That’s the right code.')

  await press(page, 'Try the next way')
  await page.click('#test-code')
  await expect.poll(() => page.eval(() => !!document.querySelector('html > div'))).toBe(true)
  await page.click('html > div')
  const quick = await browser.popup()
  await shows(quick, 'y3p test', '[role=row]')
  await quick.click('[role=row] b')
  await says('You’ve done all three steps.')
  if (await quick.isOpen())
    await quick.close()

  // The same key after a reload, and another one if the user wants it.
  const keyOf = (tab: Page) => tab.eval(() => document.querySelector('.test dd:last-of-type')?.textContent)
  const key = await keyOf(page)
  await page.eval(() => void Object.assign(globalThis, { isOld: true }))
  await page.send('Page.reload')
  await expect.poll(() => page.eval(() => !('isOld' in globalThis)), { timeout: 15_000 }).toBe(true)
  await expect.poll(() => keyOf(page), { timeout: 15_000 }).toBe(key)
  // Of these, at most three are right now.
  for (const digit of '0123') {
    await fill(page, 'Code', digit.repeat(6))
    if (!(await text(page, '.test [role=status]')).includes('right'))
      break
  }
  await says('doesn’t match')
  const other = await browser.page(await page.eval(() => location.href))
  await expect.poll(() => keyOf(other), { timeout: 15_000 }).toBe(key)
  await page.send('Page.bringToFront')
  // At an edge it can be under the header, or outside once the page gets smaller.
  await page.eval(() => document.querySelector('.test summary')!.scrollIntoView({ block: 'center' }))
  await page.click('.test summary')
  await press(page, 'Make a new QR code')
  const renewed = await keyOf(page)
  expect(renewed).not.toBe(key)
  await expect.poll(() => keyOf(other)).toBe(renewed)
  expect(await wrong()).toEqual([])
})

it('generates a password and fills in both fields', async () => {
  await open('password')
  await closePopup(await unlocked())
  await expect.poll(() => page.eval(() => document.hasFocus())).toBe(true)
  await page.click('#test-password')
  await expect.poll(() => page.eval(() => !!document.querySelector('html > div'))).toBe(true)
  await page.click('html > div')
  const popup = await browser.popup()
  await press(popup, 'Generate a password')
  await press(popup, 'Use this password')
  await expect.poll(() => popup.eval(() => !document.querySelector('[role=dialog]') && !!document.querySelector<HTMLInputElement>('#entry-secret')?.value)).toBe(true)
  const made = await popup.eval(() => document.querySelector<HTMLInputElement>('#entry-secret')!.value)
  await fill(popup, 'Account', 'alex')
  await press(popup, 'Save')
  await shows(popup, 'y3p.app', '[role=row]')
  await popup.click('[role=row] b')
  await expect.poll(() => valueOf('#test-password')).toBe(made)
  if (await popup.isOpen())
    await closePopup(popup)
  expect(await valueOf('#test-account')).toBe('alex')
  await press(page, 'Check')
  await says('Both fields are filled in.')
  await press(page, 'Empty the fields')
  await press(page, 'Check')
  await says('Fill in both fields first.')

  await page.click('#test-account')
  await page.type('alex.second')
  await page.click('#test-password')
  await page.type('another invented one')
  const saving = await openPopup(browser, page)
  await press(saving, 'Save the login on this page')
  await expect.poll(() => saving.eval(() => document.querySelector<HTMLInputElement>('#entry-secret')?.value)).toBe('another invented one')
  await press(saving, 'Save')
  await shows(saving, 'alex.second', '[role=row]')
  await closePopup(saving)
  expect(await wrong()).toEqual([])
})

it('creates a passkey and signs in with it', async () => {
  await open('passkey')
  await closePopup(await unlocked())
  await press(page, 'Create a passkey')
  await choose(await passkeyWindow(browser), 'Create passkey')
  await says('y3p has it.')
  await press(page, 'Sign in with the passkey')
  await choose(await passkeyWindow(browser), 'Sign in')
  await says('You’re signed in as alex.')
  await says('The answer also says that you were verified.')
  await press(page, 'Start over')
  await press(page, 'Create a passkey')
  await press(page, 'Cancel')
  await says('This page got no passkey.')
  expect(await wrong()).toEqual([])
})
