import type { Browser, Page } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, expect, it } from 'vitest'
import { inLook, start } from './helpers'

let browser: Browser
let page: Page
beforeAll(async () => {
  browser = await start()
})
afterEach(() => page.close())
afterAll(() => browser?.close())

async function open(state: string) {
  page = await browser.page(`${inLook('site-passkeys.html')}&state=${state}`)
}
const events = (): Promise<unknown[][]> => page.eval(() => (globalThis as any).events)
const ready = () => page.eval(() => new Promise(resolve => setTimeout(resolve, 550)))
const text = () => page.eval(() => document.body.textContent)
async function button(label: string) {
  await expect.poll(() => page.eval((label) => {
    document.querySelector('[data-test]')?.removeAttribute('data-test')
    const button = [
      ...document.querySelectorAll('button'),
    ].find(button => button.textContent.trim() === label)
    button?.setAttribute('data-test', '')
    return !!button
  }, label), { message: label }).toBe(true)
  await page.click('[data-test]')
}

it('starts on the heading and ignores early, repeated and second clicks, also after regaining focus', async () => {
  await open('signIn')
  expect(await page.eval(() => document.activeElement?.localName)).toBe('h1')
  await page.key('Enter')
  await page.eval(() => {
    window.dispatchEvent(new Event('focus'))
    document.querySelector<HTMLButtonElement>('button:not([role])')!.click()
  })
  expect(await events()).toEqual([])
  await ready()
  await button('Sign in')
  await page.eval(() => document.activeElement!.dispatchEvent(new MouseEvent('click', { detail: 2, bubbles: true })))
  await page.key('Enter', { repeats: 4 })
  await page.key(' ', { repeats: 4 })
  expect(await events()).toEqual([
    ['signIn', 1, '11'],
    ['signIn', 1, '11'],
  ])
  await page.key('Escape')
  expect((await events()).at(-1)).toEqual(['cancel'])
})

it('names both websites and emphasizes their own domains', async () => {
  await open('frame')
  expect(await page.eval(() => [
    ...document.querySelectorAll('header bdi'),
  ].map(site => [site.textContent, site.querySelector('strong')?.textContent]))).toEqual([
    ['login.example.com', 'example.com'],
    ['shop.example.org', 'example.org'],
  ])
})

it.each([
  'locked',
  'signIn',
  'popup-signIn',
  'create',
  'verify',
])('names both the asking site and the passkey domain for related-%s', async (state) => {
  await open(`related-${state}`)
  await expect.poll(text).toContain('shop.example.org')
  expect(await page.eval(() => Array.from(document.querySelectorAll('bdi'), item => item.textContent))).toContain('example.com')
  if (state === 'locked')
    expect(await text()).toContain('shop.example.org is asking for a passkey.')
  if (state === 'create')
    expect(await page.eval(() => document.querySelector('input')!.value)).toBe('example.com')
})

it.each([
  ['signIn', 'main'],
  ['locked', 'main'],
  ['popup-signIn', 'section'],
  ['signal-missing', 'section'],
])('shows in %s that its buttons do nothing yet, whenever the window gets the focus', async (state, part) => {
  await open(state)
  await ready()
  const look = () => page.eval(part => Array.from(document.querySelectorAll<HTMLButtonElement>(`${part} button.inline-flex`), button => [button.ariaDisabled, getComputedStyle(button).opacity].join()), part)
  await expect.poll(async () => new Set(await look())).toEqual(new Set([',1']))
  await page.eval(async () => {
    window.dispatchEvent(new Event('focus'))
    await new Promise(requestAnimationFrame)
  })
  expect(new Set(await look())).toEqual(new Set(['true,0.5']))
  await expect.poll(async () => new Set(await look())).toEqual(new Set([',1']))
})

it('dismisses a missing passkey report without opening the entry', async () => {
  await open('signal-missing')
  expect(await text()).toContain('This site says it no longer accepts this passkey.')
  await ready()
  await button('Close')
  expect(await events()).toEqual([
    ['dismiss'],
  ])
})

it('opens the chosen entry from an account update for several passkeys', async () => {
  await open('signal-details')
  expect(await text()).toContain('new-alex@example.com')
  expect(await text()).toContain('Alex Q')
  await ready()
  await page.click('button[aria-label="Review Second passkey"]')
  expect(await events()).toEqual([
    ['review', '12'],
  ])
})

it('chooses by vault as well as id and asks for the password only with an extra lock', async () => {
  await open('choose')
  await ready()
  expect(await text()).not.toContain('Confirm it’s you')
  await page.click('[role=radio][aria-checked=false]')
  await expect.poll(text).toContain('Confirm it’s you in y3p to continue.')
  await button('Sign in')
  expect(await events()).toEqual([
    ['signIn', 2, '11'],
  ])
})

it('does not switch accounts when the selected vault locks', async () => {
  await open('choose')
  await ready()
  await page.eval(() => (globalThis as any).lockPersonal())
  await expect.poll(() => page.eval(() => document.querySelectorAll('[role=radio]').length)).toBe(1)
  expect(await page.eval(() => document.querySelector('[role=radio]')?.ariaChecked)).toBe('false')
  await page.click('[role=radio]')
  await button('Sign in')
  expect(await events()).toEqual([
    ['signIn', 2, '11'],
  ])
})

it('creates a passkey with the login name and its extra lock unless unchecked', async () => {
  await open('companion')
  await ready()
  await button('Create passkey')
  await page.click('[role=checkbox]')
  await button('Create passkey')
  expect(await events()).toEqual([
    [
      'create',
      { name: 'Example Bank', vault: 1, locks: true },
    ],
    [
      'create',
      { name: 'Example Bank', vault: 1, locks: false },
    ],
  ])
})

