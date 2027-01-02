import type { Browser, Page } from '@local/browser-tests'
import { axe } from '@local/browser-tests/axe'
import { cutOff } from '@local/browser-tests/cut-off'
import { afterAll, beforeAll, expect, inject, it } from 'vitest'
import { states } from '../dev/daily-data'
import { lockedStates } from '../dev/locked-data'
import { dialogs, passkeyStates } from '../dev/site-passkeys.data'
import { lines } from '../dev/sync-data'
import { storeProblems } from '../dev/vaults-data'
import { webStates } from '../dev/web-data'
import { asPhone, inLook, start } from './helpers'

// Every screen, in each of its states: what axe finds, wide and narrow, and what is cut off with text of twice the
// size. What only appears after a click, such as dialogs, is in `apps/extension/test/access.test.ts`.

let browser: Browser
beforeAll(async () => {
  browser = await start()
})
afterAll(() => browser?.close())

async function resize(page: Page, width: number, height: number): Promise<void> {
  await page.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  // What follows the size does that in the next frames.
  await page.eval(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))))
}

async function check(page: Page, name: string, sizes: [number, number][], bothModes = false): Promise<string[]> {
  const found: string[] = []
  // A dialog that is still fading in has other colours.
  await page.eval(async () => {
    await Promise.all(document.getAnimations()
      .filter(animation => animation.effect?.getComputedTiming().endTime !== Infinity)
      .map(({ finished }) => finished.catch(() => {})))
  })
  // Only the colours differ in the dark.
  const isDark = inject('mode') === 'dark'
  const isTranslated = inject('language') !== 'en'
  // Another language has the same roles and colours, and only other texts.
  for (const [width, height] of isTranslated
    ? []
    : isDark && !bothModes
      ? sizes.slice(0, 1)
      : sizes) {
    await resize(page, width, height)
    found.push(...(await axe(page, { colours: isDark })).map(text => `${name}, ${width} px: ${text}`))
  }
  if (isDark && !bothModes)
    return found
  // As Chrome's setting for the size of the text does it
  await page.eval(() => {
    document.documentElement.style.fontSize = '200%'
  })
  for (const [width, height] of sizes) {
    await resize(page, width, height)
    // Fields without an id are radio buttons, which have no text.
    found.push(...(await cutOff(page)).filter(Boolean).map(text => `${name}, ${width} px, large text: "${text}" is cut off`))
    if (await page.eval(() => document.documentElement.scrollWidth) > width)
      found.push(`${name}, ${width} px, large text: wider than the page`)
  }
  await page.eval(() => {
    document.documentElement.style.fontSize = ''
  })
  return found
}

const PAGE: [number, number][] = [
  [1200, 900],
  [360, 700],
]

it('of the popup', async () => {
  const found: string[] = []
  for (const [state, { asks }] of Object.entries(states)) {
    const page = await browser.page(`${inLook('daily.html')}&state=${state}`)
    await expect.poll(() => page.eval(() => !!document.querySelector('main')?.textContent.trim())).toBe(true)
    if (asks)
      await expect.poll(() => page.eval(() => !!document.querySelector('[role=dialog]'))).toBe(true)
    found.push(...await check(page, state, [
      [420, 560],
    ]))
    await page.close()
  }
  expect(found).toEqual([])
}, 180_000)

it('of passkeys for websites', async () => {
  const found: string[] = []
  for (const state of passkeyStates) {
    const page = await browser.page(`${inLook('site-passkeys.html')}&state=${state}`)
    if (dialogs.includes(state))
      await expect.poll(() => page.eval(() => !!document.querySelector('[role=dialog]'))).toBe(true)
    found.push(...await check(page, state, [
      [400, 560],
      [360, 700],
    ], true))
    await page.close()
  }
  expect(found).toEqual([])
}, 180_000)

