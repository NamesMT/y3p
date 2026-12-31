import type { Browser, Page } from '@local/browser-tests'
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, beforeEach, expect, it } from 'vitest'
import { closePopup, hasTitle, openPopup, press, shows, text, unlockWith } from './daily-help'
import { add, create, openApp, PASSWORD } from './vault-help'

// The settings in the real full page, and what they do to other open pages.

declare global {
  // eslint-disable-next-line vars-on-top
  var changes: string[]
}

const folder = mkdtempSync(path.join(tmpdir(), 'y3p-settings-'))
let browser: Browser
/** Of the tests. It stays open, and has the vaults open too. */
let app: Page
let page: Page
beforeAll(async () => {
  browser = await launch({ extension: 'test', chrome: 'current' })
  app = await openApp(browser)
  await create(app, 'Personal')
  await create(app, 'Work')
  await add(app, 1, 'GitHub')
  page = await browser.page('vault.html#1')
})
beforeEach(async () => {
  // Whatever became of the last test
  await expect.poll(() => text(page), { timeout: 5000 }).toMatch(/Unlock Vault 01|Codes 1/)
  if ((await text(page)).includes('Unlock Vault 01'))
    await unlockWith(page, PASSWORD)
  await shows(page, 'Codes 1')
})
afterAll(async () => {
  await browser?.close()
  rmSync(folder, { recursive: true, force: true })
})

async function go(section: string): Promise<void> {
  await press(page, 'Settings')
  await press(page, section)
  await expect.poll(() => text(page, 'h2')).toBe(section)
}
const settingsOf = (number: number) => app.eval(number => modules.readSettings(number), number)
const ofDevice = () => app.eval(() => modules.deviceSettings.getValue())
const lookOf = (page: Page) => page.eval(() => document.documentElement.dataset.look)
const backgroundOf = (page: Page) => page.eval(() => getComputedStyle(document.body).backgroundColor)

async function choose(file: string): Promise<void> {
  await page.send('Page.setInterceptFileChooserDialog', { enabled: true })
  await press(page, 'Open a theme')
  const { root } = await page.send('DOM.getDocument')
  const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector: 'input[type=file]' })
  await page.send('DOM.setFileInputFiles', {
    nodeId,
    files: [file],
  })
}

it('keeps the name of a vault only while the user wants it shown', async () => {
  await shows(page, 'GitHub')
  await go('Unlocking')
  await shows(page, 'Personal vault')
  await press(page, 'Show the vault name while locked')
  await expect.poll(() => settingsOf(1)).toMatchObject({ showName: true, name: 'Personal' })
  await press(page, 'Lock Personal')
  await shows(page, 'Personal is locked')
  expect(await page.eval(() => Array.from(document.querySelectorAll('main [role=switch]'), one => (one as HTMLButtonElement).disabled))).toEqual([true, true, true])
  await press(page, 'Unlock')
  await hasTitle(page, 'Unlock Personal')
  await unlockWith(page, PASSWORD)
  await shows(page, 'GitHub')

  await go('Unlocking')
  await press(page, 'Show the vault name while locked')
  await expect.poll(() => settingsOf(1)).toMatchObject({ showName: false, name: null })
  await press(page, 'Lock Personal')
  await shows(page, 'Vault 01 is locked')
  expect(await text(page)).not.toContain('Personal')
  await press(page, 'Unlock')
  await hasTitle(page, 'Unlock Vault 01')
})

