import type { Browser, Page } from '@local/browser-tests'
import type { HistoryField } from '@y3p/core'
import { rmSync } from 'node:fs'
import { ANY_SITE, launch } from '@local/browser-tests'
import { startServer } from '@local/sync-lab/services'
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { answer, closed, DIALOG, fill, goToSettings, hasTitle, inVersion, isOwner, nav, press, rest, setPassword, show, shows, text, unlockWith } from './daily-help'
import { profileFolder } from './store-help'
import { codeOf, create, openApp, PASSWORD, testWorker, vaultWorker } from './vault-help'

// The extra lock of entries, in the popup and the full page as a person uses them. All secrets are invented.

const FIRST = 'invented first value'
const SECOND = 'invented second value'
const NEXT = 'five fresh words for this'
const NOTES = 'invented notes'
const LOGIN = '<form><input name=user autocomplete=username><input name=pass type=password></form>'
const QUESTION = 'has the extra lock'

const lacks = (page: Page, part: string, selector = 'body') => expect.poll(() => text(page, selector), { timeout: 15_000 }).not.toContain(part)
const dialog = (page: Page, part: string) => shows(page, part, DIALOG)
/** All that is in the page, also in its fields */
const all = (page: Page) => page.eval(() => document.body.innerHTML + Array.from(document.querySelectorAll('input, textarea')).map(input => (input as HTMLInputElement).value).join())
const valuesIn = (page: Page) => page.eval(() => Object.fromEntries(Array.from(document.querySelectorAll('input'), input => [input.name, input.value])))

/** Answers the question for the master password. */
async function give(page: Page, password = PASSWORD): Promise<void> {
  await expect.poll(() => page.eval(selector => !!document.activeElement?.closest(selector), DIALOG), { timeout: 15_000 }).toBe(true)
  await page.eval(() => {
    const input = document.querySelector<HTMLInputElement>('[role=dialog] input')!
    input.focus()
    input.select()
  })
  await page.type(password)
  await page.key('Enter')
}
async function addPassword(page: Page, number: number, name: string, website?: string): Promise<string> {
  return await page.eval(async (number, name, value, notes, website) => {
    await vaults.run(number, 'addEntries', [
      {
        kind: 'password',
        edits: [
          { type: 'name', value: name },
          { type: 'account', value: 'alex' },
          {
            type: 'password',
            value: modules.toUtf8(value),
          },
          {
            type: 'notes',
            value: modules.toUtf8(notes),
          },
          ...website
            ? [
                { type: 'addWebsite' as const, address: website, subdomains: false },
              ]
            : [],
        ],
      },
    ])
    return vaults.entries(number).value.find(entry => entry.name === name)!.id
  }, number, name, FIRST, NOTES, website)
}
const viewOf = (page: Page, number: number, id: string) => page.eval((number, id) => vaults.entries(number).value.find(entry => entry.id === id)!, number, id)
/** As a page that has no key */
function secretOf(page: Page, number: number, id: string, field: HistoryField = 'password') {
  return codeOf(page.eval(async (number, id, field) => {
    const found = await vaults.run(number, 'secret', id, field)
    return 'text' in found
      ? found.text
      : ''
  }, number, id, field))
}
/** The same with the master password */
function opened(page: Page, number: number, id: string) {
  return page.eval(async (number, id, password) => {
    await vaults.openEntry(number, id, {
      password: modules.toUtf8(password),
    })
    try {
      const found = await vaults.run(number, 'secret', id, 'password')
      return 'text' in found && found.text
    }
    finally {
      await vaults.closeEntry(number, id)
    }
  }, number, id, PASSWORD)
}
function lockEntry(page: Page, number: number, id: string) {
  return page.eval(async (number, id, password) => {
    await vaults.openEntry(number, id, {
      password: modules.toUtf8(password),
    })
    const made = await vaults.run(number, 'lockEntry', id)
    await vaults.closeEntry(number, id)
    return made
  }, number, id, PASSWORD)
}

