import type { Browser, LaunchOptions, Page } from '@local/browser-tests'
import { launch, until } from '@local/browser-tests'
import { inject } from 'vitest'
import { contrast } from '../src/theme/colours'
import { extension } from './build'

/** Every layer that Escape closes. */
export const LAYERS = '[role=menu], [role=listbox], [role=dialog], [role=alertdialog], [data-tooltip]'

/** The address of a page in the look and language of this run. `vitest.config.ts` runs the tests in each of them. */
export function inLook(file: string): string {
  return `${file}?look=${inject('look')}&mode=${inject('mode')}&language=${inject('language')}`
}

/** Chrome with the pages of `dev`, and the popup in the look of this run. */
export async function start(options: Partial<LaunchOptions> = {}): Promise<Browser> {
  const browser = await launch({ extension, chrome: 'current', ...options })
  // The pages of `dev` load their language before they draw.
  const drawn = async (page: Page): Promise<Page> => {
    await until(() => page.eval(() => !document.querySelector('#app:empty')), 'the page to draw')
    return page
  }
  const { page: open, popup } = browser
  browser.page = async address => await drawn(await open.call(browser, address))
  browser.popup = async address => await drawn(await popup.call(browser, address))
  const page = await browser.page(inLook('index.html'))
  await page.eval(popup => (globalThis as any).chrome.action.setPopup({ popup }), inLook('popup.html'))
  await page.close()
  return browser
}

export async function openPopup(browser: Browser): Promise<Page> {
  await browser.click(await browser.page('about:blank'))
  return await browser.popup()
}

/** Whether such a layer is open. One that is fading out is not. */
export function isOpen(page: Page, selector: string): Promise<boolean> {
  return page.eval(selector =>
    [
      ...document.querySelectorAll<HTMLElement>(selector),
    ].some(({ dataset }) => dataset.state !== 'closed'), selector)
}

/** The element that has the focus: its id, or else its name or text. */
export function focused(page: Page): Promise<string> {
  return page.eval(() => {
    const { id, ariaLabel, textContent, localName } = document.activeElement!
    return id || ariaLabel || (localName === 'body'
      ? 'body'
      : textContent.trim())
  })
}

/** A phone: this size, and a finger in place of the mouse. */
export async function asPhone(page: Page, width = 390, height = 844): Promise<void> {
  await page.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: 1,
    mobile: false,
  })
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true })
  await page.send('Emulation.setEmulatedMedia', {
    features: [
      { name: 'pointer', value: 'coarse' },
      { name: 'hover', value: 'none' },
    ],
  })
}

/** Long enough for everything that a key or a click starts, for tests that nothing more happens. */
export async function settle(page: Page): Promise<void> {
  await page.eval(() => new Promise(resolve => setTimeout(resolve, 300)))
}

/** Colours of any kind, as Chrome draws them: `#rrggbb`. */
export function asDrawn(page: Page, colours: string[]): Promise<string[]> {
  return page.eval((colours) => {
    const context = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true })!
    return colours.map((colour) => {
      context.fillStyle = colour
      context.fillRect(0, 0, 1, 1)
      const parts = Array.from(context.getImageData(0, 0, 1, 1).data.slice(0, 3))
      return `#${parts.map(part => part.toString(16).padStart(2, '0')).join('')}`
    })
  }, colours)
}

/** How well the two colours of each pair can be told apart. */
export async function contrastOf(page: Page, pairs: [string, string][]): Promise<number[]> {
  const drawn = await asDrawn(page, pairs.flat())
  return pairs.map((_, i) => contrast(drawn[2 * i]!, drawn[2 * i + 1]!))
}

/** How the element that has the focus shows it: its ring, and the colours of the ring and of what is under it. */
export function ringOf(page: Page) {
  return page.eval(() => {
    const element = document.activeElement!
    const { outlineStyle, outlineWidth, outlineColor, outlineOffset, boxShadow } = getComputedStyle(element)
    // What the ring is drawn on: the element itself, or what is around it
    const under = outlineOffset.startsWith('-')
      ? element
      : element.parentElement!
    const { backgroundColor } = getComputedStyle(under.closest('.bg-card, .bg-foreground') ?? document.body)
    return {
      name: element === document.body
        ? 'body'
        : element.id || element.outerHTML.slice(0, 80),
      ring: outlineStyle === 'solid' && outlineWidth === '2px',
      colours: [outlineColor, backgroundColor] as [string, string],
      inner: boxShadow.includes(`${getComputedStyle(document.body).backgroundColor} 0px 0px 0px 2px`),
    }
  })
}