it('changes how one vault locks, and locks all of them', async () => {
  await go('Unlocking')
  await press(page, 'Lock when the computer locks')
  await expect.poll(() => settingsOf(1)).toMatchObject({ lockWithComputer: false })
  expect(await settingsOf(2)).toMatchObject({ lockWithComputer: true })
  await press(page, 'Lock when the computer locks')
  await expect.poll(() => settingsOf(1)).toMatchObject({ lockWithComputer: true })

  await app.eval(password => vaults.unlock(2, {
    password: modules.toUtf8(password),
  }, 30), PASSWORD)
  await press(page, 'Lock all vaults now')
  await expect.poll(() => app.eval(() => vaults.views.value.map(({ open }) => open))).toEqual([false, false])
  // Without an open vault, nobody makes codes visible or lets them stay on the clipboard.
  await press(page, 'Look')
  await shows(page, 'Unlock a vault to change this.')
  await press(page, 'Filling')
  await shows(page, 'Unlock a vault to change this.')
  await go('Unlocking')
  await press(page, 'Unlock')
})

it('locks at once elsewhere, and after closing the page, when the user chooses "Every time"', async () => {
  await go('Unlocking')
  await expect.poll(() => app.eval(() => vaults.views.value[0]!.open)).toBe(true)
  await page.click('[role=combobox]')
  await press(page, 'Every time')
  await expect.poll(() => app.eval(() => vaults.views.value[0]!.open)).toBe(false)
  expect(await app.eval(async () => Object.keys(await chrome.storage.session.get(null)).filter(name => name.startsWith('open-1')))).toEqual([])
  expect(await text(page)).not.toContain('is locked')
  // As before
  await app.eval(password => vaults.unlock(1, {
    password: modules.toUtf8(password),
  }, 30), PASSWORD)
})

it('shows all codes, on every open page, until it is turned off', async () => {
  await go('Look')
  await press(page, 'Show all codes')
  await expect.poll(async () => (await ofDevice()).showCodes).toBe(true)
  const popup = await openPopup(browser, page)
  await expect.poll(() => text(popup)).toMatch(/\d{3} \d{3}/)
  // The next code replaces it, and nothing else in the row is drawn again: with many codes, the page would stand still.
  const before = await popup.eval(() => {
    const row = document.querySelector('[role=row]')!
    globalThis.changes = []
    new MutationObserver(all => globalThis.changes.push(...all.map(({ type, target }) => `${type} of ${(target as Element).className ?? target.parentElement!.className}`)))
      .observe(row, {
        subtree: true,
        childList: true,
        characterData: true,
        attributes: true,
      })
    return document.querySelector('.text-code')!.textContent
  })
  await expect.poll(() => popup.eval(before => document.querySelector('.text-code')!.textContent.replace('••• •••', before) !== before, before), { timeout: 35_000 }).toBe(true)
  const changes = await popup.eval(() => globalThis.changes)
  expect(changes).not.toEqual([])
  expect(changes.filter(change => !change.includes('text-code'))).toEqual([])
  await closePopup(popup)
  const other = await browser.page('vault.html#1')
  await expect.poll(() => text(other)).toMatch(/\d{3} \d{3}/)
  await page.send('Page.bringToFront')
  await go('Look')
  await press(page, 'Show all codes')
  await expect.poll(() => text(other)).toContain('••• •••')
  await other.close()
})

it('asks for the right-click item only when it is wanted, and gives it back', async () => {
  const has = () => page.eval(() => chrome.permissions.contains({
    permissions: ['contextMenus'],
  }))
  expect(await has()).toBe(false)
  await go('Filling')
  await press(page, 'Fill from the right-click menu')
  await expect.poll(async () => (await ofDevice()).fillFromMenu).toBe(true)
  expect(await has()).toBe(true)
  await press(page, 'Fill from the right-click menu')
  await expect.poll(async () => (await ofDevice()).fillFromMenu).toBe(false)
  await expect.poll(has).toBe(false)

  await page.eval(() => {
    const { request } = chrome.permissions
    chrome.permissions.request = (async () => {
      chrome.permissions.request = request
      return false
    }) as typeof request
  })
  await press(page, 'Fill from the right-click menu')
  await shows(page, 'Chrome did not let y3p add to the right-click menu.')
  expect((await ofDevice()).fillFromMenu).toBe(false)
  expect(await page.eval(() => document.querySelectorAll('main [role=switch]')[1]!.ariaChecked)).toBe('false')
})

