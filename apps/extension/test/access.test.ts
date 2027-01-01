import type { Browser, Page } from '@local/browser-tests'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { axe } from '@local/browser-tests/axe'
import { cutOff } from '@local/browser-tests/cut-off'
import { afterAll, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { fill, openPopup, prepare, press, shows, text, unlockWith } from './daily-help'
import { backupWithPast, restore } from './entries-help'
import { PASSWORD } from './vault-help'

// The shipped popup and full page for people who see little, use no mouse, or hear the page. Each screen and dialog
// on its own, in all its states, is in `locals/ui/test/access.test.ts`.

const looks = ['calm', 'compact', 'large'] as const
const modes = ['light', 'dark'] as const

/** A profile with the vaults Work, 1, and Home, 2, which has a bit of everything. Its token has the extra lock. */
async function makeProfile(): Promise<string> {
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-access-'))
  const backup = await backupWithPast()
  await prepare(profile, ['Work'], async (page) => {
    await restore(page, backup)
    await page.eval(async (password) => {
      await vaults.run(2, 'addEntries', [
        {
          kind: 'token',
          edits: [
            { type: 'name', value: 'npm publish' },
            {
              type: 'token',
              value: modules.toUtf8('invented token'),
            },
          ],
        },
      ])
      const { id } = vaults.entries(2).value.find(({ kind }) => kind === 'token')!
      await vaults.openEntry(2, id, {
        password: modules.toUtf8(password),
      })
      await vaults.run(2, 'lockEntry', id)
      await chrome.storage.local.set({ last: 2 })
    }, PASSWORD)
  }, 'current')
  return profile
}

/** Every step is one or more clicks on names, or a function. */
type Step = [name: string, ...(string | ((page: Page) => Promise<unknown>))[]]

/** On a narrow page, that leads back first: only the list has the buttons. */
function nav(name: string) {
  return (page: Page) => expect.poll(() => page.eval((name) => {
    const found = Array.from(document.querySelectorAll<HTMLElement>('nav button')).find(({ ariaLabel, textContent }) => (ariaLabel ?? textContent).trim().startsWith(name))
    const back = Array.from(document.querySelectorAll<HTMLElement>('[data-back]')).findLast(button => button.checkVisibility())
    void (found ?? back)?.click()
    return !!found
  }, name), { message: name, timeout: 15_000 }).toBe(true)
}
/** The first entry of the list. On a narrow page, a button of its own opens it. */
const openEntry = (page: Page) => page.click('[role=row] [data-open], [role=row]:not(:has([data-open])) button')
/** On a narrow page, the settings have a list in place of their left column. */
function section(name: string) {
  return async (page: Page) => {
    if (await page.eval(() => !!document.querySelector('[role=combobox][aria-label=Settings]')))
      await page.click('[role=combobox][aria-label=Settings]')
    await press(page, name)
  }
}
const click = (selector: string) => (page: Page) => page.click(selector)
/** Until what fades in or out has done so. */
const rest = (page: Page) => page.eval(() => new Promise(resolve => setTimeout(resolve, 350)))

const has = (part: string) => (page: Page) => shows(page, part, 'body')
/** What is fading out still takes the clicks. */
async function escape(page: Page) {
  await page.key('Escape')
  await rest(page)
}

async function walk(page: Page, steps: Step[], look: (name: string) => Promise<void>): Promise<void> {
  for (const [name, ...actions] of steps) {
    for (const action of actions) {
      try {
        if (typeof action === 'string')
          await press(page, action)
        else
          await action(page)
      }
      catch (error) {
        throw new Error(`${name}, ${String(action)}: ${await text(page, 'body')}`, { cause: error })
      }
    }
    await rest(page)
    await look(name)
  }
}

/** From a locked vault, in the popup */
const inPopup: Step[] = [
  ['the lock screen'],
  [
    'its choice of times',
    click('[role=combobox]'),
    has('Every time'),
  ],
  [
    'a wrong password',
    escape,
    page => unlockWith(page, 'wrong'),
    has('Couldn’t unlock'),
  ],
  [
    'the codes',
    page => unlockWith(page, PASSWORD),
    has('GitHub'),
  ],
  ['a shown code', 'Show code for GitHub'],
  [
    'a copied code',
    'Copy code for GitHub',
    has('Code copied'),
  ],
  [
    'the vaults',
    click('h1 button'),
    has('Vault 01'),
  ],
  [
    'the passwords',
    escape,
    click('[role=tab]:nth-child(2)'),
  ],
  [
    'a shown password',
    'Show password for Mail',
    has('invented third value'),
  ],
  [
    'the tokens',
    click('[role=tab]:nth-child(3)'),
  ],
  [
    'the question about a locked entry',
    'Copy token for npm publish. Extra lock',
    has('has the extra lock'),
  ],
  [
    'its wrong answer',
    page => fill(page, 'Master password of Home', 'wrong'),
    page => page.key('Enter'),
    has('This is not the master password'),
  ],
  [
    'nothing found',
    escape,
    page => page.click('[type=search]'),
    page => page.type('zzz'),
    has('No matching tokens'),
  ],
  [
    'a new password',
    'Clear search',
    click('[role=tab]:nth-child(2)'),
    'Add a password',
  ],
  [
    'the generator',
    'Generate',
    has('Generate a password'),
  ],
  [
    'the question about changes',
    escape,
    page => fill(page, 'Name', 'Shop'),
    'Cancel',
    has('Save your changes?'),
  ],
  [
    'the passwords again',
    'Discard',
    has('Mail'),
  ],
]
/** In the full page, with the vault open */
const inPage: Step[] = [
  [
    'the codes',
    nav('Codes'),
    has('GitHub'),
  ],
  [
    'a code',
    openEntry,
    'Show notes',
  ],
  [
    'a conflict',
    nav('Passwords'),
    openEntry,
    has('Changed on two devices'),
  ],
  [
    'a form',
    'Edit',
    click('#entry-icon'),
  ],
  [
    'the generator',
    'Generate',
    has('Generate a password'),
  ],
  ['words', 'Words'],
  [
    'the question about changes',
    escape,
    page => fill(page, 'Name', 'Shop'),
    'Cancel',
    has('Save your changes?'),
  ],
  [
    'earlier versions',
    'Discard',
    'Earlier versions',
    has('Earlier versions of Bank'),
  ],
  [
    'moving',
    'Close',
    'Move to another vault',
    has('to another vault'),
  ],
  [
    'what the extra lock does',
    escape,
    'Add extra lock',
    has('What it can’t undo'),
  ],
  [
    'its question',
    'Continue',
    has('Master password of Home'),
  ],
  [
    'a locked entry',
    escape,
    nav('Tokens'),
    openEntry,
    has('Locked'),
  ],
  [
    'the question about it',
    'Show',
    has('has the extra lock'),
  ],
  [
    'its form',
    escape,
    'Edit',
    has('It has the extra lock'),
  ],
  [
    'the end of the extra lock',
    'Cancel',
    'Remove extra lock',
    has('Remove the extra lock from'),
  ],
  [
    'the trash',
    escape,
    nav('Trash'),
  ],
  [
    'the question before erasing',
    'Review before erasing',
    has('permanently?'),
  ],
  [
    'the look',
    escape,
    nav('Settings'),
  ],
  [
    'filling',
    section('Filling'),
  ],
  [
    'advanced',
    section('Advanced'),
  ],
  [
    'the vaults',
    section('Manage vaults'),
  ],
  [
    'a new name',
    'Rename Home',
    has('Vault name'),
  ],
  [
    'unlocking',
    escape,
    section('Unlocking'),
  ],
  [
    'the state of the backup',
    section('Backup and recovery'),
  ],
  [
    'import and export',
    section('Import and export'),
  ],
  ['the sources of an import', 'Import from another app'],
]

describe('every look', () => {
  let profile: string
  let browser: Browser
  let web: Page
  beforeAll(async () => {
    profile = await makeProfile()
    browser = await launch({ extension: 'shipped', chrome: 'current', profile })
    web = await browser.page('about:blank')
  })
  afterAll(async () => {
    await browser?.close()
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
  })

  async function choose(look: string, mode: string): Promise<void> {
    const setting = await browser.page('popup.html')
    await setting.eval(async (look, mode) => {
      await chrome.storage.local.set({
        look: { look, mode, colours: null },
      })
      await chrome.storage.session.clear()
    }, look, mode)
    await setting.close()
  }
  /** Goes through the popup and the full page, wide and narrow. */
  async function walkAll(look: (page: Page, where: string) => (name: string) => Promise<void>, prepared: (page: Page) => Promise<unknown> = async () => {}): Promise<void> {
    await browser.click(web)
    const popup = await browser.popup()
    await prepared(popup)
    await walk(popup, inPopup, look(popup, 'popup'))
    await popup.close()

    for (const width of [1200, 360]) {
      const page = await browser.page('vault.html#2')
      await page.send('Emulation.setDeviceMetricsOverride', {
        width,
        height: 800,
        deviceScaleFactor: 1,
        mobile: false,
      })
      await prepared(page)
      await walk(page, inPage, look(page, `${width} px`))
      await page.close()
    }
  }

  it.each(looks.flatMap(look => modes.map(mode => ({ look, mode }))))('has nothing that axe finds, and cuts no large text off: $look, $mode', async ({ look, mode }) => {
    await choose(look, mode)
    const found: string[] = []
    await walkAll((page, where) => async (name) => {
      expect(await page.eval(() => document.documentElement.dataset.look)).toBe(look)
      found.push(...(await axe(page)).map(text => `${where}, ${name}: ${text}`))
      if (mode === 'dark')
        return
      // As Chrome's setting for the size of the text does it
      await page.eval(async () => {
        document.documentElement.style.fontSize = '200%'
        await new Promise(resolve => setTimeout(resolve, 100))
      })
      found.push(...(await cutOff(page)).filter(Boolean).map(text => `${where}, ${name}: "${text}" is cut off`))
      if (await page.eval(() => document.documentElement.scrollWidth > innerWidth))
        found.push(`${where}, ${name}: wider than the page`)
      await page.eval(async () => {
        document.documentElement.style.fontSize = ''
        await new Promise(resolve => setTimeout(resolve, 100))
      })
    })
    expect(found).toEqual([])
  }, 240_000)

  it('shows everything, and where the focus is, with forced colours and without motion', async () => {
    await choose('calm', 'light')
    const found: string[] = []
    await walkAll((page, where) => async (name) => {
      // Of forced colours, axe sees only those of the background. The others are the user's own too.
      found.push(...(await axe(page)).filter(text => !text.startsWith('color-contrast')).map(text => `${where}, ${name}: ${text}`))
      found.push(...(await page.eval(() => {
        const element = document.activeElement!
        const { outlineStyle, outlineWidth } = getComputedStyle(element)
        return [
          element.matches(':focus-visible:not([tabindex="-1"])') && (outlineStyle === 'none' || outlineWidth === '0px') && `no ring: ${element.outerHTML.slice(0, 160)}`,
          document.getAnimations().length > 0 && 'something moves',
        ].filter(wrong => wrong !== false)
      })).map(text => `${where}, ${name}: ${text}`))
    }, page => page.send('Emulation.setEmulatedMedia', {
      features: [
        { name: 'forced-colors', value: 'active' },
        { name: 'prefers-reduced-motion', value: 'reduce' },
      ],
    }))
    expect(found).toEqual([])
  }, 120_000)
})

/** What a screen reader finds in a part of the page, in its order: roles and names, and where the focus is. */
async function heard(page: Page, selector: string): Promise<string[]> {
  const { root } = await page.send('DOM.getDocument')
  const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector })
  const { node: { backendNodeId } } = await page.send('DOM.describeNode', { nodeId })
  const { nodes } = await page.send('Accessibility.getFullAXTree')
  const byId = new Map<string, any>(nodes.map((node: any) => [node.nodeId, node]))
  const lines: string[] = []
  const quiet = [
    'none',
    'generic',
    'paragraph',
    'StaticText',
    'InlineTextBox',
    'LabelText',
  ]
  function add(node: any) {
    if (!node.ignored && !quiet.includes(node.role.value)) {
      const states = node.properties.filter(({ name, value }: any) =>
        ['focused', 'expanded', 'selected'].includes(name) && value.value === true)
      lines.push([
        node.role.value,
        node.name?.value && `"${node.name.value}"`,
        ...states.map(({ name }: any) => name),
      ].filter(Boolean).join(' '))
    }
    node.childIds.forEach((id: string) => byId.has(id) && add(byId.get(id)))
  }
  add(nodes.find((node: any) => node.backendDOMNodeId === backendNodeId))
  return lines
}
function focused(page: Page) {
  return page.eval(() => {
    const { ariaLabel, id, localName, textContent } = document.activeElement!
    const label = document.querySelector(`label[for="${id}"]`)?.textContent
    return localName === 'body'
      ? 'body'
      : (ariaLabel ?? label ?? textContent).trim()
  })
}
const hasFocus = (page: Page, name: string) => expect.poll(() => focused(page), { timeout: 15_000 }).toBe(name)
const isGone = (page: Page, layer: string) => expect.poll(() => page.eval(layer => !document.querySelector(layer), layer)).toBe(true)

