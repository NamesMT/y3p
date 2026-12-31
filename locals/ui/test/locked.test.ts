import type { Browser, Page } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { focused, inLook, isOpen, start } from './helpers'

// The extra lock of entries, on the page `dev/locked.html`, and in the popup on `dev/daily.html`.

let browser: Browser
let page: Page
beforeAll(async () => {
  browser = await start()
})
afterEach(() => page.close())
afterAll(() => browser?.close())

async function open(state: string, file = 'locked.html'): Promise<void> {
  page = await browser.page(`${inLook(file)}&state=${state}`)
}
const events = (): Promise<string[]> => page.eval(() => (globalThis as any).events)
const text = (selector = '[role=dialog]') => page.eval(selector => document.querySelector(selector)?.textContent.replaceAll(/\s+/g, ' ').trim() ?? '', selector)
async function click(name: string): Promise<void> {
  await expect.poll(() => page.eval((name) => {
    document.querySelector('[data-test]')?.removeAttribute('data-test')
    const found = [
      ...document.querySelectorAll<HTMLElement>('button'),
    ].findLast(button => button.checkVisibility() && (button.ariaLabel ?? button.textContent).trim() === name)
    found?.setAttribute('data-test', '')
    return !!found
  }, name), { message: name }).toBe(true)
  await page.click('[data-test]')
}
const hasFocus = (selector: string) => expect.poll(() => page.eval(selector => !!document.activeElement?.matches(selector), selector)).toBe(true)

describe('the question', () => {
  it('starts in the field, and goes on with Enter', async () => {
    await open('ask')
    await hasFocus('[role=dialog] input[type=password]')
    expect(await text()).toContain('My bank\u2069 has the extra lock')
    expect(await text()).toContain('Master password of Personal')
    await page.key('Enter')
    await expect.poll(() => text()).toContain('Type the master password.')
    expect(await events()).toEqual([])
    await page.type('right')
    await page.key('Enter')
    await expect.poll(() => isOpen(page, '[role=dialog]')).toBe(false)
    expect(await events()).toEqual(['password right'])
  })

  it('says why it did not open, at the field', async () => {
    await open('ask')
    await hasFocus('[role=dialog] input')
    await page.type('no')
    await page.key('Enter')
    await expect.poll(() => text()).toContain('This is not the master password')
    await hasFocus('[role=dialog] input[aria-invalid=true]')
  })

  it('names the entry and the website before filling', async () => {
    await open('fill')
    await expect.poll(() => text()).toMatch(/Fill .My bank. on .signin\.bank\.example.\?/)
  })

  it('has biometrics/passkey first, whose problem is not one of the password', async () => {
    await open('passkey')
    await expect.poll(() => focused(page)).toBe('Use biometrics/passkey')
    await page.key('Enter')
    await expect.poll(() => text()).toContain('Chrome got no answer.')
    expect(await page.eval(() => !!document.querySelector('[aria-invalid]'))).toBe(false)
  })

  it('takes the code of a kit too, once it is whole', async () => {
    await open('ask')
    await click('Use the recovery kit instead')
    await hasFocus('[role=dialog] input')
    await page.type('7M2K')
    await page.key('Enter')
    await hasFocus('[role=dialog] input[aria-invalid=true]')
    expect(await events()).toEqual([])
    await page.type('0'.repeat(26))
    await page.key('Enter')
    await expect.poll(events).toEqual([`kit 7M2K${'0'.repeat(26)}`])
  })

  it('goes away with Escape, and gives the focus back', async () => {
    await open('ask')
    await hasFocus('[role=dialog] input')
    await page.key('Escape')
    await expect.poll(events).toEqual(['cancel'])
    await click('Open')
    await hasFocus('[role=dialog] input')
    await page.key('Escape')
    await hasFocus('#open')
  })
})