it('changes when copied things are cleared', async () => {
  await go('Filling')
  await page.click('main [role=combobox]')
  await press(page, 'Never')
  await expect.poll(async () => (await ofDevice()).clearAfter).toBe(null)
  await shows(page, 'stay on the clipboard until something else is copied')
})

it('draws every open page in the chosen look, and saves, opens and refuses a theme file', async () => {
  const other = await browser.page('vault.html#1')
  await shows(other, 'GitHub')
  await page.send('Page.bringToFront')
  await go('Look')
  await press(page, 'Large')
  await press(page, 'Dark')
  await expect.poll(() => lookOf(other)).toBe('large')
  await press(page, 'Randomise')
  await expect.poll(async () => await backgroundOf(other) === await backgroundOf(page)).toBe(true)
  const colours = await backgroundOf(page)

  await browser.send('Browser.setDownloadBehavior', { behavior: 'allow', downloadPath: folder })
  await press(page, 'Save this theme')
  const saved = () => readdirSync(folder).find(name => name === 'y3p-theme-large.json')
  await expect.poll(saved, { timeout: 15_000 }).toBeTruthy()
  const file = path.join(folder, saved()!)
  await expect.poll(() => readFileSync(file, 'utf8')).toMatch(/\}\n$/)
  const theme = JSON.parse(readFileSync(file, 'utf8'))

  await press(page, 'Original colours')
  await press(page, 'Calm')
  await expect.poll(() => lookOf(other)).toBe('calm')
  await choose(file)
  await shows(page, 'They come from the theme file')
  await expect.poll(() => lookOf(other)).toBe('large')
  await expect.poll(() => backgroundOf(other)).toBe(colours)

  const refused: [string, string, string][] = [
    [
      'large.json',
      ' '.repeat(16 * 1024 + 1),
      'It is larger than 16 KB',
    ],
    ['damaged.json', '{', 'It is no theme, or it is damaged.'],
    [
      'pale.json',
      JSON.stringify({
        ...theme,
        dark: { ...theme.dark, text: theme.dark.background },
      }),
      'is hard to read',
    ],
    [
      'more.json',
      JSON.stringify({ ...theme, css: 'x' }),
      'which no theme can have',
    ],
  ]
  for (const [name, content, reason] of refused) {
    writeFileSync(path.join(folder, name), content)
    await choose(path.join(folder, name))
    await shows(page, reason)
    expect(await lookOf(page)).toBe('large')
    expect(await backgroundOf(page)).toBe(colours)
  }
  // It holds after a new start, and a good file takes the reason away.
  await choose(file)
  await expect.poll(() => text(page)).not.toContain('The theme was not opened')
  await other.eval(() => location.reload())
  await shows(other, 'GitHub')
  await expect.poll(() => lookOf(other)).toBe('large')
  await expect.poll(() => backgroundOf(other)).toBe(colours)
  await other.close()
})

it('opens the licences', async () => {
  await go('Look')
  await press(page, 'Open source licences')
  const licences = await browser.opened('licenses.txt')
  await licences.close()
})

it('leads to the earlier copies and to restoring, also from a locked vault, and comes back', async () => {
  await go('Backup and recovery')
  await press(page, 'Earlier copies')
  await hasTitle(page, 'Earlier copies')
  await press(page, 'Back')
  await expect.poll(() => text(page, 'h2')).toBe('Backup and recovery')
  await press(page, 'Lock Personal')
  await shows(page, 'Vault 01 locked')
  await press(page, 'Unlock')
  await shows(page, 'Then y3p shows its backup.')
  await unlockWith(page, PASSWORD)
  await expect.poll(() => text(page, 'h2'), { timeout: 10_000 }).toBe('Backup and recovery')
  await press(page, 'Restore a backup')
  await hasTitle(page, 'Restore a backup')
})
