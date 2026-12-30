import type { Browser } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { extension } from './build'
import { inLook } from './helpers'
import { arrive, press, tabTo, textOf } from './setup-helpers'

let browser: Browser
beforeAll(async () => {
  browser = await launch({ extension, chrome: 'current' })
})
afterAll(() => browser?.close())

const open = (state: string) => browser.page(`${inLook('web.html')}&state=${state}`)
/** Also what stands outside of `main` */
// eslint-disable-next-line unicorn/prefer-dom-node-text-content -- `textContent` also has what is hidden
const whole = () => document.body.innerText.replaceAll(/\s+/g, ' ')

it('asks to install in Safari before the first vault, and goes on without that in one click', async () => {
  const page = await open('firstHome')
  await arrive(page, 'Welcome to y3p')
  const text = await textOf(page)
  expect(text).toContain('Install y3p first Choose Share → Add to Home Screen, and open y3p from there.')
  expect(text).toContain('Was a vault here? The browser may have deleted it.')
  expect(text).not.toContain('Install as PWA')
  await tabTo(page, 'Home page (More info)')
  await tabTo(page, 'Create a vault without installing')
  await tabTo(page, 'Restore a backup')
  await press(page, 'Join a synced vault')
  expect(await page.eval(() => document.querySelector('output')!.textContent)).toBe('join')
  await page.close()

  const other = await open('first')
  await arrive(other, 'Welcome to y3p')
  expect(await textOf(other)).not.toContain('Uninstalling y3p')
  await press(other, 'Create a vault')
  await other.close()
})

it('recommends the extension or an installed y3p, and says where to look if the browser cannot ask', async () => {
  const output = () => document.querySelector('output')!.textContent
  const page = await open('firstPrompt')
  await arrive(page, 'Welcome to y3p')
  expect(await textOf(page)).toContain('Use the extension, or install y3p In an ordinary tab')
  await press(page, 'Home page (More info)')
  expect(await page.eval(output)).toBe('home')
  await press(page, 'Install as PWA')
  expect(await page.eval(output)).toBe('install')
  expect(await textOf(page)).not.toContain('Look in the browser’s menu')
  await page.close()

  const other = await open('first')
  await arrive(other, 'Welcome to y3p')
  await press(other, 'Install as PWA')
  await expect.poll(() => textOf(other)).toContain('Look in the browser’s menu for “Install”')
  expect(await other.eval(output)).toBe('')
  await other.close()
})

it('says once that the browser can delete the vault, with what helps, and nobody can close it', async () => {
  const page = await open('canDeleteDock')
  await expect.poll(() => page.eval(whole)).toContain('This browser can delete this vault. That happens after 7 days without a visit')
  const text = await page.eval(whole)
  expect(text).toContain('choose File → Add to Dock, and join or restore it there.')
  expect(text).not.toContain('Not backed up')
  expect(text).not.toContain('Not now')
  await tabTo(page, 'Set up sync')
  await tabTo(page, 'Export a backup')
  await page.close()

  const synced = await open('canDeleteKit')
  await expect.poll(() => synced.eval(whole)).toContain('only a recovery kit opens it')
  expect(await synced.eval(whole)).not.toContain('Set up sync')
  await press(synced, 'Save a recovery kit')
  await synced.close()
})

it('says why an update did not happen', async () => {
  const page = await open('update')
  await expect.poll(() => page.eval(whole)).toContain('A new version of y3p is ready.')
  await press(page, 'Update')
  await expect.poll(() => page.eval(whole)).toContain('Close the other tabs of y3p, and then try again.')
  await tabTo(page, 'Update')
  await page.close()
})