/** By what is pressed for each state of the full page on a phone */
const phone: Record<string, string[]> = {
  'the list': [],
  'an entry': ['[data-open]'],
  'recovery codes': ['[data-open]', 'main dl > div:nth-child(2) button'],
  'a form': ['[data-open]', 'main [data-focus]'],
  'a form with recovery codes': ['[data-open]', 'main [data-focus]', '#entry-icon + button'],
  'earlier versions': ['[data-open]', 'main dl > div:last-child button'],
  'the trash': ['nav [aria-label]:nth-of-type(1)'],
  'the lock screen': ['nav [aria-label]:nth-of-type(3)'],
}

it('of the full page on a phone', async () => {
  const found: string[] = []
  for (const [state, presses] of Object.entries(phone)) {
    const page = await browser.page(`${inLook('page.html')}&drafts`)
    await asPhone(page, 360, 700)
    for (const selector of presses) {
      await expect.poll(() => page.eval((selector) => {
        const button = document.querySelector<HTMLElement>(selector)
        button?.click()
        return !!button
      }, selector), { message: `${state}: ${selector}` }).toBe(true)
    }
    found.push(...await check(page, state, [
      [390, 844],
      [360, 700],
    ]))
    await page.close()
  }
  expect(found).toEqual([])
}, 180_000)

const setup = {
  Welcome: [''],
  CreateVault: ['', 'passwords', 'failed'],
  ChooseKit: ['', 'later'],
  ShowKit: ['', 'strict'],
  CheckKit: [''],
  SkipKit: ['', 'replaced'],
  Home: ['', 'behind', 'noKit'],
  ExportBackup: [
    '',
    'saved',
    'handed',
    'noKit',
    'empty',
    'failed',
    'download',
  ],
  SkipExport: [''],
  OpenBackup: [
    '',
    'strict',
    'noFile',
    'wrong',
    'damaged',
  ],
  RestoreHere: ['', 'strict'],
}
const vaults = {
  CompareCopies: [
    '',
    'earlier',
    'none',
    'fromTrash',
    'locked',
    'tooLarge',
    'newer',
    'unknown',
    'removed',
    'device',
  ],
  OpenAsSeparate: [
    '',
    'alone',
    'copied',
    'some',
    'unknown',
    'failed',
  ],
  EarlierCopies: ['', 'empty'],
  StoreProblem: Object.keys(storeProblems),
  PlainExport: [
    '',
    'wrong',
    'parts',
    'links',
    'csv',
    'newer',
    'nothing',
    'locked',
    'damaged',
    'notSaved',
    'saved',
    'handed',
  ],
  RecoverVault: ['', 'strict', 'waits', 'failed'],
  SetPassword: ['', 'done', 'left', 'stuck', 'failed'],
  AskPassword: ['', 'wrong', 'failed'],
  AddPasskey: ['', 'failed'],
  ChangePassword: ['', 'done', 'left', 'stuck', 'failed'],
  ChangeKit: ['', 'strict', 'skipped', 'done'],
  CopyToNewVault: [
    '',
    'drafts',
    'copied',
    'some',
    'unknown',
    'damaged',
    'end',
    'newer',
    'notKnown',
  ],
  FreshKeys: [
    'start',
    'half',
    'done',
    'locked',
    'lockedHere',
    'unchecked',
    'ready',
    's3',
    'drive',
    'oneDrive',
    'local',
    'left',
    'unknown',
    'noBackup',
    'waiting',
    'failed',
  ],
  FreshList: ['', 'long', 'done', 'empty', 'failed'],
  RemoveVault: ['', 'locked', 'noKit'],
  RemovedVaults: ['', 'empty', 'failed'],
}
const sync = {
  ConnectSync: [
    '',
    'like',
    'done',
    'refused',
    'denied',
    'move',
    'website',
  ],
  MoveSync: [
    '',
    's3',
    'drive',
    'oneDrive',
    'driveFollow',
    'moving',
    'code',
    'wrong',
    'follow',
    'sameKey',
    'failed',
  ],
  UpdateCodes: [
    '',
    's3',
    'drive',
    'driveCode',
    'alone',
    'code',
    's3Code',
    'over',
    'failed',
  ],
  AddDevice: [
    '',
    's3',
    'drive',
    'making',
    'over',
    'failed',
  ],
  JoinVault: [
    '',
    'found',
    'drive',
    'oneDrive',
    'strict',
    'wrong',
    'failed',
  ],
  Devices: [
    '',
    's3',
    'drive',
    'oneDrive',
    'asking',
    'failed',
    'removed',
    'changed',
    'unread',
  ],
  StopSync: [
    '',
    's3',
    'drive',
    'oneDrive',
    'old',
    'failed',
  ],
  GoingEntries: ['', 'erased', 'tooLarge'],
  ConfirmAccess: [
    '',
    'kit',
    'strict',
    'noKit',
    'failed',
    'newer',
  ],
  SyncSettings: Object.keys(lines),
}
const sections = [
  'look',
  'filling',
  'advanced',
  'vaults',
  'unlocking',
  'sync',
  'backup',
  'moving',
]