describe('the daily path', () => {
  let profile: string
  let browser: Browser
  let web: Page
  beforeAll(async () => {
    profile = await makeProfile()
    browser = await launch({ extension: 'shipped', chrome: 'current', profile })
    web = await browser.page('about:blank')
  })
  beforeEach(async () => {
    const page = await browser.page('popup.html')
    await page.eval(() => chrome.storage.session.clear())
    await page.close()
  })
  afterAll(async () => {
    await browser?.close()
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
  })

  async function openList(): Promise<Page> {
    const popup = await openPopup(browser, web)
    await unlockWith(popup, PASSWORD)
    await shows(popup, 'GitHub')
    await hasFocus(popup, 'Search codes')
    return popup
  }

  it('has names, roles and an order that make sense in the popup', async () => {
    const popup = await openPopup(browser, web)
    await hasFocus(popup, 'Master password')
    expect(await heard(popup, 'main')).toMatchInlineSnapshot(`
      [
        "main",
        "form",
        "heading "Unlock Vault 02 Switch vault"",
        "button "Vault 02 Switch vault"",
        "textbox "Master password" focused",
        "button "Show Master password"",
        "combobox "Ask again after"",
        "button "Unlock"",
        "button "Use a recovery kit code"",
      ]
    `)
    await unlockWith(popup, PASSWORD)
    await hasFocus(popup, 'Search codes')
    expect(await text(popup, '[aria-live]')).not.toContain('is locked')
    expect(await heard(popup, 'main')).toMatchInlineSnapshot(`
      [
        "main",
        "sectionheader",
        "heading "02 Home Switch vault"",
        "button "02 Home Switch vault"",
        "button "Not backed up"",
        "button "Scan this page for a QR code"",
        "button "Open full page"",
        "button "Lock Home"",
        "tabpanel "Codes"",
        "searchbox "Search codes" focused",
        "button "Add a code"",
        "grid "Codes"",
        "row "Copy code for GitHub Show code for GitHub"",
        "gridcell "Copy code for GitHub"",
        "button "Copy code for GitHub"",
        "gridcell "Show code for GitHub"",
        "button "Show code for GitHub"",
        "tablist "Show"",
        "tab "Codes" selected",
        "tab "Passwords"",
        "tab "Tokens"",
      ]
    `)
    await popup.click('h1 button')
    await rest(popup)
    expect(await heard(popup, '[role=menu]')).toMatchInlineSnapshot(`
      [
        "menu "02 Home Switch vault" focused",
        "group "Vaults"",
        "menuitemradio "Vault 01 Locked"",
        "menuitemradio "02 Home Unlocked"",
      ]
    `)
    await popup.close()
  })

  it('has them in the full page', async () => {
    const page = await browser.page('vault.html#2')
    await unlockWith(page, PASSWORD)
    await shows(page, 'GitHub')
    await nav('Passwords')(page)
    await shows(page, 'Mail')
    await page.click('[role=row]:last-child button')
    await shows(page, 'Last changed')
    expect(await heard(page, '#app')).toMatchInlineSnapshot(`
      [
        "banner",
        "heading "y3p: Home"",
        "button "Review"",
        "button "Not now"",
        "navigation "Vaults and entries"",
        "button "Vault 01 locked"",
        "button "Home 02"",
        "button "Codes 1"",
        "button "Passwords 2"",
        "button "Tokens 1"",
        "button "Trash 2"",
        "button "Back up now"",
        "button "Lock Home"",
        "button "Settings"",
        "region "Entries"",
        "searchbox "Search passwords" focused",
        "button "Import"",
        "button "Add a password"",
        "grid "Passwords"",
        "row "Bank"",
        "gridcell "Bank"",
        "button "Bank"",
        "row "Mail"",
        "gridcell "Mail" selected",
        "button "Mail"",
        "main",
        "article",
        "heading "Mail"",
        "button "Copy"",
        "button "Show"",
        "button "Edit"",
        "DescriptionList",
        "term "Notes"",
        "definition",
        "button "Show notes"",
        "term "Last changed"",
        "definition",
        "definition",
        "button "Earlier versions"",
        "button "Move to another vault"",
        "button "Add extra lock"",
      ]
    `)
    await press(page, 'Edit')
    await hasFocus(page, 'Name')
    expect(await heard(page, 'main')).toMatchInlineSnapshot(`
      [
        "main",
        "region "Edit Mail"",
        "heading "Edit Mail"",
        "button "Cancel"",
        "button "Save"",
        "textbox "Name" focused",
        "textbox "Account"",
        "textbox "Password"",
        "button "Show password"",
        "button "Generate"",
        "group "Websites"",
        "textbox "Website"",
        "combobox "Match"",
        "button "Change icon and colour"",
        "button "Add recovery codes"",
        "button "Show notes"",
        "button "View earlier versions"",
        "button "Move to trash"",
        "button "Move to another vault"",
      ]
    `)
    await page.close()
  })

  it('closes only the top layer of the popup with Escape, and the popup at the end', async () => {
    const popup = await openList()
    await popup.click('h1 button')
    await shows(popup, 'Vault 01', '[role=menu]')
    await popup.key('Escape')
    await isGone(popup, '[role=menu]')
    await hasFocus(popup, '02HomeSwitch vault')

    await press(popup, 'Add a code')
    await hasFocus(popup, 'Name')
    await fill(popup, 'Name', 'Shop')
    await popup.click('[role=combobox]')
    await expect.poll(() => popup.eval(() => !!document.querySelector('[role=listbox]'))).toBe(true)
    await popup.key('Escape')
    await isGone(popup, '[role=listbox]')
    expect(await popup.eval(() => document.querySelector('[role=alertdialog]'))).toBe(null)
    await popup.key('Escape')
    await hasFocus(popup, 'Keep editing')
    await popup.key('Escape')
    await isGone(popup, '[role=alertdialog]')
    await shows(popup, 'Add code to Home')
    await popup.key('Escape')
    await press(popup, 'Discard')
    await hasFocus(popup, 'Search codes')

    await popup.type('zzz')
    await shows(popup, 'No matching codes')
    await popup.key('Escape')
    await shows(popup, 'GitHub')
    await popup.key('Escape')
    await popup.closed()
  })

  it('keeps the focus somewhere sensible', async () => {
    const page = await browser.page('vault.html#2')
    await hasFocus(page, 'Master password')
    await unlockWith(page, PASSWORD)
    await hasFocus(page, 'Search codes')
    await nav('Passwords')(page)
    await expect.poll(() => page.eval(() => document.querySelector('input')!.placeholder)).toBe('Search passwords')
    await page.click('[role=row]:last-child button')
    await press(page, 'Move to another vault')
    await hasFocus(page, 'Cancel')
    await escape(page)
    await hasFocus(page, 'Move to another vault')

    await press(page, 'Edit')
    await hasFocus(page, 'Name')
    await press(page, 'Generate')
    await shows(page, 'Generate a password', 'body')
    await escape(page)
    await hasFocus(page, 'Generate')
    await press(page, 'Move to trash')
    await hasFocus(page, 'Search passwords')
    await press(page, 'Undo')
    await hasFocus(page, 'Edit')

    await nav('Trash')(page)
    await hasFocus(page, 'Trash')
    await press(page, 'Review before erasing')
    await hasFocus(page, 'Keep in trash')
    await escape(page)
    await hasFocus(page, 'Review before erasing')

    await nav('Vault 01')(page)
    await hasFocus(page, 'Master password')
    await nav('Home')(page)
    await expect.poll(() => focused(page)).not.toBe('body')
    await page.close()
  })
})