describe('adding the lock', () => {
  async function lockWith(password: string): Promise<void> {
    await open('lock')
    await expect.poll(() => text()).toContain('What it can’t undo')
    await click('Continue')
    await hasFocus('[role=dialog] input')
    await page.type(password)
    await page.key('Enter')
  }

  it('ends at once if nothing is left to do', async () => {
    await lockWith('right but much longer')
    await expect.poll(events).toEqual(['password right but much longer', 'done'])
    await expect.poll(() => isOpen(page, '[role=dialog]')).toBe(false)
  })

  it('cannot be cancelled once the entry is being changed', async () => {
    await open('locking')
    await click('Continue')
    await expect.poll(() => page.eval(() => Array.from(document.querySelectorAll<HTMLButtonElement>('[role=dialog] [data-back]'), button => button.disabled))).toEqual([true, true])
    await page.key('Escape')
    expect(await isOpen(page, '[role=dialog]')).toBe(true)
    expect(await events()).toEqual([])
  })

  it('says that the lock is as weak as the master password', async () => {
    await lockWith('right')
    await expect.poll(() => text()).toContain('Your master password is easy to guess')
    await expect.poll(() => focused(page)).toBe('Done')
  })

  it('offers to delete the earlier copies that still have the secrets', async () => {
    await open('copies')
    await expect.poll(() => text()).toContain('2 earlier copies are still without the extra lock')
    await click('Delete these copies')
    await expect.poll(events).toEqual(['delete', 'done'])
  })
})

it('leads to the versions before the lock can go, after a conflict', async () => {
  await open('conflict')
  await click('Compare them')
  expect(await events()).toEqual(['versions'])
  expect(await page.eval(() => !!document.querySelector('[role=dialog] input'))).toBe(false)
})

it('shows a locked secret in a form only after the question, and takes a new one then', async () => {
  await open('form')
  await expect.poll(() => page.eval(() => document.querySelector('#entry-secret')?.localName)).toBe('button')
  await click('Show password')
  await hasFocus('[role=dialog] input')
  await page.key('Escape')
  await expect.poll(() => isOpen(page, '[role=dialog]')).toBe(false)
  expect(await page.eval(() => document.querySelector('#entry-secret')!.localName)).toBe('button')
  await click('Show password')
  await hasFocus('[role=dialog] input')
  await page.type('right')
  await page.key('Enter')
  await hasFocus('input#entry-secret')
  expect(await page.eval(() => document.querySelector<HTMLInputElement>('#entry-secret')!.value)).toBe('mock-Password-41')
  await page.type('!')
  await expect.poll(async () => (await events()).at(-1)).toBe('change {"secret":"mock-Password-41!"}')
})

it('names the versions that do not open, and offers nothing for them', async () => {
  await open('versions')
  await expect.poll(() => text('li:nth-child(2)')).toContain('This version is damaged and can’t be opened.')
  expect(await page.eval(() => [
    ...document.querySelectorAll('section li'),
  ].map(row => row.querySelectorAll('button').length))).toEqual([2, 0, 3])
})

it('shows an earlier version only after the question, also once the lock was taken off', async () => {
  await open('versionsAfter')
  await expect.poll(() => text('li:nth-child(1)')).toContain('••••••••')
  expect(await text('li:nth-child(2)')).toContain('Locked')
  await page.click('li:nth-child(2) button')
  await hasFocus('[role=dialog] input')
  await page.type('right')
  await page.key('Enter')
  await expect.poll(() => text('li:nth-child(2)')).toContain('mock-Password-17')
})

it('says that this device still has the secrets without the lock', async () => {
  await open('unsealedHere')
  await expect.poll(() => text('article')).toContain('Earlier copies and unsaved changes on this device')
  await click('Lock this part too')
  await hasFocus('[role=dialog] input')
})

it('shows neither code nor dots in a row, and asks before copying', async () => {
  await open('extra-lock', 'daily.html')
  await expect.poll(() => page.eval(() => document.querySelector('[role=row] button')?.ariaLabel)).toBe('Copy code for GitHub, alex@example.com. Extra lock')
  expect(await text('[role=row]')).toContain('Locked')
  await page.click('[role=row] button')
  await hasFocus('[role=dialog] button')
  await click('Use biometrics/passkey')
  await expect.poll(events).toEqual(['key right', 'copy e0'])
})