it.each([
  [
    'setup.html',
    Object.entries(setup).flatMap(([screen, states]) => states.map(state => ({ screen, state }))),
  ],
  [
    'sync.html',
    Object.entries(sync).flatMap(([screen, states]) => states.map(state => ({ screen, state }))),
  ],
  [
    'vaults.html',
    [
      ...Object.entries(vaults).flatMap(([screen, states]) => states.map(state => ({ screen, state }))),
      ...sections.flatMap(section => ['', 'locked'].map(state => ({ screen: 'Settings', section, state }))),
      { screen: 'Settings', section: 'look', state: 'noVault' },
    ],
  ],
  [
    'locked.html',
    Object.keys(lockedStates).map(state => ({ state })),
  ],
  [
    'web.html',
    Object.keys(webStates).map(state => ({ state })),
  ],
])('of %s', async (file, screens) => {
  const found: string[] = []
  for (const screen of screens) {
    const page = await browser.page(`${inLook(file)}&${new URLSearchParams(screen)}`)
    await expect.poll(() => page.eval(() => !!document.querySelector('h1')?.textContent.trim()
      // `locked.html` has it behind a dialog, which is loaded a moment later.
      && (!document.querySelector('#open') || !!document.querySelector('[role=dialog]')))).toBe(true)
    found.push(...await check(page, Object.values(screen).join(' '), PAGE))
    await page.close()
  }
  expect(found).toEqual([])
}, 300_000)

it('of what comes after the first page of the extra lock', async () => {
  const found: string[] = []
  // By the button that is pressed: on to the password, and from that to the kit
  for (const [state, button] of [
    ['lock', '[role=dialog] button'],
    ['ask', '[role=dialog] form > div button:not([aria-label])'],
  ] as const) {
    const page = await browser.page(`${inLook('locked.html')}&state=${state}`)
    await expect.poll(() => page.eval((selector) => {
      const button = document.querySelector<HTMLElement>(selector)
      button?.click()
      return !!button
    }, button)).toBe(true)
    await expect.poll(() => page.eval(() => !!document.querySelector('[role=dialog] input'))).toBe(true)
    found.push(...await check(page, `after ${state}`, PAGE))
    await page.close()
  }
  expect(found).toEqual([])
})

it('of the import', async () => {
  const found: string[] = []
  const page = await browser.page(inLook('import.html'))
  const screens: string[] = await page.eval(() => (globalThis as any).screens)
  expect(screens.length).toBeGreaterThan(50)
  for (const screen of screens) {
    const own = await browser.page(`${inLook('import.html')}&screen=${screen}`)
    found.push(...await check(own, screen, PAGE))
    await own.close()
  }
  expect(found).toEqual([])
}, 300_000)