describe('an entry with the extra lock', () => {
  let browser: Browser
  let app: Page
  let site: Page
  let shop: Page
  let page: Page
  let website: string
  let bank: string
  let code: string
  let kit: string
  const profile = profileFolder()

  beforeAll(async () => {
    browser = await launch({
      extension: 'test',
      chrome: 'current',
      args: ANY_SITE,
      profile,
    })
    app = await openApp(browser)
    await create(app, 'Home')
    kit = await app.eval(async password => (await vaults.run(1, 'newKit', {
      password: modules.toUtf8(password),
    }, 'normal')).kit.code, PASSWORD)
    const login = await browser.site({ '/': LOGIN }, { secure: true })
    const url = login.url('/', 'bank.example')
    website = new URL(url).origin
    bank = await addPassword(app, 1, 'Bank', website)
    code = await app.eval(async () => {
      await vaults.run(1, 'addEntries', [
        {
          kind: 'code',
          edits: [
            { type: 'name', value: 'GitHub' },
            {
              type: 'otp',
              secret: new Uint8Array(20).fill(7),
              algorithm: 'sha256',
              digits: 8,
              period: 60,
            },
          ],
        },
      ])
      return vaults.entries(1).value.find(({ kind }) => kind === 'code')!.id
    })
    const plain = await browser.site({ '/': 'A page' })
    await browser.send('Browser.grantPermissions', {
      origin: plain.url('').replace(/\/$/, ''),
      permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'],
    })
    site = await browser.page(plain.url('/'))
    await site.send('Emulation.setFocusEmulationEnabled', { enabled: true })
    shop = await browser.page(url)
    page = await browser.page('vault.html#1')
  })
  beforeEach(() => page?.send('Page.bringToFront'))
  afterAll(async () => {
    await browser?.close()
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
  })
  const clipboard = () => site.eval(() => navigator.clipboard.readText())
  const copies = async (password: string) => {
    await expect.poll(clipboard, { timeout: 15_000 }).toBe(password)
    await site.eval(() => navigator.clipboard.writeText('other'))
  }

  it('gets it with the master password, and is locked after a reload', async () => {
    await show(page, 'Passwords', 'Bank')
    await press(page, 'Add extra lock')
    await dialog(page, 'What it can’t undo')
    await answer(page, 'Continue')
    await give(page, 'not the password')
    await dialog(page, 'This is not the master password')
    expect((await viewOf(app, 1, bank)).locked).toBe(false)
    await give(page)
    await closed(page)
    await shows(page, 'now', '[data-toasts]')
    await expect.poll(async () => (await viewOf(app, 1, bank))).toMatchObject({
      locked: true,
      partlyLocked: false,
      sealed: expect.arrayContaining(['password', 'notes']),
    })
    expect(await secretOf(app, 1, bank)).toBe('Locked')

    await page.eval(() => location.reload())
    await shows(page, 'Locked', 'article')
    expect(await all(page)).not.toContain(FIRST)
  })

  it('is copied and shown only after the question, each time', async () => {
    await press(page, 'Copy')
    await dialog(page, QUESTION)
    await give(page, 'wrong')
    await dialog(page, 'This is not the master password')
    await give(page)
    await closed(page)
    await copies(FIRST)
    await shows(page, 'copied', '[data-toasts]')

    // Nothing happens without an answer.
    await press(page, 'Show')
    await dialog(page, QUESTION)
    await page.key('Escape')
    await closed(page)
    expect(await all(page)).not.toContain(FIRST)
    await press(page, 'Show')
    await give(page)
    await shows(page, FIRST, 'article')
    await lacks(page, NOTES)
    await press(page, 'Show notes')
    await give(page)
    await shows(page, NOTES, 'article')
    await press(page, 'Hide')
    await press(page, 'Show')
    await dialog(page, QUESTION)
    await page.key('Escape')
    await closed(page)
  })

  it('opens with the recovery kit', async () => {
    await press(page, 'Show')
    await dialog(page, QUESTION)
    await answer(page, 'Use the recovery kit instead')
    await give(page, kit)
    await shows(page, FIRST, 'article')
    await press(page, 'Hide')
  })

  it('closes the question when the vault locks', async () => {
    await press(page, 'Show')
    await dialog(page, QUESTION)
    await app.eval(() => vaults.lock(1))
    await closed(page)
    await hasTitle(page, 'Unlock')
    await unlockWith(page, PASSWORD)
    await shows(page, 'Bank', 'article')
    expect(await all(page)).not.toContain(FIRST)
    await expect.poll(() => app.eval(() => vaults.views.value[0]!.open)).toBe(true)
  })

  it('gives a code, but not the one after it', async () => {
    await lockEntry(app, 1, code)
    await show(page, 'Codes', 'GitHub')
    await shows(page, 'Locked', 'article')
    await press(page, 'Show')
    await give(page)
    await expect.poll(() => text(page, 'article [data-secret]'), { timeout: 15_000 }).toMatch(/^\d{4} \d{4}$/)
    await press(page, 'Copy')
    await give(page)
    await closed(page)
    await expect.poll(clipboard, { timeout: 15_000 }).toMatch(/^\d{8}$/)

    // The form learns how the code is made only with the key.
    await press(page, 'Edit')
    await shows(page, 'It has the extra lock', 'main')
    await lacks(page, 'Advanced', 'main')
    await press(page, 'Show setup key')
    await give(page)
    await closed(page)
    await page.click('summary')
    await shows(page, 'SHA-256', 'main')
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('#entry-period')!.value)).toBe('60')
    await press(page, 'Cancel')
    await shows(page, 'GitHub', 'article')
  })

  it('takes a new password, and keeps what was typed when the vault locks', async () => {
    await show(page, 'Passwords', 'Bank')
    // Without the question, everything but the secrets can change.
    await press(page, 'Edit')
    await fill(page, 'Name', 'My bank')
    await press(page, 'Save')
    await shows(page, 'My bank', 'article')
    await expect.poll(async () => (await viewOf(app, 1, bank)).name).toBe('My bank')

    await press(page, 'Edit')
    await press(page, 'Show password')
    await give(page)
    await expect.poll(() => page.eval(() => (document.activeElement as HTMLInputElement).value), { timeout: 15_000 }).toBe(FIRST)
    await page.eval(() => (document.activeElement as HTMLInputElement).select())
    await page.type(SECOND)
    await rest(page)
    await app.eval(() => vaults.lock(1))
    await hasTitle(page, 'Unlock')
    await unlockWith(page, PASSWORD)
    await press(page, 'Go on with Edited password: My bank')
    await give(page)
    await shows(page, 'Edit My bank', 'main')
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('#entry-secret')!.value)).toBe(SECOND)
    await press(page, 'Save')
    await shows(page, 'My bank', 'article')
    await expect.poll(async () => (await viewOf(app, 1, bank)).partlyLocked).toBe(false)
    expect(await opened(app, 1, bank)).toBe(SECOND)
    expect(await secretOf(app, 1, bank)).toBe('Locked')
  })

  it('asks which value stays if another page saves in between', async () => {
    await press(page, 'Edit')
    await press(page, 'Show password')
    await give(page)
    await expect.poll(() => page.eval(() => (document.activeElement as HTMLInputElement).value), { timeout: 15_000 }).toBe(SECOND)
    await page.type('!')
    await rest(page)
    await app.eval(async (id, password, value) => {
      const forms = modules.openForms(vaults)
      await vaults.openEntry(1, id, {
        password: modules.toUtf8(password),
      })
      await (await forms.edit(1, id)).save({ secret: value })
    }, bank, PASSWORD, 'invented elsewhere')
    await press(page, 'Save')
    await dialog(page, 'elsewhere')
    await page.key('Escape')
    await closed(page)
    await press(page, 'Cancel')
    await answer(page, 'Discard')
    await shows(page, 'My bank', 'article')
    expect(await opened(app, 1, bank)).toBe('invented elsewhere')
    // The form of that page has gone, and its key with it.
    expect(await secretOf(app, 1, bank)).toBe('Locked')
  })

  it('shows its versions after one question, and asks again the next time', async () => {
    await press(page, 'Earlier versions')
    await give(page)
    await shows(page, 'Earlier versions of', 'main')
    await inVersion(page, 2, 'Show')
    await shows(page, FIRST, 'main')
    await inVersion(page, 1, 'Bring back')
    await shows(page, 'Saved', '[data-toasts]')
    await press(page, 'Close')
    await shows(page, 'My bank', 'article')
    expect(await opened(app, 1, bank)).toBe(SECOND)
    await press(page, 'Earlier versions')
    await dialog(page, QUESTION)
    await page.key('Escape')
    await closed(page)
    await shows(page, 'Locked', 'article')
  })

  it('is in a file without encryption only after the master password, and the page forgets it', async () => {
    await goToSettings(page, 'Import and export')
    await page.eval(() => {
      window.showSaveFilePicker = async ({ suggestedName }) =>
        await (await navigator.storage.getDirectory()).getFileHandle(suggestedName, { create: true })
    })
    await press(page, 'Export without encryption')
    await fill(page, 'Master password', 'wrong')
    await press(page, 'Continue')
    await shows(page, 'This is not the master password')
    await fill(page, 'Master password', PASSWORD)
    await press(page, 'Continue')
    await shows(page, '2 entries in it have the extra lock')
    await press(page, 'Save without encryption')
    await hasTitle(page, 'Saved without encryption')
    const file = await page.eval(async () => {
      for await (const [name, handle] of (await navigator.storage.getDirectory()).entries()) {
        if (name.includes('NOT-ENCRYPTED'))
          return await (await (handle as FileSystemFileHandle).getFile()).text()
      }
    })
    expect(JSON.parse(file!)).toMatchObject({
      complete: true,
      entries: expect.arrayContaining([
        expect.objectContaining({ name: 'My bank', password: SECOND, notes: NOTES }),
      ]),
    })
    await press(page, 'Done')
    await show(page, 'Passwords', 'My bank')
    await press(page, 'Show')
    await dialog(page, QUESTION)
    await page.key('Escape')
    await closed(page)
  })

  async function popupOn(front: Page): Promise<Page> {
    await app.eval(() => chrome.action.setPopup({ popup: 'popup.html' }))
    await front.send('Page.bringToFront')
    await browser.click(front)
    return await browser.popup()
  }
  let popup: Page | undefined
  const empty = () => shop.eval(() => document.querySelector('form')!.reset())

  it('is filled from the popup after a question that names the website', async () => {
    popup = await popupOn(shop)
    await press(popup, 'Passwords')
    await shows(popup, `Fill on ${website.slice(8)}`)
    await popup.click('[role=row] [role=gridcell]:last-child button')
    await dialog(popup, website.slice(8))
    await give(popup, 'wrong')
    await dialog(popup, 'This is not the master password')
    expect(await valuesIn(shop)).toEqual({ user: '', pass: '' })
    await give(popup)
    await shows(popup, `Filled on ${website.slice(8)}.`)
    expect(await valuesIn(shop)).toEqual({ user: 'alex', pass: SECOND })
    expect(await all(popup)).not.toContain(SECOND)

    // And copied
    await popup.click('[role=row] b')
    await dialog(popup, QUESTION)
    await give(popup)
    await copies(SECOND)
    await popup!.close()
  })

  it('is not filled by the shortcut, which opens the popup', async () => {
    await empty()
    await shop.send('Page.bringToFront')
    await shop.key('F', { alt: true, shift: true })
    popup = await browser.popup()
    await shows(popup, `Choose an entry to fill on ${website.slice(8)}`)
    expect(await valuesIn(shop)).toEqual({ user: '', pass: '' })
    await popup.click('[role=row] b')
    await dialog(popup, website.slice(8))
    await give(popup)
    await expect.poll(() => valuesIn(shop), { timeout: 15_000 }).toEqual({ user: 'alex', pass: SECOND })
    await popup.close()
  })

  it('is never filled on another website by fast clicks or Enter, and nothing after the page has changed', async () => {
    const elsewhere = await browser.page((await browser.site({ '/': LOGIN }, { secure: true })).url('/', 'other.example'))
    await app.eval(() => modules.keepProblem({ problem: null, kind: 'password', picks: true }))
    popup = await popupOn(elsewhere)
    await shows(popup, 'Choose an entry to fill on other.example')
    await popup.click('[role=row] b')
    await popup.key('Enter')
    await popup.key('Enter')
    await shows(popup, 'Fill once')
    expect(await popup.eval(selector => !!document.querySelector(selector), DIALOG)).toBe(false)
    expect(await valuesIn(elsewhere)).toEqual({ user: '', pass: '' })
    // Until then, it does not listen.
    await new Promise(resolve => setTimeout(resolve, 1000))
    await press(popup, 'Fill once')
    await dialog(popup, 'other.example')
    await elsewhere.eval(url => void (location.href = url), `${website}/`)
    await expect.poll(() => elsewhere.eval(() => location.hostname).catch(() => '')).toBe('bank.example')
    await give(popup)
    await closed(popup)
    await expect.poll(() => text(popup!), { timeout: 15_000 }).toMatch(/The page changed\. Nothing was filled\.|gave y3p no access/)
    expect(await valuesIn(elsewhere)).toEqual({ user: '', pass: '' })
    await popup.close()

    // Allowing a website asks once for both.
    const third = await browser.page((await browser.site({ '/': LOGIN }, { secure: true })).url('/', 'third.example'))
    await app.eval(() => modules.keepProblem({ problem: null, kind: 'password', picks: true }))
    popup = await popupOn(third)
    await shows(popup, 'Choose an entry')
    await popup.click('[role=row] b')
    await shows(popup, 'Allow and fill')
    await new Promise(resolve => setTimeout(resolve, 1000))
    await press(popup, 'Allow and fill')
    await dialog(popup, 'third.example')
    await give(popup)
    await expect.poll(() => valuesIn(third), { timeout: 15_000 }).toEqual({ user: 'alex', pass: SECOND })
    await expect.poll(async () => (await viewOf(app, 1, bank)).websites).toHaveLength(2)
    await popup.close()
    await third.close()
    await elsewhere.close()
  })

  it('opens with biometrics/passkey, for this alone', async () => {
    await page.send('WebAuthn.enable')
    await page.send('WebAuthn.addVirtualAuthenticator', {
      options: {
        protocol: 'ctap2',
        ctap2Version: 'ctap2_1',
        transport: 'internal',
        hasResidentKey: true,
        hasUserVerification: true,
        isUserVerified: true,
        hasPrf: true,
        automaticPresenceSimulation: true,
      },
    })
    await goToSettings(page, 'Unlocking')
    await press(page, 'Unlock with biometrics/passkey')
    await isOwner(page)
    await hasTitle(page, 'Unlock with biometrics/passkey')
    await press(page, 'Turn on')
    await expect.poll(() => page.eval(() => document.querySelector('main [role=switch]')?.getAttribute('aria-checked')), { timeout: 15_000 }).toBe('true')
    // How many inputs the browser was asked for
    await page.eval(() => {
      const get = navigator.credentials.get.bind(navigator.credentials)
      const asked: string[] = []
      Object.assign(globalThis, { asked })
      navigator.credentials.get = async (options) => {
        const { first, second } = options!.publicKey!.extensions!.prf!.eval!
        asked.push(new Uint8Array(first as ArrayBuffer).toHex() + (second ? ' and more' : ''))
        return await get(options)
      }
    })
    await show(page, 'Passwords', 'My bank')
    await press(page, 'Show')
    await dialog(page, QUESTION)
    await answer(page, 'Use biometrics/passkey')
    await shows(page, SECOND, 'article')
    await press(page, 'Copy')
    await dialog(page, QUESTION)
    await answer(page, 'Use biometrics/passkey')
    await closed(page)
    await copies(SECOND)
    const asked = await page.eval(() => (globalThis as unknown as { asked: string[] }).asked)
    const { salt, lockSalt } = (await app.eval(() => vaults.passkey(1)))!
    expect(asked).toEqual([lockSalt, lockSalt])
    expect(salt).not.toBe(lockSalt)
  })

  it('is never said by the vault worker', async () => {
    const worker = await vaultWorker(app)
    await worker.eval(() => {
      const said: string[] = []
      Object.assign(globalThis, { said })
      const { postMessage } = globalThis as unknown as { postMessage: (...args: unknown[]) => void }
      Object.assign(globalThis, {
        postMessage: (...args: unknown[]) => {
          said.push(JSON.stringify(args[0]))
          postMessage.call(globalThis, ...args)
        },
      })
    })
    await app.eval(id => vaults.run(1, 'codes', [id]), code)
    await app.eval(() => vaults.run(1, 'renameVault', 'Still home'))
    await app.eval(id => vaults.run(1, 'startForm', id), bank)
    const said = await worker.eval(() => (globalThis as unknown as { said: string[] }).said.join())
    expect(said).toContain('My bank')
    for (const secret of [
      FIRST,
      SECOND,
      NOTES,
      'invented elsewhere',
    ])
      expect(said).not.toContain(secret)
    expect(await codeOf(app.eval(id => vaults.run(1, 'versions', id), bank))).toBe('Locked')
  })

  it('moves to another vault with the keys of both', async () => {
    await create(app, 'Work')
    await expect.poll(() => page.eval(() => document.querySelector('nav')!.textContent), { timeout: 15_000 }).toContain('Work')
    await show(page, 'Codes', 'GitHub')
    await press(page, 'Move to another vault')
    await answer(page, 'Move')
    await dialog(page, 'Master password of Still home')
    await give(page)
    await dialog(page, 'Master password of Work')
    await give(page)
    await closed(page)
    await shows(page, 'Moved', '[data-toasts]')
    await expect.poll(() => app.eval(() => vaults.entries(2).value.map(({ name, locked }) => ({ name, locked })))).toEqual([
      { name: 'GitHub', locked: true },
    ])

    expect(await codeOf(app.eval(next => vaults.copyToNewVault(1, {
      name: 'New',
      device: 'Laptop',
      password: modules.toUtf8(next),
      withTrash: false,
    }), NEXT))).toBe('Locked')
  })

  it('goes to a vault with new keys', async () => {
    await goToSettings(page, 'Backup and recovery')
    await press(page, 'Change password')
    await isOwner(page)
    await press(page, 'Someone may know it')
    await press(page, 'Continue')
    await press(page, 'Copy everything to a new vault')
    await setPassword(page, NEXT)
    await press(page, 'Create and copy')
    await dialog(page, 'Master password of Still home')
    await give(page)
    await closed(page)
    await shows(page, 'has 1 entry from Still home')
    await expect.poll(() => app.eval(() => vaults.entries(3).value.map(({ name, locked }) => ({ name, locked })))).toEqual([
      { name: 'My bank', locked: true },
    ])
    expect(await secretOf(app, 3, await app.eval(() => vaults.entries(3).value[0]!.id))).toBe('Locked')
    await page.eval(() => location.reload())
    await nav(page, 'Still home')
  })

  it('loses it for good only after a question', async () => {
    await show(page, 'Passwords', 'My bank')
    await press(page, 'Remove extra lock')
    await give(page)
    await closed(page)
    await expect.poll(async () => (await viewOf(app, 1, bank)).locked, { timeout: 15_000 }).toBe(false)
    expect(await secretOf(app, 1, bank)).toBe(SECOND)
    await press(page, 'Show')
    await shows(page, SECOND, 'article')
    // Earlier versions keep it.
    await press(page, 'Earlier versions')
    await shows(page, 'Earlier versions of', 'main')
    await inVersion(page, 1, 'Show')
    await dialog(page, QUESTION)
    await give(page)
    await closed(page)
    await press(page, 'Close')
  })
})

