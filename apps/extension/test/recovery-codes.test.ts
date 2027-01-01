import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { answer, closed, DIALOG, fill, give, nav, press, shows, text } from './daily-help'
import { create, openApp } from './vault-help'

// The recovery codes of a website in an entry, as a person uses them. All of them are invented.

let browser: Browser
let app: Page
let page: Page
let site: Page

beforeAll(async () => {
  browser = await launch({ extension: 'test', chrome: 'current' })
  app = await openApp(browser)
  await create(app, 'Home')
  const { url } = await browser.site({ '/': 'A page' })
  await browser.send('Browser.grantPermissions', {
    origin: url('').replace(/\/$/, ''),
    permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'],
  })
  site = await browser.page(url('/'))
  await site.send('Emulation.setFocusEmulationEnabled', { enabled: true })
  page = await browser.page('vault.html#1')
})
afterAll(() => browser?.close())

const lacks = (part: string, selector = 'article') => expect.poll(() => text(page, selector), { timeout: 15_000 }).not.toContain(part)
const typed = () => page.eval(() => document.querySelector<HTMLTextAreaElement>('#entry-recoveryCodes')!.value)
function marks() {
  return page.eval(() => Array.from(document.querySelectorAll('article li'), line => [
    line.querySelector('[data-secret]')!.textContent,
    line.querySelector('[role=checkbox]')!.ariaChecked,
  ]))
}
const saved = () => app.eval(async () => vaults.entries(1).value.find(({ name }) => name === 'Forum'))

it('are added from a copied list, which changes only with a click', async () => {
  await nav(page, 'Passwords')
  await press(page, 'Add a password')
  await fill(page, 'Name', 'Forum')
  await fill(page, 'Password', 'invented password')
  await press(page, 'Add recovery codes')
  const list = '1. kx4pd-91mzt  3. 8vbta-3yjgs\n2. 1234 5678'
  await fill(page, 'Recovery codes', list)
  expect(await typed()).toBe(list)
  await press(page, 'Remove numbers and split columns')
  await expect.poll(typed).toBe('kx4pd-91mzt\n8vbta-3yjgs\n1234 5678')
  await press(page, 'Undo')
  await expect.poll(typed).toBe(list)
  await press(page, 'Remove numbers and split columns')
  await press(page, 'Save')
  await shows(page, 'Forum', 'article')
  await expect.poll(saved).toMatchObject({ hasRecoveryCodes: true })
  expect(await text(page, 'article')).not.toContain('kx4pd')
})

it('are shown, copied one by one, and marked as used', async () => {
  await press(page, 'Show recovery codes')
  await shows(page, '3 codes left', 'article')
  await press(page, 'Copy 1234 5678')
  await shows(page, 'Code copied', '[data-toasts]')
  await site.send('Page.bringToFront')
  expect(await site.eval(() => navigator.clipboard.readText())).toBe('1234 5678')
  await page.send('Page.bringToFront')
  await press(page, 'Used: 1234 5678')
  await shows(page, '2 codes left', 'article')
  await press(page, 'Used: kx4pd-91mzt')
  await shows(page, '1 code left', 'article')
  await press(page, 'Used: kx4pd-91mzt')
  await shows(page, '2 codes left', 'article')
  await press(page, 'Hide recovery codes')
  await lacks('kx4pd')
  await press(page, 'Show recovery codes')
  await expect.poll(marks, { timeout: 15_000 }).toEqual([
    ['kx4pd-91mzt', 'false'],
    ['8vbta-3yjgs', 'false'],
    ['1234 5678', 'true'],
  ])
})

it('keep their marks when the list is edited', async () => {
  await press(page, 'Edit')
  await press(page, 'Show recovery codes')
  await fill(page, 'Recovery codes', '1234 5678\nnew-code')
  await press(page, 'Save')
  await shows(page, 'Forum', 'article')
  await press(page, 'Show recovery codes')
  await expect.poll(marks, { timeout: 15_000 }).toEqual([
    ['1234 5678', 'true'],
    ['new-code', 'false'],
  ])
  await press(page, 'Earlier versions')
  await shows(page, 'Recovery codes', 'main')
  await press(page, 'Close')
})

it('have the extra lock too, but can be marked without it', async () => {
  await press(page, 'Add extra lock')
  await answer(page, 'Continue')
  await give(page)
  await closed(page)
  await expect.poll(saved, { timeout: 15_000 }).toMatchObject({
    partlyLocked: false,
    sealed: expect.arrayContaining(['siteRecoveryCodes']),
  })
  await lacks('new-code')
  await press(page, 'Show recovery codes')
  await give(page)
  await shows(page, '1 code left', 'article')
  await press(page, 'Used: new-code')
  await shows(page, 'All codes are used', 'article')
  // To take it back, the list is written again.
  await press(page, 'Used: new-code')
  await shows(page, 'has the extra lock', DIALOG)
  await give(page)
  await closed(page)
  await press(page, 'Show recovery codes')
  await give(page)
  await shows(page, '1 code left', 'article')
})
