import type { Browser, Page } from '@local/browser-tests'
import type { Code } from './codes'
import { Buffer } from 'node:buffer'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, beforeEach, describe, expect, it, onTestFinished } from 'vitest'
import { both, COUNTER_LINK, EXPORT, LINK, OTHER_LINK, pngOf, WEBSITE } from './codes'
import { answer, closed, closePopup, DIALOG, fill, hasTitle, inVersion, nav, openPopup, placeOf, prepare, press, rest, show, shows, text, unlockWith, versions } from './daily-help'
import { backupWithPast, restore, SECRETS } from './entries-help'
import { endIn, PASSWORD, SETUP_KEY } from './vault-help'

// The trash, earlier versions, conflicts, moving, and codes for a form, in the shipped popup and full page.

const FOUND = 'Your changes are not saved yet'
const DUE = 'been in the trash for 30 days'
const CONFLICT = 'Changed on two devices'

const lacks = (page: Page, part: string, selector = 'body') => expect.poll(() => text(page, selector), { timeout: 15_000 }).not.toContain(part)
const valueOf = (page: Page, id: string) => page.eval(id => (document.getElementById(id) as HTMLInputElement | null)?.value, id)
const all = (page: Page) => page.eval(() => document.body.innerHTML + Array.from(document.querySelectorAll('input, textarea')).map(input => (input as HTMLInputElement).value).join())
const hasTrash = (page: Page) => expect.poll(() => text(page, 'main h2'), { timeout: 15_000 }).toBe('Trash')
const toasts = (page: Page) => page.eval(() => document.querySelector('[data-toasts]')?.textContent ?? '')

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  let browser: Browser
  let site: Page
  let page: Page
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-entries-'))

  beforeAll(async () => {
    const backup = await backupWithPast()
    await prepare(profile, ['Work'], page => restore(page, backup), version)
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
  afterAll(async () => {
    await browser?.close()
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
  })
  /** The end of a dialog is an animation, which a hidden tab does not run. */
  const toFront = () => page.send('Page.bringToFront')
  beforeEach(async () => {
    if (page)
      await toFront()
  })
  const clipboard = () => site.eval(() => navigator.clipboard.readText())

  it('reminds of the trash with one quiet line, on every page, until "Not now"', async () => {
    await unlockWith(page, PASSWORD)
    await shows(page, `1 entry has ${DUE}.`)
    const other = await browser.page('vault.html#2')
    await shows(other, DUE)
    await press(other, 'Review')
    await hasTrash(other)
    await shows(other, '1 entry has been here for 30 days. Nothing is erased until you choose.')
    // The trash says it itself.
    expect(await text(other)).not.toContain('Not now')
    await press(page, 'Not now')
    await lacks(page, DUE)
    await nav(other, 'Codes')
    await shows(other, 'GitHub')
    await lacks(other, DUE)
    await other.eval(() => location.reload())
    await shows(other, 'GitHub')
    await rest(other)
    expect(await text(other)).not.toContain(DUE)
    await other.close()
    await toFront()

    await page.eval(async () => {
      const { 'settings-2': settings } = await chrome.storage.local.get<Record<string, object>>('settings-2')
      await chrome.storage.local.set({
        'settings-2': { ...settings, trashLaterAt: Date.now() - 30 * 86_400_000 },
      })
    })
    await shows(page, DUE)
    await press(page, 'Not now')
    await lacks(page, DUE)
  })

  it('moves an entry to the trash from its form, after asking about changes, and back with Undo', async () => {
    await show(page, 'Codes', 'GitHub')
    await press(page, 'Edit')
    await fill(page, 'Account', 'alex@example.com')
    await press(page, 'Move to trash')
    await shows(page, 'Save your changes?', DIALOG)
    await answer(page, 'Keep editing')
    await closed(page)
    expect(await valueOf(page, 'entry-account')).toBe('alex@example.com')
    await press(page, 'Move to trash')
    await answer(page, 'Save')
    await shows(page, 'Moved GitHub to the trash', 'body')
    await shows(page, 'Codes 0', 'nav')
    await shows(page, 'Trash 3', 'nav')
    await press(page, 'Undo')
    // With what was saved on the way.
    await shows(page, 'alex@example.com', 'article')
    await shows(page, 'Trash 2', 'nav')
    expect(await page.eval(() => document.activeElement!.textContent.trim())).toBe('Edit')
  })

  it('takes the text with the name away when the vault locks', async () => {
    await press(page, 'Edit')
    await press(page, 'Move to trash')
    await expect.poll(() => toasts(page), { timeout: 15_000 }).toContain('Moved GitHub to the trash')
    await press(page, 'Lock Home')
    await hasTitle(page, 'Unlock Vault 02')
    // Also not for a screen reader
    expect(await page.eval(() => document.body.textContent)).not.toContain('GitHub')
    await unlockWith(page, PASSWORD)
    await nav(page, 'Trash')
    await shows(page, 'GitHub', 'main')
    await press(page, 'Restore GitHub')
    await shows(page, 'Restored GitHub', 'body')
    await shows(page, 'Codes 1', 'nav')
  })

  it('names unsaved forms before erasing, and starts with the answer that keeps', async () => {
    // A form for "Bank", whose entry goes to the trash in another tab.
    await show(page, 'Passwords', 'Bank')
    const other = await browser.page(`vault.html${await placeOf(page)}`)
    await press(other, 'Edit')
    await fill(other, 'Password', 'a new password of a website')
    await rest(other)
    await other.close()
    await toFront()

    // It pushes the page down when it comes.
    await shows(page, FOUND)
    await press(page, 'Edit')
    await press(page, 'Move to trash')
    await shows(page, 'Trash 3', 'nav')
    await nav(page, 'Trash')
    await press(page, 'Erase Old forum')
    await shows(page, 'Erase 1 entry permanently?', DIALOG)
    await rest(page)
    expect(await text(page, DIALOG)).not.toContain('unsaved form')
    await answer(page, 'Keep in trash')
    await closed(page)

    await press(page, 'Erase Bank')
    await shows(page, '1 unsaved form goes too', DIALOG)
    expect(await text(page, DIALOG)).toContain('can still hold what you erase')
    expect(await page.eval(() => document.activeElement!.textContent.trim())).toBe('Keep in trash')
    await page.key('Enter')
    await closed(page)
    await shows(page, 'Bank', 'main')
  })

  it('gives the form of an entry in the trash back, and restores both', async () => {
    await shows(page, FOUND)
    await press(page, 'Go on with Edited password: Bank')
    await expect.poll(() => valueOf(page, 'entry-secret'), { timeout: 15_000 }).toBe('a new password of a website')
    // What needs an entry that is not in the trash
    expect(await page.eval(() => Array.from(document.querySelectorAll('main button')).map(({ textContent }) => textContent.trim()))).not.toEqual(expect.arrayContaining([
      expect.stringMatching(/^(?:View|Move to trash|Move to another vault)$/),
    ]))
    await press(page, 'Save')
    await shows(page, 'Bank is in the trash', DIALOG)
    await answer(page, 'Restore and save')
    await shows(page, 'Bank', 'article')
    await press(page, 'Show')
    await shows(page, 'a new password of a website', 'article')
  })

  it('erases one entry, and the rest when asked for that', async () => {
    await nav(page, 'Trash')
    await press(page, 'Review before erasing')
    await shows(page, 'Old shop', DIALOG)
    expect(await text(page, DIALOG)).not.toContain('Old forum')
    await answer(page, 'Erase 1 entry')
    await closed(page)
    await shows(page, 'Erased 1 entry', 'body')
    await lacks(page, 'Old shop', 'main')
    await shows(page, 'Old forum', 'main')

    await press(page, 'Empty the trash')
    await page.click('[role=alertdialog] [role=checkbox]')
    await answer(page, 'Erase 1 entry')
    await shows(page, 'The trash is empty.')
    await shows(page, 'and the earlier copies on this device', 'body')
    await shows(page, 'Trash 0', 'nav')
  })

  it('takes the question away if another tab restored the entry', async () => {
    await show(page, 'Passwords', 'Mail')
    await press(page, 'Edit')
    await press(page, 'Move to trash')
    await shows(page, 'Trash 1', 'nav')
    await nav(page, 'Trash')
    // Restored in another tab, behind the back of this one.
    const other = await browser.page('vault.html#2')
    await nav(other, 'Trash')
    await press(page, 'Erase Mail')
    await press(other, 'Restore Mail')
    await shows(other, 'The trash is empty.')
    await other.close()
    await toFront()
    await closed(page)
    await shows(page, 'The trash is empty.')
  })

  it('restores two entries that are clicked right after each other', async () => {
    for (const [kind, name] of [
      ['Codes', 'GitHub'],
      ['Passwords', 'Mail'],
    ] as const) {
      await show(page, kind, name)
      await press(page, 'Edit')
      await press(page, 'Move to trash')
      await shows(page, `Moved ${name} to the trash`, 'body')
    }
    await nav(page, 'Trash')
    await shows(page, 'GitHub', 'main')
    await shows(page, 'Mail', 'main')
    await page.eval(() => {
      for (const name of ['GitHub', 'Mail'])
        document.querySelector<HTMLElement>(`main button[aria-label="Restore ${name}"]`)!.click()
    })
    await shows(page, 'The trash is empty.')
    await shows(page, 'Codes 1', 'nav')
  })

  it('closes the question where to move an entry that is in the trash meanwhile', async () => {
    await show(page, 'Passwords', 'Mail')
    await press(page, 'Move to another vault')
    await shows(page, 'Move Mail to another vault', DIALOG)
    const other = await browser.page('vault.html#2')
    await show(other, 'Passwords', 'Mail')
    await press(other, 'Edit')
    await press(other, 'Move to trash')
    await shows(other, 'Trash 1', 'nav')
    await toFront()
    await closed(page)
    await shows(page, 'This entry is in the trash, or it was erased.', 'body')
    await other.send('Page.bringToFront')
    await press(other, 'Undo')
    await shows(page, 'Trash 0', 'nav')
    await other.close()
  })

  it('says that the versions could not be read, not that something was not saved', async () => {
    await show(page, 'Passwords', 'Mail')
    await page.eval(() => {
      const { postMessage } = Worker.prototype
      Worker.prototype.postMessage = function (this: Worker, asked: { id: number, args: unknown[] }, ...more: any[]) {
        if (asked.args[1] !== 'versions')
          return Reflect.apply(postMessage, this, [asked, ...more])
        this.dispatchEvent(new MessageEvent('message', {
          data: { type: 'error', id: asked.id, code: 'Busy' },
        }))
      }
      Object.assign(globalThis, {
        answerAgain: () => void (Worker.prototype.postMessage = postMessage),
      })
    })
    await press(page, 'Earlier versions')
    await shows(page, 'The versions could not be read')
    expect(await text(page)).not.toContain('Changes not saved')
    await page.eval(() => (globalThis as any).answerAgain())
    await press(page, 'Try again')
    await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(3)
    expect(await text(page)).not.toContain('could not be read')
    await press(page, 'Close')
  })

  it('lists earlier versions, shows one at a time, and copies one', async () => {
    await show(page, 'Passwords', 'Mail')
    await press(page, 'Earlier versions')
    await shows(page, 'Earlier versions of Mail')
    await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(3)
    expect(await text(page, 'main li')).toContain('Laptop')
    for (const secret of Object.values(SECRETS))
      expect(await all(page)).not.toContain(secret)
    await inVersion(page, 1, 'Show')
    await shows(page, SECRETS.second)
    await inVersion(page, 2, 'Show')
    await shows(page, SECRETS.first)
    expect(await all(page)).not.toContain(SECRETS.second)
    await inVersion(page, 1, 'Copy')
    await shows(page, 'Password copied.', 'body')
    await expect.poll(clipboard, { timeout: 15_000 }).toBe(SECRETS.second)
    expect(await page.eval(async () => !!await chrome.alarms.get('clipboard'))).toBe(true)
  })

  it('leaves no version on the screen when the vault locks', async () => {
    const popup = await openPopup(browser, page)
    await press(popup, 'Lock Home')
    await hasTitle(page, 'Unlock Vault 02')
    expect(await all(page)).not.toContain('invented')
    await closePopup(popup)
    await unlockWith(page, PASSWORD)
    await shows(page, 'Mail', 'article')
    expect(await all(page)).not.toContain('invented')
  })

  it('brings an earlier version back, and clears the replaced ones after a question', async () => {
    await press(page, 'Earlier versions')
    await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(3)
    await inVersion(page, 2, 'Bring back')
    await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(4)
    await inVersion(page, 0, 'Show')
    await shows(page, SECRETS.first)
    await press(page, 'Clear earlier versions: Password')
    await shows(page, 'Clear 3 earlier versions?', DIALOG)
    await answer(page, 'Keep them')
    await closed(page)
    expect(await versions(page)).toBe(4)
    await press(page, 'Clear earlier versions: Password')
    await answer(page, 'Clear')
    await closed(page)
    await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(1)
    await press(page, 'Close')
    await shows(page, 'Mail', 'article')
    await press(page, 'Copy')
    await expect.poll(clipboard, { timeout: 15_000 }).toBe(SECRETS.first)
  })

  it('keeps every copied password as an earlier version if the saved one is picked', async () => {
    await press(page, 'Edit')
    await press(page, 'Generate')
    await press(page, 'Use this password')
    await closed(page)
    await press(page, 'Copy password')
    await expect.poll(clipboard, { timeout: 15_000 }).not.toBe(SECRETS.first)
    const copied = await clipboard()

    const other = await browser.page(`vault.html${await placeOf(page)}`)
    await press(other, 'Edit')
    await fill(other, 'Password', 'saved in another tab')
    await press(other, 'Save')
    await shows(other, 'Mail', 'article')
    await other.close()
    await toFront()

    await press(page, 'Save')
    await shows(page, 'Mail was also changed elsewhere', DIALOG)
    await page.click('[role=dialog] [role=radio][value=theirs]')
    await answer(page, 'Save')
    await shows(page, 'Mail', 'article')
    await press(page, 'Show')
    await shows(page, 'saved in another tab', 'article')
    await press(page, 'Earlier versions')
    await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(4)
    await inVersion(page, 1, 'Show')
    await expect.poll(() => text(page, 'main')).toContain(copied)
    await press(page, 'Close')
  })

  it('moves an entry only to an open vault, from its page and from its form', async () => {
    await show(page, 'Passwords', 'Mail')
    await press(page, 'Move to another vault')
    await shows(page, 'Unlock the other vault first.', DIALOG)
    await answer(page, 'Cancel')
    await closed(page)
    await nav(page, 'Vault 01')
    await unlockWith(page, PASSWORD)
    await shows(page, 'No passwords in Work yet')
    await nav(page, 'Home')
    await show(page, 'Passwords', 'Mail')
    await press(page, 'Move to another vault')
    await answer(page, 'Move')
    await closed(page)
    await shows(page, 'Moved Mail to Work.', 'body')
    await shows(page, 'Trash 1', 'nav')
    await lacks(page, 'Mail', '[role=grid]')

    await show(page, 'Codes', 'GitHub')
    await press(page, 'Edit')
    await fill(page, 'Name', 'GitHub at work')
    await press(page, 'Move to another vault')
    await answer(page, 'Save')
    await shows(page, 'Move GitHub at work to another vault', DIALOG)
    await answer(page, 'Move')
    await closed(page)
    await nav(page, 'Work')
    await shows(page, 'GitHub at work')
    await show(page, 'Passwords', 'Mail')
    // With its versions
    await press(page, 'Earlier versions')
    await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(4)
    await press(page, 'Close')
    await nav(page, 'Home')
    await nav(page, 'Trash')
    await press(page, 'Restore GitHub at work')
    await shows(page, 'Codes 1', 'nav')
  })

  describe('a code for the form', () => {
    beforeEach(async () => {
      await nav(page, 'Home')
      await nav(page, 'Codes')
      await press(page, 'Add a code')
    })
    async function leaveForm(): Promise<void> {
      await press(page, 'Cancel')
      await answer(page, 'Discard')
      await closed(page)
    }
    async function openPicture(...bytes: Uint8Array[]): Promise<void> {
      await page.send('Page.enable')
      await page.send('Page.setInterceptFileChooserDialog', { enabled: true })
      await press(page, 'Read a QR code')
      await press(page, 'Open a picture')
      const files = bytes.map((bytes, at) => {
        const file = path.join(profile, `code-${at}.png`)
        writeFileSync(file, Buffer.from(bytes))
        return file
      })
      const { root } = await page.send('DOM.getDocument')
      const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector: '[role=dialog] input[type=file]' })
      await page.send('DOM.setFileInputFiles', { nodeId, files })
    }

    it('comes from a link, and leaves what was typed', async () => {
      await fill(page, 'Name', 'My own name')
      await press(page, 'Paste a setup link')
      await fill(page, 'Setup link', 'https://example.com')
      await press(page, 'Read the link')
      await shows(page, 'This is not a setup link', DIALOG)
      await shows(page, 'close this and type it into the field', DIALOG)
      await fill(page, 'Setup link', LINK.text)
      await press(page, 'Read the link')
      await closed(page)
      expect(await valueOf(page, 'entry-name')).toBe('My own name')
      await shows(page, 'Setup key of Northwind filled in.', '[data-toasts]')
      const secret = new URL(LINK.text).searchParams.get('secret')!
      expect(await valueOf(page, 'entry-secret')).toBe(secret)
      expect(await all(page)).not.toContain('otpauth://totp')
      await leaveForm()
    })

    it('comes from a picture, and can be saved', async () => {
      await openPicture(pngOf(LINK))
      await closed(page)
      expect(await valueOf(page, 'entry-name')).not.toBe('')
      await fill(page, 'Name', 'From a picture')
      await press(page, 'Save')
      await shows(page, 'From a picture', 'article')
      await press(page, 'Show')
      await expect.poll(() => text(page, 'article [data-secret]')).toMatch(/^\d{3} \d{3}$/)
    })

    it('is picked if a picture has several', async () => {
      await openPicture(pngOf(both(LINK, OTHER_LINK)))
      await shows(page, '2 codes found', DIALOG)
      await page.click('[role=dialog] li:nth-child(2) button')
      await closed(page)
      expect(await valueOf(page, 'entry-secret')).not.toBe('')
      await leaveForm()
    })

    it('is not taken by itself if the picture has another one, which cannot be used', async () => {
      await fill(page, 'Name', 'Bank')
      await openPicture(pngOf(both(COUNTER_LINK, LINK)))
      await shows(page, '2 codes found', DIALOG)
      await shows(page, 'y3p can’t make this kind of code', DIALOG)
      expect(await page.eval(() => document.querySelectorAll('[role=dialog] li button').length)).toBe(1)
      expect(await valueOf(page, 'entry-secret')).toBe('')
      await page.click('[role=dialog] li button')
      await closed(page)
      expect(await valueOf(page, 'entry-secret')).toBe(new URL(LINK.text).searchParams.get('secret'))
      await leaveForm()
    })

    it.each<[string, Code, string]>([
      ['an export', EXPORT, 'This is an export of Google Authenticator'],
      ['something else', WEBSITE, 'This QR code is not a login code'],
    ])('does not come from %s, and the form stays as it was', async (_, code, said) => {
      await fill(page, 'Setup key', SETUP_KEY)
      await openPicture(pngOf(code))
      await shows(page, said, DIALOG)
      await page.key('Escape')
      await closed(page)
      expect(await valueOf(page, 'entry-secret')).toBe(SETUP_KEY)
      await leaveForm()
    })
  })

  it('leads from the form of a draft in the popup to the full page, or to the trash', async () => {
    const popup = await leaveDraft('Popup')
    await press(popup, 'View earlier versions')
    await answer(popup, 'Discard')
    await popup.closed()
    const opened = await browser.opened('vault.html')
    await shows(opened, 'Bank', 'article')
    await opened.close()

    const again = await leaveDraft('Popup again')
    await press(again, 'Move to trash')
    await answer(again, 'Save')
    await shows(again, 'Moved Bank to the trash', 'body')
    await press(again, 'Undo')
    await shows(page, 'Passwords 1', 'nav')
    await closePopup(again)
  })
  /** The popup reaches an entry only through a draft. */
  async function leaveDraft(account: string): Promise<Page> {
    const other = await browser.page('vault.html#2')
    await show(other, 'Passwords', 'Bank')
    await press(other, 'Edit')
    await fill(other, 'Account', account)
    await rest(other)
    await other.close()
    const popup = await openPopup(browser, page)
    await press(popup, 'Go on with Edited password: Bank')
    await expect.poll(() => valueOf(popup, 'entry-account')).toBe(account)
    return popup
  }

  describe.each(['full page', 'popup'] as const)('a form with a new password in the %s', (where) => {
    it.each(['another page', 'the time', 'the computer'] as const)('is there again after %s has locked the vault', async (way) => {
      const secret = `typed for ${way} in the ${where}`
      await page.eval(() => chrome.storage.local.set({ last: 2 }))
      const from = where === 'popup'
        ? await openPopup(browser, page)
        : page
      if (where === 'popup')
        await press(from, 'Passwords')
      else
        await nav(from, 'Passwords')
      await press(from, 'Add a password')
      await fill(from, 'Name', 'New one')
      await fill(from, 'Password', secret)
      await rest(from)
      if (way === 'the time') {
        await endIn(from, 2, 300)
      }
      else {
        await from.eval(async (way) => {
          await chrome.storage.session.remove('open-2')
          const channel = new BroadcastChannel('y3p')
          channel.postMessage(way === 'the computer'
            ? { computer: 'locked' }
            : { lock: 2 })
          channel.close()
        }, way)
      }
      await hasTitle(from, 'Unlock Vault 02')
      await expect.poll(() => all(from)).not.toContain(secret)
      await unlockWith(from, PASSWORD)
      await shows(from, FOUND)
      await press(from, 'Go on with New password: New one')
      await expect.poll(() => valueOf(from, 'entry-secret'), { timeout: 15_000 }).toBe(secret)
      await press(from, 'Cancel')
      await answer(from, 'Discard')
      await closed(from)
      if (where === 'popup')
        await closePopup(from)
    })
  })
})