describe('an open form of an entry with the extra lock', () => {
  let browser: Browser
  let app: Page
  let page: Page
  let bank: string

  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: 'current' })
    app = await openApp(browser)
    await create(app, 'Home')
    await create(app, 'Work')
    bank = await addPassword(app, 1, 'Bank')
    await lockEntry(app, 1, bank)
    page = await browser.page(`vault.html#1/${bank}`)
  })
  beforeEach(() => page?.send('Page.bringToFront'))
  afterAll(() => browser?.close())

  const website = (address: string) => page.eval((address) => {
    const input = document.querySelector<HTMLInputElement>('#entry-website')!
    input.focus()
    input.value = address
    input.dispatchEvent(new Event('input', { bubbles: true }))
  }, address)

  it('is saved if it needs the key only after the question which value stays', async () => {
    await shows(page, 'Bank', 'article')
    await press(page, 'Edit')
    await fill(page, 'Name', 'Mine')
    await website('one.example')
    await app.eval(async (id) => {
      await (await modules.openForms(vaults).edit(1, id)).save({ name: 'Theirs' })
    }, bank)
    await press(page, 'Save')
    await dialog(page, 'elsewhere')
    await page.click('[role=dialog] [role=radio]')
    await answer(page, 'Save')
    await dialog(page, QUESTION)
    await give(page)
    await shows(page, 'Mine', 'article')
    await expect.poll(() => viewOf(app, 1, bank), { timeout: 15_000 }).toMatchObject({
      name: 'Mine',
      websites: [
        { address: 'https://one.example' },
      ],
    })
  })

  it('goes on to where the user wanted after the question', async () => {
    await press(page, 'Edit')
    await shows(page, 'Edit Mine', 'main')
    await website('two.example')
    await press(page, 'Lock Home')
    await answer(page, 'Save')
    await dialog(page, QUESTION)
    await give(page)
    await hasTitle(page, 'Unlock')
    await unlockWith(page, PASSWORD)
    await shows(page, 'two.example', 'article')
  })

  it('has its key also if the versions, which had it too, close behind it', async () => {
    await press(page, 'Edit')
    await press(page, 'Show password')
    await give(page)
    await expect.poll(() => page.eval(() => (document.activeElement as HTMLInputElement).value), { timeout: 15_000 }).toBe(FIRST)
    await page.type('!')
    await rest(page)
    await app.eval(() => vaults.lock(1))
    await hasTitle(page, 'Unlock')
    await unlockWith(page, PASSWORD)
    await press(page, 'Earlier versions')
    await give(page)
    await closed(page)
    await shows(page, '••••••••', 'main')
    await press(page, 'Go on with Edited password: Mine')
    await shows(page, 'Edit Mine', 'main')
    await page.eval(() => document.querySelector<HTMLInputElement>('#entry-secret')!.focus())
    await page.type('?')
    await rest(page)
    await lacks(page, 'Not kept for later')
    await closed(page)
  })

  it('asks for the key again after another vault has locked', async () => {
    await app.eval(() => vaults.lock(2))
    await page.eval(() => document.querySelector<HTMLInputElement>('#entry-secret')!.focus())
    await page.type('x')
    await shows(page, 'Not kept for later')
    await press(page, 'Try again')
    await give(page)
    await lacks(page, 'Not kept for later')
    await press(page, 'Save')
    await shows(page, 'Mine', 'article')
    expect(await opened(app, 1, bank)).toMatch(/x/)
    expect(await page.violations()).toEqual([])
  })
})

