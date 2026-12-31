import type { Browser, Page } from '@local/browser-tests'
import { setTimeout as sleep } from 'node:timers/promises'
import { ANY_SITE, launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { fill, press, shows, text } from './daily-help'
import { closePages, create, openApp } from './vault-help'

// Filling with the button of the real popup, and the question after a copy. All names and passwords are invented.

const LOGIN = '<form><input name=user autocomplete=username><input name=pass type=password></form>'
const ACCOUNT = '<input name=user autocomplete=username>'
const CODE = '<input name=code autocomplete=one-time-code>'

interface NewEntry {
  kind: 'code' | 'password'
  name: string
  account?: string
  website?: string
}

let browser: Browser
let app: Page
const opened: Page[] = []
beforeAll(async () => {
  browser = await launch({ extension: 'test', chrome: 'current', args: ANY_SITE })
})
afterEach(async () => {
  for (const page of opened.splice(0)) {
    if (await page.isOpen())
      await page.close()
  }
  await closePages()
})
afterAll(() => browser?.close())

async function add(number: number, entry: NewEntry): Promise<void> {
  await app.eval((number, { kind, name, account, website }) => vaults.run(number, 'addEntries', [
    {
      kind,
      edits: [
        { type: 'name', value: name },
        ...(website
          ? [
              { type: 'addWebsite' as const, address: website, subdomains: false },
            ]
          : []),
        ...(account
          ? [
              { type: 'account' as const, value: account },
            ]
          : []),
        kind === 'code'
          ? {
              type: 'otp' as const,
              secret: new Uint8Array(20).fill(7),
              algorithm: 'sha1' as const,
              digits: 6,
              period: 30,
            }
          : {
              type: 'password' as const,
              value: modules.toUtf8('invented password'),
            },
      ],
    },
  ]), number, entry)
}

/** A new page of the app, and a web page with the address that the entries get. */
async function start(body: string, entries: (website: string) => NewEntry[]): Promise<{ number: number, website: string, page: Page }> {
  app = await openApp(browser)
  const number = await create(app, 'Home')
  await app.eval(number => chrome.storage.local.set({ last: number }), number)
  const site = await browser.site({ '/': body }, { secure: true })
  const url = site.url('/', 'shop.example')
  const website = new URL(url).origin
  for (const entry of entries(website))
    await add(number, entry)
  const page = await browser.page(url)
  opened.push(page)
  return { number, website, page }
}

/** The shipped popup, although the other tests here put their own page there. */
async function popupOn(page: Page): Promise<Page> {
  await app.eval(() => chrome.action.setPopup({ popup: 'popup.html' }))
  await browser.click(page)
  const popup = await browser.popup()
  opened.push(popup)
  return popup
}

const valuesIn = (page: Page) => page.eval(() => Object.fromEntries(Array.from(document.querySelectorAll('input'), input => [input.name, input.value])))
const clickFill = (popup: Page) => popup.click('[role=row] [role=gridcell]:last-child button')

describe('the button of the popup', () => {
  it('stands at the entries for the page, which come first, and fills', async () => {
    const { website, page } = await start(LOGIN, website => [
      { kind: 'password', name: 'Alpha' },
      {
        kind: 'password',
        name: 'Zebra',
        account: 'ada',
        website,
      },
    ])
    const popup = await popupOn(page)
    await press(popup, 'Passwords')
    await shows(popup, `Fill on ${website.slice(8)}`)
    const rows = await popup.eval(() => Array.from(document.querySelectorAll('[role=row]'), row => row.querySelector('b')!.textContent))
    expect(rows).toEqual(['Zebra', 'Alpha'])
    expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    await clickFill(popup)
    await shows(popup, `Filled on ${website.slice(8)}.`)
    expect(await valuesIn(page)).toEqual({ user: 'ada', pass: 'invented password' })
    expect(await text(popup)).not.toContain('invented password')
  })

  it('shows the passwords first if only these fit the page', async () => {
    const { website, page } = await start(LOGIN, website => [
      { kind: 'code', name: 'Code of another' },
      { kind: 'password', name: 'One', website },
      { kind: 'password', name: 'Two', website },
    ])
    const popup = await popupOn(page)
    await shows(popup, `Fill on ${website.slice(8)}`)
    await shows(popup, 'Two')
    // What the user chooses stays.
    await press(popup, 'Codes')
    await shows(popup, 'Code of another')
  })

  it('keeps "Code copied." in sight above the question', async () => {
    const { page } = await start(LOGIN, () => ['A', 'B', 'C', 'D', 'E', 'F', 'G'].map(name => ({ kind: 'code' as const, name })))
    const popup = await popupOn(page)
    await shows(popup, 'G')
    await popup.click('[role=row]:nth-child(6) b')
    await shows(popup, 'Allow filling F on')
    await expect.poll(() => popup.eval(() => {
      const said = Array.from(document.querySelectorAll('[role=row] *')).find(({ textContent, children }) => !children.length && textContent.includes('Code copied'))
      const { top, bottom } = said!.getBoundingClientRect()
      const list = said!.closest('[role=grid]')!.parentElement!.getBoundingClientRect()
      return top >= list.top && bottom <= list.bottom
    })).toBe(true)
  })

  it('fills on a website that was typed into the form', async () => {
    const { number, website, page } = await start(LOGIN, () => [])
    const vault = await browser.page(`vault.html#${number}`)
    opened.push(vault)
    // The vaults of the tests before come a moment later, and move what is below them.
    await expect.poll(() => vault.eval(() => Array.from(document.querySelectorAll('nav button')).filter(button => /^(?:Home|Vault)/.test(button.textContent.trim())).length), { timeout: 15_000 }).toBe(number)
    await press(vault, 'Passwords 0')
    await press(vault, 'Add a password')
    await fill(vault, 'Name', 'Shop')
    await fill(vault, 'Password', 'typed password')
    await fill(vault, 'Website', website.slice(8))
    await press(vault, 'Save')
    await shows(vault, website.slice(8), 'article')
    // A second one, beside one that is saved.
    await press(vault, 'Edit')
    await fill(vault, 'Another website', 'other.example')
    // It is in a draft too.
    await expect.poll(() => app.eval(async number => (await vaults.run(number, 'listDrafts')).length, number)).toBe(1)
    await press(vault, 'Save')
    await shows(vault, 'other.example', 'article')

    await vault.close()
    const popup = await popupOn(page)
    await press(popup, 'Passwords')
    await shows(popup, `Fill on ${website.slice(8)}`)
    await clickFill(popup)
    await expect.poll(async () => (await valuesIn(page)).pass).toBe('typed password')
  })

  it('says that an entry without an account has nothing for a page that asks only for that', async () => {
    const { page } = await start(ACCOUNT, website => [
      { kind: 'password', name: 'Shop', website },
    ])
    const popup = await popupOn(page)
    await press(popup, 'Passwords')
    await shows(popup, 'Fill on')
    await clickFill(popup)
    await shows(popup, 'This entry has nothing for this page.')
    expect(await valuesIn(page)).toEqual({ user: '' })
    await press(popup, 'OK')
    await expect.poll(() => text(popup)).not.toContain('This entry has nothing')
  })

  it('fills nothing after the page was replaced by another website, and says so', async () => {
    const { page } = await start(CODE, website => [
      { kind: 'code', name: 'Shop', website },
    ])
    const other = await browser.site({ '/': CODE }, { secure: true })
    const popup = await popupOn(page)
    await shows(popup, 'Fill on')
    await page.eval(url => void (location.href = url), other.url('/', 'other.example'))
    await expect.poll(() => page.eval(() => location.hostname).catch(() => '')).toBe('other.example')
    await clickFill(popup)
    await expect.poll(() => text(popup), { timeout: 15_000 }).toMatch(/The page changed\. Nothing was filled\.|Chrome gave y3p no access/)
    expect(await valuesIn(page)).toEqual({ code: '' })
  })

  it('leads to another open vault that has an entry for the page', async () => {
    const { number, website, page } = await start(CODE, () => [])
    const second = await create(app, 'Work')
    await add(second, { kind: 'code', name: 'Shop', website })
    await app.eval(number => chrome.storage.local.set({ last: number }), number)
    const popup = await popupOn(page)
    await press(popup, `Work has an entry for ${website.slice(8)}`)
    await shows(popup, 'Fill on')
    expect(await text(popup)).not.toContain('has an entry for')
  })
})

describe('the popup of the right-click menu', () => {
  /** As the background worker leaves it. The click on the button gives the access that a click in the menu gives. */
  async function pickOn(page: Page): Promise<Page> {
    await app.eval(() => modules.keepProblem({ problem: null, kind: 'password', picks: true }))
    return await popupOn(page)
  }

  it('fills the entry that is clicked, and after that copies again', async () => {
    const { website, page } = await start(LOGIN, website => [
      {
        kind: 'password',
        name: 'Shop',
        account: 'ada',
        website,
      },
    ])
    const popup = await pickOn(page)
    await shows(popup, `Choose an entry to fill on ${website.slice(8)}`)
    expect(await text(popup)).not.toContain('No entry here is for this website')
    await popup.click('[role=row] b')
    await shows(popup, `Filled on ${website.slice(8)}.`)
    expect(await valuesIn(page)).toEqual({ user: 'ada', pass: 'invented password' })
    await expect.poll(() => text(popup)).not.toContain('Choose an entry')
  })

  it('asks before it fills an entry of another website, and fills nothing after a no', async () => {
    const { number, website, page } = await start(LOGIN, () => [
      {
        kind: 'password',
        name: 'Elsewhere',
        website: 'https://elsewhere.example',
      },
    ])
    const popup = await pickOn(page)
    await shows(popup, 'No entry here is for this website yet')
    await popup.click('[role=row] b')
    await shows(popup, 'This entry is for elsewhere.example.')
    await press(popup, 'Don’t allow')
    expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    await popup.click('[role=row] b')
    await shows(popup, 'Allow and fill')
    // A click at once does not count.
    await sleep(800)
    await press(popup, 'Allow and fill')
    await expect.poll(async () => (await valuesIn(page)).pass).toBe('invented password')
    await expect.poll(() => app.eval(number => vaults.entries(number).value[0]!.websites.map(({ address }) => address).sort(), number))
      .toEqual(['https://elsewhere.example', website].sort())
  })
})

describe('the popup of the shortcut', () => {
  const PASSWORD = 'invented password'
  const websites = (number: number) => app.eval(number => vaults.entries(number).value[0]!.websites.map(({ address }) => address), number)
  /** Pressed as a real key, on a page with a login that no entry is for. */
  async function pressOn(entry: Partial<NewEntry> = {}) {
    const started = await start(LOGIN, () => [
      {
        kind: 'password',
        name: 'Shop',
        account: 'ada',
        ...entry,
      },
    ])
    await app.eval(() => chrome.action.setPopup({ popup: 'popup.html' }))
    await started.page.key('F', { alt: true, shift: true })
    const popup = await browser.popup()
    opened.push(popup)
    await shows(popup, `Choose an entry to fill on ${started.website.slice(8)}`)
    return { ...started, popup }
  }

  it('copies with Enter and asks, and a second Enter allows the website and fills', async () => {
    const { number, website, page, popup } = await pressOn()
    await popup.type('sho')
    await popup.key('Enter')
    await shows(popup, `Allow filling Shop on ${website.slice(8)}?`)
    await shows(popup, 'Password copied.')
    // The same press must not be the answer too.
    await sleep(1000)
    await shows(popup, `Allow filling Shop on ${website.slice(8)}?`)
    expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    expect(await websites(number)).toEqual([])
    await popup.key('Enter')
    await shows(popup, `Filled on ${website.slice(8)}.`)
    expect(await valuesIn(page)).toEqual({ user: 'ada', pass: PASSWORD })
    await expect.poll(() => websites(number)).toEqual([website])
    await expect.poll(() => text(popup), { timeout: 10_000 }).not.toContain('Filled on')
    expect(await text(popup)).not.toContain('Password copied.')
  })

  it('gives the focus back to the search field, also if nothing had it', async () => {
    const { popup } = await pressOn()
    await popup.eval(() => (document.activeElement as HTMLElement).blur())
    await popup.click('[role=row] b')
    await shows(popup, 'Allow filling Shop on')
    await popup.key('Escape')
    await expect.poll(() => popup.eval(() => (document.activeElement as HTMLInputElement).type)).toBe('search')
    expect(await text(popup)).not.toContain('Allow filling')
  })

  it('counts the time anew when the question to remember becomes the one to fill', async () => {
    const { page } = await start(CODE, () => [
      { kind: 'code', name: 'Shop', website: 'https://elsewhere.example' },
    ])
    await app.eval(() => chrome.action.setPopup({ popup: 'popup.html' }))
    await page.key('F', { alt: true, shift: true })
    const popup = await browser.popup()
    opened.push(popup)
    await shows(popup, 'Choose an entry')
    await popup.eval(() => {
      const { clipboard } = navigator
      const write = clipboard.writeText.bind(clipboard)
      clipboard.writeText = () => {
        clipboard.writeText = write
        return Promise.reject(new Error('Refused'))
      }
    })
    await popup.click('[role=row] b')
    await shows(popup, 'Try again')
    await press(popup, 'Don’t allow')
    await press(popup, 'Try again')
    await shows(popup, 'Allow filling Shop on')
    expect(await text(popup)).not.toContain('Fill once')
    await sleep(800)
    // In one go: the click on the entry, and one on the button that this brings.
    await popup.eval(async () => {
      document.querySelector<HTMLElement>('[role=row] b')!.click()
      await new Promise(resolve => setTimeout(resolve))
      Array.from(document.querySelectorAll('button')).find(({ textContent }) => textContent.trim() === 'Fill once')!.click()
    })
    await sleep(300)
    expect(await valuesIn(page)).toEqual({ code: '' })
    await shows(popup, 'This entry is for elsewhere.example.')
    expect(await popup.eval(() => document.activeElement!.textContent.trim())).toBe('Don’t allow')
  })

  it('takes a second click on the entry as a yes', async () => {
    const { number, website, page, popup } = await pressOn()
    await popup.click('[role=row] b')
    await shows(popup, 'Allow filling Shop on')
    await popup.click('[role=row] b')
    await expect.poll(async () => (await valuesIn(page)).pass).toBe(PASSWORD)
    await expect.poll(() => websites(number)).toEqual([website])
  })

  it.each(['a click with Ctrl', 'Enter with Ctrl', 'the button'])('fills once with %s, and remembers nothing', async (how) => {
    const { number, page, popup } = await pressOn()
    if (how === 'a click with Ctrl') {
      await popup.click('[role=row] b', { ctrl: true })
    }
    else if (how === 'Enter with Ctrl') {
      await popup.type('sho')
      await popup.key('Enter', { ctrl: true })
    }
    else {
      await popup.click('[role=row] b')
      await press(popup, 'Fill once')
    }
    await expect.poll(() => valuesIn(page)).toEqual({ user: 'ada', pass: PASSWORD })
    await shows(popup, 'Filled on')
    expect(await websites(number)).toEqual([])
  })

  it('fills an entry of another website only with a button of the question', async () => {
    const { number, page, popup } = await pressOn({ website: 'https://elsewhere.example' })
    await popup.click('[role=row] b', { ctrl: true })
    await shows(popup, 'This entry is for elsewhere.example.')
    await popup.click('[role=row] b')
    await popup.click('[role=row] b', { ctrl: true })
    // The main answer is no.
    await popup.key('Enter')
    await expect.poll(() => text(popup)).not.toContain('This entry is for')
    expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    await popup.click('[role=row] b')
    await shows(popup, 'Fill once')
    await sleep(800)
    await press(popup, 'Fill once')
    await expect.poll(async () => (await valuesIn(page)).pass).toBe(PASSWORD)
    expect(await websites(number)).toEqual(['https://elsewhere.example'])
  })

  it('keeps the warning after Enter on an entry of another website', async () => {
    const { page, popup } = await pressOn({ website: 'https://elsewhere.example' })
    await popup.type('sho')
    await popup.key('Enter')
    await sleep(1000)
    await shows(popup, 'This entry is for elsewhere.example.')
    await popup.key('Enter')
    await expect.poll(() => text(popup)).not.toContain('This entry is for')
    expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
  })

  it('asks about the entry as it is now', async () => {
    const { number, page, popup } = await pressOn()
    await popup.click('[role=row] b')
    await shows(popup, 'Allow filling Shop on')
    await app.eval(number => vaults.run(number, 'addWebsite', vaults.entries(number).value[0]!.id, 'https://elsewhere.example'), number)
    await shows(popup, 'This entry is for elsewhere.example.')
    await popup.key('Enter')
    await expect.poll(() => text(popup)).not.toContain('Allow filling')
    await popup.click('[role=row] b')
    await shows(popup, 'Allow filling Shop on')
    await app.eval(number => vaults.run(number, 'trash', [vaults.entries(number).value[0]!.id]), number)
    await expect.poll(() => text(popup)).not.toContain('Allow filling')
    expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
  })

  it('only copies when copying is tried again, and forgets the question with the list', async () => {
    const { number, page, popup } = await pressOn()
    await popup.eval(() => {
      const { clipboard } = navigator
      const write = clipboard.writeText.bind(clipboard)
      clipboard.writeText = () => {
        clipboard.writeText = write
        return Promise.reject(new Error('Refused'))
      }
    })
    await popup.click('[role=row] b')
    await press(popup, 'Try again')
    await shows(popup, 'Password copied.')
    await shows(popup, 'Allow filling Shop on')
    expect(await valuesIn(page)).toEqual({ user: '', pass: '' })
    expect(await websites(number)).toEqual([])
    await press(popup, 'Codes')
    await expect.poll(() => text(popup)).not.toContain('Allow filling')
  })

  it('only copies an entry of a kind that the page does not ask for', async () => {
    const { page } = await start(LOGIN, () => [
      { kind: 'code', name: 'Shop', website: 'https://elsewhere.example' },
      { kind: 'password', name: 'Shop' },
    ])
    await app.eval(() => chrome.action.setPopup({ popup: 'popup.html' }))
    await page.key('F', { alt: true, shift: true })
    const popup = await browser.popup()
    opened.push(popup)
    await shows(popup, 'Choose an entry')
    await press(popup, 'Codes')
    await expect.poll(() => text(popup)).not.toContain('Choose an entry')
    await popup.click('[role=row] b')
    await shows(popup, 'Code copied.')
    await expect.poll(() => text(popup)).toContain('Allow filling')
    expect(await text(popup)).not.toContain('Fill once')
  })
})

it('says once why the shortcut filled nothing', async () => {
  const { page } = await start('<p>Nothing here</p>', website => [
    { kind: 'code', name: 'Shop', website },
  ])
  await app.eval(() => chrome.action.setPopup({ popup: 'popup.html' }))
  await page.key('F', { alt: true, shift: true })
  const popup = await browser.popup()
  await shows(popup, 'Nothing to fill was found on this page.')
  await popup.close()
  const next = await popupOn(page)
  await shows(next, 'Shop')
  expect(await text(next)).not.toContain('Nothing to fill')
})

describe('after a code was copied', () => {
  /** The question lives in a popup of the tests: the real one gets it with copying. */
  async function ask(page: Page, number: number): Promise<Page> {
    await page.send('Page.bringToFront')
    await app.eval(() => chrome.action.setPopup({ popup: 'test.html' }))
    await browser.click(page)
    const popup = await browser.popup('test.html')
    opened.push(popup)
    await expect.poll(() => popup.eval(() => 'modules' in globalThis)).toBe(true)
    await popup.eval(() => void (globalThis.vaults = modules.openVaults()))
    await expect.poll(() => popup.eval(() => vaults.isReady.value)).toBe(true)
    await popup.eval(async (number) => {
      const { effectScope, ref } = modules.vue
      const current = ref(vaults.views.value.find(view => view.number === number)!)
      const fill = effectScope().run(() => modules.useFill(vaults, modules.useLocked(vaults), current))!
      Object.assign(globalThis, { current, fill })
      await fill.copied(vaults.entries(number).value[0]!.id)
    }, number)
    return popup
  }
  type Fill = ReturnType<typeof modules.useFill>
  const question = (popup: Page) => popup.eval(() => (globalThis as unknown as { fill: Fill }).fill.asked.value?.website ?? null)
  const websites = (number: number) => app.eval(number => vaults.entries(number).value[0]!.websites, number)

  it('asks about a new website, and a yes allows only this address', async () => {
    const { number, website, page } = await start(CODE, () => [
      { kind: 'code', name: 'Shop' },
    ])
    const popup = await ask(page, number)
    expect(await question(popup)).toBe(website)
    expect(await websites(number)).toEqual([])
    await popup.eval(() => (globalThis as unknown as { fill: Fill }).fill.allow())
    expect(await question(popup)).toBeNull()
    await expect.poll(() => websites(number)).toEqual([
      { address: website, subdomains: false },
    ])
  })

  it('changes nothing after a no', async () => {
    const { number, page } = await start(CODE, () => [
      { kind: 'code', name: 'Shop', website: 'https://elsewhere.example' },
    ])
    const popup = await ask(page, number)
    expect(await question(popup)).not.toBeNull()
    await popup.eval(() => (globalThis as unknown as { fill: Fill }).fill.refuse())
    expect(await question(popup)).toBeNull()
    expect(await websites(number)).toEqual([
      { address: 'https://elsewhere.example', subdomains: false },
    ])
  })

  it('keeps the question if the answer was not saved', async () => {
    const { number, website, page } = await start(CODE, () => [
      { kind: 'code', name: 'Shop' },
    ])
    const popup = await ask(page, number)
    await popup.eval(() => {
      const { run } = vaults
      vaults.run = (async () => {
        vaults.run = run
        throw Object.assign(new Error('NotSaved'), { code: 'NotSaved' })
      }) as typeof run
    })
    await popup.eval(() => (globalThis as unknown as { fill: Fill }).fill.allow())
    expect(await question(popup)).toBe(website)
    await popup.eval(() => (globalThis as unknown as { fill: Fill }).fill.allow())
    await expect.poll(() => websites(number)).toEqual([
      { address: website, subdomains: false },
    ])
  })

  it('does not ask about a known website, or if the user does not want it, and forgets the question with the vault', async () => {
    const { number, page } = await start(CODE, website => [
      { kind: 'code', name: 'Shop', website },
    ])
    const popup = await ask(page, number)
    expect(await question(popup)).toBeNull()
    await popup.close()

    const { number: other, page: second } = await start(CODE, () => [
      { kind: 'code', name: 'Shop' },
    ])
    const asking = await ask(second, other)
    expect(await question(asking)).not.toBeNull()
    await asking.eval(() => {
      const { current } = globalThis as unknown as { current: { value: object } }
      current.value = { ...current.value, open: false }
    })
    expect(await question(asking)).toBeNull()
    await asking.close()

    await app.eval(() => vaults.changeDeviceSettings({ rememberWebsites: false }))
    const silent = await ask(second, other)
    expect(await question(silent)).toBeNull()
    await app.eval(() => vaults.changeDeviceSettings({ rememberWebsites: true }))
  })
})