it('shows what two devices changed, and ends that with the one that the user picks', async () => {
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-conflict-'))
  onTestFinished(() => rmSync(profile, { recursive: true, force: true, maxRetries: 5 }))
  const backup = await backupWithPast()
  await prepare(profile, [], page => restore(page, backup))
  const browser = await launch({ extension: 'shipped', chrome: 'current', profile })
  onTestFinished(() => browser.close())
  const page = await browser.page('vault.html')
  await unlockWith(page, PASSWORD)
  await show(page, 'Passwords', 'Bank')
  await shows(page, CONFLICT, 'article')
  await press(page, 'Show')
  await shows(page, SECRETS.right, 'article')
  await press(page, 'Compare them')
  await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(3)
  expect(await text(page, 'main')).toContain('Tablet')
  await inVersion(page, 1, 'Show')
  await shows(page, SECRETS.left)
  await inVersion(page, 1, 'Use this one')
  await lacks(page, CONFLICT)
  await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(4)
  await press(page, 'Close')
  await shows(page, 'Bank', 'article')
  expect(await text(page)).not.toContain(CONFLICT)
  await press(page, 'Show')
  await shows(page, SECRETS.left, 'article')
})

it('keeps both values of a conflict, and asks before an older one goes for good', async () => {
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-conflict-'))
  onTestFinished(() => rmSync(profile, { recursive: true, force: true, maxRetries: 5 }))
  const backup = await backupWithPast(0, 10)
  await prepare(profile, [], page => restore(page, backup))
  const browser = await launch({ extension: 'shipped', chrome: 'current', profile })
  onTestFinished(() => browser.close())
  const page = await browser.page('vault.html')
  await unlockWith(page, PASSWORD)
  await show(page, 'Passwords', 'Bank')
  await press(page, 'Compare them')
  await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(12)
  expect(await text(page, 'main')).toContain('The others stay here')

  await inVersion(page, 0, 'Keep the newest')
  await shows(page, '1 older version goes for good', DIALOG)
  expect(await text(page, DIALOG)).not.toContain('Phone')
  expect(await page.eval(() => document.activeElement!.textContent.trim())).toBe('Go back')
  await page.key('Enter')
  await closed(page)
  await inVersion(page, 10, 'Show')
  await shows(page, SECRETS.left)

  await inVersion(page, 10, 'Use this one')
  await shows(page, '1 older version goes for good', DIALOG)
  await answer(page, 'Use this one')
  await closed(page)
  await lacks(page, CONFLICT)
  // One more, and one less: what was in the conflict stays, also the one that was written again.
  await expect.poll(() => versions(page), { timeout: 15_000 }).toBe(12)
  await inVersion(page, 0, 'Show')
  await shows(page, SECRETS.left)
})

