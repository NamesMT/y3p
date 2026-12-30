import type { Browser, Page } from '@local/browser-tests'
import { Buffer } from 'node:buffer'
import { createHmac } from 'node:crypto'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { closePopup, fill, hasTitle, openPopup, placeOf, prepare, press, shows, text, unlockWith } from './daily-help'
import { add, PASSWORD, SETUP_KEY } from './vault-help'

// Copying, showing, adding and editing, in the shipped popup and full page. Everything that is typed is invented.

const ASKS = 'Save your changes?'
const FOUND = 'Your changes are not saved yet'

/** A second program for codes. The key has 20 bytes, all of them 7. */
function codeAt(ms: number): string {
  const time = Buffer.alloc(8)
  time.writeBigUInt64BE(BigInt(Math.floor(ms / 30_000)))
  const hash = createHmac('sha1', Buffer.alloc(20, 7)).update(time).digest()
  const number = hash.readUInt32BE(hash.at(-1)! & 15) & 0x7FFFFFFF
  return String(number % 1_000_000).padStart(6, '0')
}
/** Those that are right now, or were a moment ago. */
function codesNow() {
  return [
    codeAt(Date.now()),
    codeAt(Date.now() - 10_000),
  ]
}

/** Only when it is there: a dialog and a toast come a moment later. */
const lacks = (page: Page, part: string) => expect.poll(() => text(page, 'body'), { timeout: 15_000 }).not.toContain(part)
const asks = (page: Page) => shows(page, ASKS, '[role=alertdialog]')
const valueOf = (page: Page, id: string) => page.eval(id => (document.getElementById(id) as HTMLInputElement | null)?.value, id)

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  let browser: Browser
  let site: Page
  let page: Page
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-copying-'))

  beforeAll(async () => {
    await prepare(profile, ['Personal', 'Work'], async page => [
      await add(page, 1, 'GitHub'),
      await add(page, 2, 'GitLab'),
    ], version)
    browser = await launch({ extension: 'shipped', chrome: version, profile })
    const { url } = await browser.site({ '/': 'A page' })
    await browser.send('Browser.grantPermissions', {
      origin: url('').replace(/\/$/, ''),
      permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'],
    })
    site = await browser.page(url('/'))
    await site.send('Emulation.setFocusEmulationEnabled', { enabled: true })
    page = await browser.page('vault.html#2')
  })
  // In a test, because `expect.poll` works only there.
  it('opens both vaults', async () => {
    await unlockWith(page, PASSWORD)
    await shows(page, 'GitLab')
    await press(page, 'Vault 01 locked')
    await unlockWith(page, PASSWORD)
    await shows(page, 'GitHub')
  })
  afterAll(async () => {
    await browser?.close()
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
  })

  const clipboard = () => site.eval(() => navigator.clipboard.readText())
  /** The form has a button with this name too. */
  const answerSave = () => page.eval(() => Array.from(document.querySelectorAll<HTMLElement>('[role=alertdialog] button')).find(({ textContent }) => textContent.trim() === 'Save')!.click())
  /** Opens a form in the full page, and types a name. */
  async function typeName(name: string): Promise<void> {
    await press(page, 'Add a code')
    await fill(page, 'Name', name)
  }

  it('copies the code of a row, which a second program confirms, and plans to clear it', async () => {
    const popup = await openPopup(browser, page)
    await press(popup, 'Copy code for GitHub')
    await shows(popup, 'Code copied.')
    expect(codesNow()).toContain(await clipboard())
    expect(await popup.eval(async () => !!await chrome.alarms.get('clipboard'))).toBe(true)
    // Copying shows nothing.
    await shows(popup, '••• •••')
    await closePopup(popup)
  })

  it('says it if copying failed, and tries again', async () => {
    const popup = await openPopup(browser, page)
    await popup.eval(() => {
      const { clipboard } = navigator
      const write = clipboard.writeText.bind(clipboard)
      clipboard.writeText = () => {
        clipboard.writeText = write
        return Promise.reject(new Error('Refused'))
      }
    })
    await press(popup, 'Copy code for GitHub')
    await shows(popup, 'Couldn’t copy the code.')
    expect(await text(popup)).not.toContain('Code copied.')
    await press(popup, 'Try again')
    await shows(popup, 'Code copied.')
    await closePopup(popup)
  })

  it('shows the code of a row, and hides it', async () => {
    const popup = await openPopup(browser, page)
    await press(popup, 'Show code for GitHub')
    await expect.poll(async () => /\d{3} \d{3}/.exec(await text(popup))?.[0].replace(' ', '')).toBeTruthy()
    expect(codesNow()).toContain(/\d{3} \d{3}/.exec(await text(popup))![0].replace(' ', ''))
    await press(popup, 'Hide code for GitHub')
    await shows(popup, '••• •••')
    await closePopup(popup)
  })

  it('adds a code in the full page, and shows it only after it was saved', async () => {
    await typeName('Bank')
    await fill(page, 'Setup key', 'not a key 0189')
    await press(page, 'Save')
    await shows(page, 'This is not a setup key.')
    await fill(page, 'Setup key', SETUP_KEY)
    expect(await text(page)).not.toMatch(/\d{3} \d{3}/)
    await press(page, 'Save')
    await shows(page, 'Bank', 'article')
    expect(await placeOf(page)).toMatch(/^#1\/[0-9a-f]{32}$/)
    await press(page, 'Show')
    await expect.poll(() => text(page, 'article [data-secret]')).toMatch(/^\d{3} \d{3}$/)
    await press(page, 'Copy')
    await expect.poll(() => text(page, 'body')).toContain('Code copied.')
    expect(codesNow()).toContain(await clipboard())
  })

  it('says "Saved" over nothing that is not saved', async () => {
    await typeName('Bakery')
    await fill(page, 'Setup key', SETUP_KEY)
    await press(page, 'Save')
    await expect.poll(() => text(page, 'body')).toContain('Saved')
    await press(page, 'Add a code')
    await fill(page, 'Name', 'Another')
    expect(await text(page, 'body')).not.toContain('Saved')
    await press(page, 'Cancel')
    await press(page, 'Discard')
  })

  it('adds a code in the popup, and chooses it there', async () => {
    const popup = await openPopup(browser, page)
    await press(popup, 'Add a code')
    await fill(popup, 'Name', 'Shop')
    await fill(popup, 'Setup key', SETUP_KEY)
    await press(popup, 'Save')
    await shows(popup, 'Saved in Personal. Click to copy the code.')
    // The new one is chosen.
    await popup.key('Enter')
    await shows(popup, 'Code copied.')
    expect(codesNow()).toContain(await clipboard())
    await shows(page, 'Shop')
    await closePopup(popup)
  })

  it('asks at Escape in the popup, and offers the form again if the popup closes', async () => {
    let popup = await openPopup(browser, page)
    await press(popup, 'Add a code')
    await fill(popup, 'Name', 'Half')
    await popup.key('Escape')
    await asks(popup)
    await press(popup, 'Keep editing')
    await lacks(popup, ASKS)
    expect(await valueOf(popup, 'entry-name')).toBe('Half')
    // What was typed in the last half second can be lost with the popup.
    await popup.eval(() => new Promise(resolve => setTimeout(resolve, 800)))
    await closePopup(popup)

    popup = await openPopup(browser, page)
    await shows(popup, FOUND)
    await press(popup, 'Go on with New code: Half')
    await expect.poll(() => valueOf(popup, 'entry-name')).toBe('Half')
    await press(popup, 'Cancel')
    await asks(popup)
    await press(popup, 'Discard')
    await shows(popup, 'GitHub')
    // The list is there before the draft is deleted.
    await popup.eval(() => new Promise(resolve => setTimeout(resolve, 500)))
    await closePopup(popup)
    popup = await openPopup(browser, page)
    await shows(popup, 'GitHub')
    expect(await text(popup)).not.toContain(FOUND)
    await closePopup(popup)
  })

  it.each([
    { way: 'Cancel', then: 'Search codes' },
    { way: 'Passwords 0', then: 'No passwords' },
    { way: 'Work 02', then: 'GitLab' },
    { way: 'Lock Personal', then: 'Unlock' },
  ])('asks before "$way" takes a form away', async ({ way, then }) => {
    await typeName('Left')
    await press(page, way)
    await asks(page)
    await press(page, 'Keep editing')
    await lacks(page, ASKS)
    expect(await valueOf(page, 'entry-name')).toBe('Left')

    // It cannot be saved so, and then the form stays too.
    await press(page, way)
    await asks(page)
    await answerSave()
    await lacks(page, ASKS)
    expect(await valueOf(page, 'entry-name')).toBe('Left')

    await fill(page, 'Name', `Left by ${way}`)
    await fill(page, 'Setup key', SETUP_KEY)
    await press(page, way)
    await asks(page)
    await answerSave()
    if (way === 'Cancel')
      await shows(page, `Left by ${way}`, 'article')
    else if (then !== 'Search codes')
      await shows(page, then)
    await lacks(page, 'Setup key')

    if (way === 'Lock Personal')
      await unlockWith(page, PASSWORD)
    else if (way === 'Work 02')
      await press(page, 'Personal 01')
    await shows(page, 'Codes')
    await page.eval(() => Array.from(document.querySelectorAll<HTMLElement>('nav button')).find(({ textContent }) => textContent.trim().startsWith('Codes'))!.click())
    await shows(page, `Left by ${way}`)
    expect(await text(page)).not.toContain(FOUND)
  })

  it('asks before an address takes the form away, and stays there', async () => {
    await typeName('Address')
    const before = await placeOf(page)
    await page.eval(() => void (location.hash = '#2'))
    await asks(page)
    await press(page, 'Keep editing')
    await lacks(page, ASKS)
    await expect.poll(() => placeOf(page)).toBe(before)
    expect(await valueOf(page, 'entry-name')).toBe('Address')
    await press(page, 'Cancel')
    await press(page, 'Discard')
    await lacks(page, 'Setup key')
  })

  it('offers what was typed after another page locked the vault, with nothing left on the screen', async () => {
    await press(page, 'Passwords 0')
    await press(page, 'Add a password')
    await fill(page, 'Name', 'Mail')
    await fill(page, 'Password', 'invented secret 1')
    const popup = await openPopup(browser, page)
    await press(popup, 'Lock Personal')
    await hasTitle(popup, 'Unlock Vault 01')
    await closePopup(popup)
    await hasTitle(page, 'Unlock Vault 01')
    expect(await page.eval(() => document.body.innerHTML)).not.toContain('invented secret')
    expect(await page.eval(() => Array.from(document.querySelectorAll('input')).map(({ value }) => value).join())).not.toContain('invented')

    await unlockWith(page, PASSWORD)
    await shows(page, FOUND)
    await press(page, 'Go on with New password: Mail')
    await expect.poll(() => valueOf(page, 'entry-secret')).toBe('invented secret 1')
    await press(page, 'Save')
    await shows(page, 'Mail', 'article')
    await lacks(page, FOUND)
  })

  it('shows, edits and copies a password, and shows it no more after locking', async () => {
    await press(page, 'Edit')
    await press(page, 'Show password')
    await expect.poll(() => valueOf(page, 'entry-secret')).toBe('invented secret 1')
    // With the keyboard, it goes from the clipboard too.
    await page.eval(async () => {
      await chrome.storage.session.remove('clipboard')
      document.querySelector<HTMLInputElement>('#entry-secret')!.select()
      document.execCommand('copy')
    })
    await expect.poll(() => page.eval(() => chrome.storage.session.get('clipboard'))).toEqual({
      clipboard: {
        at: expect.any(Number),
      },
    })
    await fill(page, 'Password', 'invented secret 2')
    await press(page, 'Save')
    await shows(page, 'Mail', 'article')
    await press(page, 'Copy')
    await expect.poll(clipboard).toBe('invented secret 2')
    await press(page, 'Show')
    await shows(page, 'invented secret 2', 'article')

    const popup = await openPopup(browser, page)
    await press(popup, 'Passwords')
    await press(popup, 'Show password for Mail')
    await shows(popup, 'invented secret 2')
    // A click in the page would close the popup.
    await press(popup, 'Lock Personal')
    await hasTitle(popup, 'Unlock Vault 01')
    await hasTitle(page, 'Unlock Vault 01')
    for (const one of [page, popup])
      expect(await one.eval(() => document.body.innerHTML)).not.toContain('invented secret')
    await unlockWith(popup, PASSWORD)
    // It stays with the passwords.
    await shows(popup, '••••••••')
    expect(await text(popup)).not.toContain('invented secret')
    await closePopup(popup)
  })

  it('hides a password after 30 seconds', async () => {
    const popup = await openPopup(browser, page)
    await popup.eval(() => {
      const start = globalThis.setTimeout
      globalThis.setTimeout = ((run: () => void, ms: number, ...args: unknown[]) => start(run, ms === 30_000
        ? 1500
        : ms, ...args)) as typeof setTimeout
    })
    await press(popup, 'Passwords')
    await press(popup, 'Show password for Mail')
    await shows(popup, 'invented secret 2')
    await shows(popup, '••••••••')
    await closePopup(popup)
  })

  it('says that the clipboard was not cleared, and clears it', async () => {
    await site.eval(() => navigator.clipboard.writeText('still there'))
    await page.eval(async () => {
      await chrome.alarms.clear('clipboard')
      await chrome.storage.session.set({
        clipboard: { at: Date.now() - 60_000 },
      })
    })
    const popup = await openPopup(browser, page)
    await shows(popup, 'The clipboard could not be cleared.')
    await press(popup, 'Clear it now')
    await lacks(popup, 'could not be cleared')
    expect(await clipboard()).toBe('')
    await closePopup(popup)
  })

  it('asks which value stays if another tab saved the same field first', async () => {
    await press(page, 'Passwords 1')
    await page.click('[role=row] button')
    await press(page, 'Edit')
    await fill(page, 'Account', 'mine@example.com')

    const other = await browser.page(`vault.html${await placeOf(page)}`)
    await press(other, 'Edit')
    await fill(other, 'Account', 'theirs@example.com')
    await press(other, 'Save')
    await shows(other, 'theirs@example.com', 'article')
    await other.close()

    await press(page, 'Save')
    await shows(page, 'Mail was also changed elsewhere', '[role=dialog]')
    await shows(page, 'theirs@example.com', '[role=dialog]')
    await page.click('[role=dialog] [role=radio][value=mine]')
    await page.eval(() => Array.from(document.querySelectorAll<HTMLElement>('[role=dialog] button')).find(({ textContent }) => textContent.trim() === 'Save')!.click())
    await shows(page, 'mine@example.com', 'article')
  })

  it('takes a new entry to another vault with what was typed, and leaves no draft behind', async () => {
    await shows(page, 'Passwords 1')
    await typeInOther()
    await press(page, 'Save')
    await shows(page, 'Moving', 'article')
    expect(await placeOf(page)).toMatch(/^#2\//)
    // As long as the page is there, it holds on to a draft that it forgot.
    await page.eval(() => location.reload())
    await shows(page, 'Moving')
    await press(page, 'Personal 01')
    await shows(page, 'GitHub')
    await page.eval(() => new Promise(resolve => setTimeout(resolve, 500)))
    expect(await text(page)).not.toContain('Moving')
    expect(await text(page)).not.toContain(FOUND)
  })
  async function typeInOther(): Promise<void> {
    await press(page, 'Codes 8')
    await typeName('Moving')
    await fill(page, 'Setup key', SETUP_KEY)
    // Until it has a draft in the first vault
    await page.eval(() => new Promise(resolve => setTimeout(resolve, 800)))
    await page.click('#entry-vault')
    await press(page, 'Work · 02')
    await shows(page, 'Add code to Work')
    expect(await valueOf(page, 'entry-name')).toBe('Moving')
    expect(await valueOf(page, 'entry-secret')).toBe(SETUP_KEY)
  }
})
