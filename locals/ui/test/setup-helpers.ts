import type { Browser, Page } from '@local/browser-tests'
import { expect } from 'vitest'
import { inLook } from './helpers'

/** One screen of `setup.html` or another page with `screen` and `state`, in the look of this run. */
export async function openScreen(browser: Browser, screen: string, state = '', file = 'setup.html', more: Record<string, string> = {}): Promise<Page> {
  const page = await browser.page(`${inLook(file)}&${new URLSearchParams({ screen, state, ...more })}`)
  await expect.poll(() => titleOf(page)).not.toBe('')
  return page
}

export function titleOf(page: Page): Promise<string> {
  return page.eval(() => document.querySelector('h1')?.textContent.trim() ?? '')
}

/** What a user sees: without what only a screen reader gets, or only the printer. */
export function textOf(page: Page): Promise<string> {
  // eslint-disable-next-line unicorn/prefer-dom-node-text-content -- `textContent` also has what is hidden
  return page.eval(() => document.querySelector('main')!.innerText.replaceAll(/\s+/g, ' '))
}

/** What the element with the focus is called. */
export function nameOfFocus(page: Page): Promise<string> {
  return page.eval(() => {
    const element = document.activeElement!
    const labels = element.getAttribute('aria-labelledby')?.split(' ').map(id => document.getElementById(id)?.textContent.trim())
    return element === document.body
      ? 'body'
      // A date has a space that no line breaks at.
      : (labels?.join(' ') ?? element.ariaLabel ?? element.textContent.trim()).replaceAll('\u00A0', ' ')
  })
}

/** Goes there as somebody without a mouse. */
export async function tabTo(page: Page, name: string): Promise<void> {
  const passed: string[] = []
  for (let i = 0; i < 60; i++) {
    await page.key('Tab')
    const now = await nameOfFocus(page)
    if (now === name)
      return
    passed.push(now)
  }
  throw new Error(`No "${name}" among ${JSON.stringify(passed)}`)
}

export async function press(page: Page, name: string): Promise<void> {
  await tabTo(page, name)
  await page.key('Enter')
}

/** Waits for a screen, whose title must have the focus. */
export async function arrive(page: Page, title: string): Promise<void> {
  await expect.poll(() => titleOf(page)).toBe(title)
  await expect.poll(() => nameOfFocus(page)).toBe(title)
}

/** In a narrow window, with text of 24 px: what is wider than its place. */
export async function tooWide(page: Page): Promise<string[]> {
  await page.send('Page.enable')
  await page.send('Page.setFontSizes', {
    fontSizes: { standard: 24 },
  })
  await page.send('Emulation.setDeviceMetricsOverride', {
    width: 360,
    height: 700,
    deviceScaleFactor: 1,
    mobile: false,
  })
  return page.eval(() => {
    const root = document.documentElement
    return [
      getComputedStyle(root).fontSize === '24px'
        ? ''
        : 'The text is not larger',
      root.scrollWidth > root.clientWidth
        ? 'the page'
        : '',
      ...Array.from(document.querySelectorAll('main *'))
        .filter(element => element.scrollWidth > element.clientWidth + 1 && getComputedStyle(element).display !== 'inline' && !element.matches('input, .sr-only'))
        .map(element => element.outerHTML.slice(0, 120)),
    ].filter(Boolean)
  })
}

/** Starts work that never ends, and gives the buttons that can still be pressed. */
export async function waysOutOf(page: Page, start: string): Promise<string[]> {
  await page.eval(() => {
    globalThis.setTimeout = (() => 0) as unknown as typeof setTimeout
  })
  await press(page, start)
  await expect.poll(() => page.eval(() => document.querySelector('main [aria-disabled=true]')?.textContent.trim())).toBe(start)
  expect(await nameOfFocus(page)).toBe(start)
  return page.eval(() => Array.from(document.querySelectorAll('main button:enabled:not([role=radio], [role=checkbox], [aria-disabled=true])'), button => button.ariaLabel ?? button.textContent.trim()))
}