it('says once that a save is from later, and not that the clock is wrong', async () => {
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-later-'))
  onTestFinished(() => rmSync(profile, { recursive: true, force: true, maxRetries: 5 }))
  await prepare(profile, ['Work'])
  const browser = await launch({ extension: 'shipped', chrome: 'current', profile })
  onTestFinished(() => browser.close())
  const page = await browser.page('vault.html')
  await unlockWith(page, PASSWORD)
  await shows(page, 'No codes in Work yet')
  // The clock is ahead during one save.
  const worker = await page.worker('vault')
  await worker.eval(() => {
    const { now } = Date
    Date.now = () => now() + 3 * 86_400_000
  })
  await press(page, 'Add a code')
  await fill(page, 'Name', 'GitHub')
  await fill(page, 'Setup key', SETUP_KEY)
  await press(page, 'Save')
  await shows(page, 'GitHub', 'article')
  await page.close()

  const later = 'The last change has a date in the future.'
  const again = await browser.page('vault.html')
  await shows(again, later)
  expect(await text(again)).not.toContain('The clock of this device looks wrong')
  const popup = await openPopup(browser, again)
  await shows(popup, later)
  await press(popup, 'OK')
  await lacks(popup, later)
  await closePopup(popup)
  const next = await openPopup(browser, again)
  await shows(next, 'GitHub')
  await rest(next)
  expect(await text(next)).not.toContain(later)
  await closePopup(next)
})

it('says that the clock looks wrong, and then nothing about the trash', async () => {
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-clock-'))
  onTestFinished(() => rmSync(profile, { recursive: true, force: true, maxRetries: 5 }))
  const backup = await backupWithPast(3)
  await prepare(profile, [], page => restore(page, backup))
  const browser = await launch({ extension: 'shipped', chrome: 'current', profile })
  onTestFinished(() => browser.close())
  const page = await browser.page('vault.html')
  await unlockWith(page, PASSWORD)
  await shows(page, 'The clock of this device looks wrong.')
  expect(await text(page)).not.toContain(DUE)
  await nav(page, 'Trash')
  await shows(page, 'Old shop', 'main')
  expect(await text(page)).not.toContain('for 30 days')
  const popup = await openPopup(browser, page)
  await shows(popup, 'Websites may refuse your codes')
  await press(popup, 'OK')
  await lacks(popup, 'The clock of this device')
  await closePopup(popup)
})
