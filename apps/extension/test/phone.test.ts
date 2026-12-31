import type { Browser, Page } from '@local/browser-tests'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { answer, closed, DIALOG, fill, hasTitle, placeOf, prepare, press, shows, text } from './daily-help'
import { PASSWORD } from './vault-help'

// The shipped full page as on a phone: narrow, with a finger, and with the back button of the browser.

let browser: Browser
let page: Page
let profile: string
beforeAll(async () => {
  profile = mkdtempSync(path.join(tmpdir(), 'y3p-phone-'))
  await prepare(profile, ['Personal'])
  browser = await launch({ extension: 'shipped', chrome: 'current', profile })
  page = await browser.page('vault.html')
  await page.send('Emulation.setDeviceMetricsOverride', {
    width: 390,
    height: 844,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true })
})
afterAll(async () => {
  await browser?.close()
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
})

async function tap(selector: string): Promise<void> {
  await expect.poll(() => page.eval(selector => !!document.querySelector(selector)?.checkVisibility(), selector), { message: selector }).toBe(true)
  const touchPoints = [
    await page.eval((selector) => {
      const element = document.querySelector(selector)!
      element.scrollIntoView({ block: 'nearest' })
      const { x, y, width, height } = element.getBoundingClientRect()
      return { x: x + width / 2, y: y + height / 2 }
    }, selector),
  ]
  await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints })
  await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
}
const entries = async () => await page.send('Page.getNavigationHistory') as { currentIndex: number, entries: { id: number }[] }
/** As the button of the browser does it */
async function goBack(): Promise<void> {
  const { currentIndex, entries: all } = await entries()
  await page.send('Page.navigateToHistoryEntry', { entryId: all[currentIndex - 1]!.id })
}
const hasList = () => expect.poll(() => page.eval(() => !!document.querySelector('[type=search]')?.checkVisibility()), { timeout: 15_000 }).toBe(true)
const value = (id: string) => page.eval(id => (document.getElementById(id) as HTMLInputElement | null)?.value, id)
const OPEN = '[data-open]'
const ROW = '[role=row] button'

it('unlocks, and adds a code', async () => {
  await hasTitle(page, 'Unlock')
  await fill(page, 'Master password', PASSWORD)
  await tap('[type=submit]')
  await shows(page, 'No codes in Personal yet')
  await press(page, 'Add a code')
  await fill(page, 'Name', 'GitHub')
  await fill(page, 'Setup key', 'JBSWY3DPEHPK3PXP')
  await press(page, 'Save')
  await shows(page, 'GitHub', 'article')
  expect(await placeOf(page)).toMatch(/^#1\/[0-9a-f]{32}$/)
  await goBack()
  await hasList()
  await expect.poll(() => placeOf(page)).toBe('#1')
})

it('copies with a tap, and opens the entry with its own button', async () => {
  await tap(ROW)
  await shows(page, 'Code copied', '[role=grid]')
  expect(await placeOf(page)).toBe('#1')
  await tap(OPEN)
  await shows(page, 'GitHub', 'article')
  expect(await page.eval(() => document.querySelector('[type=search]')!.checkVisibility())).toBe(false)
})

it('goes back out of a form only after asking', async () => {
  const { currentIndex } = await entries()
  await press(page, 'Edit')
  await expect.poll(() => value('entry-name')).toBe('GitHub')
  await fill(page, 'Name', 'GitHub at work')
  await goBack()
  await shows(page, 'Save your changes?', DIALOG)
  // The same button closes the question, and the form stays.
  await goBack()
  await closed(page)
  expect(await value('entry-name')).toBe('GitHub at work')
  expect((await entries()).currentIndex).toBe(currentIndex)

  await goBack()
  await answer(page, 'Save')
  await shows(page, 'GitHub at work', 'article')
  await goBack()
  await hasList()
  await shows(page, 'GitHub at work', '[role=grid]')
})

it('goes back from the trash, the settings and a page of their own', async () => {
  for (const name of ['Trash', 'Settings']) {
    await press(page, name)
    await press(page, 'Back')
    await hasList()
    await press(page, name)
    await shows(page, name === 'Trash'
      ? 'The trash is empty'
      : 'Language')
    await goBack()
    await hasList()
  }
  await press(page, 'QR code or link')
  await hasTitle(page, 'Scan a QR code')
  await goBack()
  await hasTitle(page, 'Where do you import from?')
  await goBack()
  await hasList()
  // Nothing is left that the next one would have to get through.
  await expect.poll(async () => page.eval(() => history.state.isAway)).toBe(false)
})

it('leaves an entry open when it locks, and nothing of it on the screen', async () => {
  await tap(OPEN)
  await shows(page, 'GitHub at work', 'article')
  await press(page, 'Lock Personal')
  await hasTitle(page, 'Unlock')
  expect(await text(page)).not.toContain('GitHub')
  await fill(page, 'Master password', PASSWORD)
  await page.key('Enter')
  await shows(page, 'GitHub at work', 'article')
  await goBack()
  await hasList()
})

it('goes back from the question about an entry with the extra lock', async () => {
  await tap(OPEN)
  await press(page, 'Add extra lock')
  await answer(page, 'Continue')
  await fill(page, 'Master password of Personal', PASSWORD)
  await page.key('Enter')
  await shows(page, 'Remove extra lock', 'article')
  await closed(page)
  await press(page, 'Show')
  await shows(page, 'has the extra lock', DIALOG)
  await goBack()
  await closed(page)
  await shows(page, 'GitHub', 'article')
  await goBack()
  await hasList()
})

it('shows both beside each other as soon as there is room', async () => {
  await tap(OPEN)
  await page.send('Emulation.setDeviceMetricsOverride', {
    width: 1100,
    height: 800,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await hasList()
  await shows(page, 'GitHub at work', 'article')
  await expect.poll(() => page.eval(() => history.state.isAway)).toBe(false)
  expect(await placeOf(page)).toMatch(/^#1\/[0-9a-f]{32}$/)
})