it('says that a part has no lock after another device had not heard of it', async () => {
  const server = await startServer()
  const browsers = await Promise.all([1, 2].map(() => launch({
    extension: 'test',
    chrome: 'current',
    hosts: ['http://127.0.0.1/*'],
  })))
  try {
    const [laptop, desktop] = await Promise.all(browsers.map(browser => openApp(browser))) as [Page, Page]
    await create(laptop, 'Home')
    const id = await addPassword(laptop, 1, 'Bank')
    const mail = await addPassword(laptop, 1, 'Mail')
    const invite = await server.invite()
    await laptop.eval((address, invite, password) => vaults.connect(1, {
      type: 'server',
      address,
      invite,
    }, 'first', {
      password: modules.toUtf8(password),
    }), server.address, invite, PASSWORD)
    const pairing = await laptop.eval(password => vaults.pairing(1, {
      password: modules.toUtf8(password),
    }), PASSWORD)
    if (pairing.type !== 'code')
      throw new Error(pairing.type)
    await desktop.eval(async (code, password, master) => {
      const joining = await vaults.prepareJoin({
        type: 'pairing',
        code: modules.toUtf8(code),
        password: modules.toUtf8(password),
      })
      await joining.join({
        password: modules.toUtf8(master),
      }, 'Desktop')
    }, pairing.code, pairing.password, PASSWORD)

    await server.kill()
    await desktop.eval(async (id, value) => {
      await (await modules.openForms(vaults).edit(1, id)).save({ secret: value })
    }, id, SECOND)
    await lockEntry(laptop, 1, id)
    await server.start()
    for (const page of [laptop, desktop, laptop])
      await page.eval(() => vaults.syncNow(1))
    await expect.poll(async () => (await viewOf(laptop, 1, id)), { timeout: 15_000 }).toMatchObject({ locked: true, partlyLocked: true })

    const page = await browsers[0]!.page(`vault.html#1/${id}`)
    await shows(page, 'A part of this entry is not locked', 'article')
    await press(page, 'Lock this part too')
    await give(page)
    await closed(page)
    await lacks(page, 'A part of this entry is not locked')
    await expect.poll(async () => (await viewOf(laptop, 1, id)), { timeout: 15_000 }).toMatchObject({ locked: true, partlyLocked: false })
    // Only a page that can be seen syncs.
    await laptop.send('Page.bringToFront')
    await expect.poll(() => laptop.eval(() => vaults.syncNow(1).then(({ type }) => type).catch(String)), { timeout: 15_000 }).toBe('synced')
    await desktop.eval(() => vaults.syncNow(1))
    expect(await secretOf(desktop, 1, id)).toBe('Locked')
    expect(await opened(desktop, 1, id)).toBe(SECOND)

    // This one had no other change there: only its earlier copies are left without the lock.
    await lockEntry(laptop, 1, mail)
    await laptop.eval(() => vaults.syncNow(1))
    await desktop.eval(() => vaults.syncNow(1))
    expect(await viewOf(desktop, 1, mail)).toMatchObject({ locked: true, partlyLocked: false, unsealedHere: true })
    const other = await browsers[1]!.page(`vault.html#1/${mail}`)
    await shows(other, 'Earlier copies and unsaved changes on this device', 'article')
    await press(other, 'Show')
    await give(other)
    await shows(other, FIRST, 'article')
    await lacks(other, 'Earlier copies and unsaved changes on this device')
    await expect.poll(async () => (await viewOf(desktop, 1, mail)).unsealedHere, { timeout: 15_000 }).toBeUndefined()

    /** Only a page that can be seen syncs. */
    const sync = async (page: Page) => {
      await page.send('Page.bringToFront')
      await expect.poll(() => page.eval(() => vaults.syncNow(1).then(({ type }) => type).catch(String)), { timeout: 15_000 }).toBe('synced')
    }
    // A page that has the key already seals them too, as soon as another one has brought the lock.
    const work = await addPassword(laptop, 1, 'Work')
    await sync(laptop)
    await sync(desktop)
    await desktop.eval((id, password) => vaults.openEntry(1, id, {
      password: modules.toUtf8(password),
    }), work, PASSWORD)
    await lockEntry(laptop, 1, work)
    await sync(laptop)
    const second = await openApp(browsers[1]!)
    await sync(second)
    await expect.poll(() => viewOf(second, 1, work), { timeout: 15_000 }).toMatchObject({ locked: true })
    await expect.poll(async () => (await viewOf(second, 1, work)).unsealedHere, { timeout: 15_000 }).toBeUndefined()

    // If that fails, it tries once and not for ever.
    const last = await addPassword(laptop, 1, 'Last')
    await sync(laptop)
    await sync(second)
    const worker = await testWorker(second)
    await worker.eval(() => workerModules.backups.damageRestore('history'))
    for (const holder of [desktop, second]) {
      await holder.eval((id, password) => vaults.openEntry(1, id, {
        password: modules.toUtf8(password),
      }), last, PASSWORD)
    }
    await lockEntry(laptop, 1, last)
    await sync(laptop)
    await sync(second)
    await expect.poll(() => viewOf(second, 1, last), { timeout: 15_000 }).toMatchObject({ locked: true, unsealedHere: true })
    const saves = () => second.eval(async () => ((await chrome.storage.local.get('mark-1'))['mark-1'] as { count: number }).count)
    await new Promise(resolve => setTimeout(resolve, 2000))
    const count = await saves()
    await new Promise(resolve => setTimeout(resolve, 1500))
    expect(await saves()).toBe(count)

    // Chrome itself writes down each request that failed.
    for (const one of [laptop, desktop, page, other])
      expect((await one.violations()).filter(text => !text.includes('net::ERR_CONNECTION'))).toEqual([])
  }
  finally {
    await Promise.all([
      ...browsers.map(browser => browser.close()),
      server.stop(),
    ])
  }
}, 120_000)