it('changes the suggested name and extra lock with the chosen vault', async () => {
  await open('companion')
  await ready()
  await page.click('[role=checkbox]')
  await page.click('[role=combobox]')
  await page.click('[role=option]:last-child')
  const name = () => page.eval(() => document.querySelector('input')!.value)
  await expect.poll(name).toBe('example.com')
  expect(await text()).not.toContain('Extra lock, like')
  await page.click('[role=combobox]')
  await page.click('[role=option]:first-child')
  await expect.poll(name).toBe('Example Bank')
  expect(await page.eval(() => document.querySelector('[role=checkbox]')!.ariaChecked)).toBe('true')
})

it('requires a fresh choice if the selected vault locks', async () => {
  await open('create')
  await ready()
  await page.eval(() => (globalThis as any).lockPersonal())
  await expect.poll(() => page.eval(() => document.querySelector('[role=combobox]')?.textContent.trim())).toBe('')
  await page.click('[role=combobox]')
  await page.click('[role=option]')
  await expect.poll(() => page.eval(() => document.activeElement?.getAttribute('role'))).toBe('combobox')
  await button('Create passkey')
  expect(await events()).toMatchObject([
    [
      'create',
      { vault: 2 },
    ],
  ])
})

it('takes a new name and the chosen vault', async () => {
  await open('create')
  await ready()
  await page.click('input')
  await page.eval(() => document.querySelector('input')!.select())
  await page.type('  Work account  ')
  await page.click('[role=combobox]')
  await page.click('[role=option]:last-child')
  await expect.poll(() => page.eval(() => document.querySelector('[role=combobox]')?.textContent)).toContain('Work')
  await button('Create passkey')
  expect(await events()).toEqual([
    [
      'create',
      { name: 'Work account', vault: 2, locks: false },
    ],
  ])
})

it('offers the browser even while locked and starts on the heading', async () => {
  await open('locked')
  expect(await page.eval(() => document.activeElement?.localName)).toBe('h1')
  expect(await text()).toContain('login.example.com')
  await ready()
  await button('Use browser or security key')
  expect(await events()).toEqual([
    ['browser'],
  ])
})

it('focuses the site in the confirmation dialog before the biometrics button', async () => {
  await open('verify')
  await expect.poll(() => page.eval(() => document.activeElement?.textContent)).toBe('login.example.com')
  await ready()
  await page.key('Enter')
  expect(await events()).toEqual([])
  await button('Use biometrics/passkey')
  expect(await events()).toEqual([
    ['passkey'],
  ])
})

it.each([
  ['exists', 'Done', 'done'],
  ['savedOnly', 'Close', 'close'],
  ['popup-reload', 'Reload page', 'reload'],
  ['popup-signIn', 'Sign in with a passkey', 'signIn'],
])('gives the action of %s', async (state, label, event) => {
  await open(state)
  await ready()
  await button(label)
  expect(await events()).toEqual([
    [event],
  ])
})

it('opens a passkey instead of showing or copying a missing password, also with Enter', async () => {
  await open('list')
  await page.click('[role=row] button')
  await page.click('input')
  await page.key('Enter')
  expect(await events()).toEqual([
    ['open', '11'],
    ['open', '11'],
  ])
})

it('links the login and omits password controls in the passkey entry', async () => {
  await open('entry')
  expect(await text()).not.toContain('Copy')
  await button('Example Bank')
  expect(await events()).toEqual([
    ['open', '10'],
  ])
})

it('keeps both secrets in a combined entry', async () => {
  await open('both')
  expect(await text()).toContain('Passkey')
  expect(await text()).toContain('Copy')
})

it('saves just the new name with the optional password still empty', async () => {
  await open('form')
  expect(await text()).toContain('Password (optional)')
  await page.eval(() => document.querySelector<HTMLInputElement>('#entry-name')!.select())
  await page.type('Renamed')
  await button('Save')
  expect(await events()).toEqual([
    [
      'save',
      { name: 'Renamed' },
    ],
  ])
})

it('explains what remains unlocked when locking only the login', async () => {
  await open('lockPasskey')
  await page.click('[role=checkbox][aria-checked=true]')
  expect(await text()).toContain('The other entry will stay unlocked.')
  await button('Continue')
  await page.click('[role=dialog] input')
  await page.type('example')
  await page.key('Enter')
  expect(await events()).toEqual([
    ['password', false],
  ])
})

it('shows the reload advice after switching on access to every website', async () => {
  await open('settings')
  expect(await text()).not.toContain('Reload pages')
  await page.eval(() => [
    ...document.querySelectorAll<HTMLButtonElement>('[role=switch]'),
  ].at(-1)!.click())
  await expect.poll(text).toContain('Reload pages')
})

it('asks for the extra lock before adding a password to a passkey', async () => {
  await open('lockedForm')
  await button('Unlock')
  await expect.poll(() => page.eval(() => document.activeElement?.matches('input#entry-secret[type=password]'))).toBe(true)
  await page.type('optional')
  await button('Save')
  expect(await events()).toEqual([
    ['show', 'secret'],
    [
      'save',
      { secret: 'optional' },
    ],
  ])
})

it('keeps the passkey when the login goes to the trash and vice versa', async () => {
  await open('loginForm')
  expect(await text()).toContain('The passkey for this account stays in your vault.')
  await page.close()
  await open('form')
  expect(await text()).toContain('The password for this account stays in your vault.')
  expect(await text()).toContain('add another way on the website first')
})
