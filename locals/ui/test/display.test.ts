import type { Browser, Page } from '@local/browser-tests'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { cutOff } from '@local/browser-tests/cut-off'
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest'
import { contrastOf, inLook, isOpen, openPopup, ringOf, settle, start } from './helpers'

// What the user has set in Chrome or in the system.

describe('with text of 24 px in the settings of Chrome', () => {
  let profile: string
  let browser: Browser
  beforeAll(async () => {
    profile = mkdtempSync(path.join(tmpdir(), 'y3p-chrome-'))
    mkdirSync(path.join(profile, 'Default'))
    writeFileSync(path.join(profile, 'Default/Preferences'), JSON.stringify({
      webkit: {
        webprefs: { default_font_size: 24 },
      },
    }))
    browser = await start({ profile })
  })
  afterAll(async () => {
    await browser?.close()
    rmSync(profile, { recursive: true, force: true })
  })

  it('keeps the size of the popup, and cuts nothing off', async () => {
    const popup = await openPopup(browser)
    expect(await popup.eval(() => {
      const { width, height } = document.querySelector('main')!.getBoundingClientRect()
      const { scrollWidth, scrollHeight } = document.documentElement
      return {
        text: getComputedStyle(document.body).fontSize,
        sizes: [
          innerWidth,
          innerHeight,
          width,
          height,
          scrollWidth,
          scrollHeight,
        ],
      }
    })).toEqual({
      text: `${{ calm: 22.5, compact: 21, large: 25.5 }[inject('look')]}px`,
      sizes: [420, 560, 420, 560, 420, 560],
    })
    expect(await cutOff(popup)).toEqual([])

    for (const button of ['#vault', '#ask']) {
      await popup.click(button)
      await settle(popup)
      expect(await isOpen(popup, '[role=menu], [role=listbox]')).toBe(true)
      expect(await cutOff(popup), button).toEqual([])
      await popup.key('Escape')
      await settle(popup)
    }

    await popup.click('#list li:first-child button:last-child')
    await popup.hover('#add')
    await settle(popup)
    await settle(popup)
    expect(await cutOff(popup), 'toast and tooltip').toEqual([])

    await popup.click('#add')
    await popup.click('#name')
    await popup.type('My bank')
    await settle(popup)
    expect(await cutOff(popup), 'dialog').toEqual([])
    await popup.key('Escape')
    await settle(popup)
    expect(await isOpen(popup, '[role=alertdialog]')).toBe(true)
    expect(await cutOff(popup), 'question').toEqual([])
    await popup.close()
  })

  it.each([1200, 360])('cuts nothing off in a page of %i px', async (width) => {
    const page = await browser.page(inLook('index.html'))
    await page.send('Emulation.setDeviceMetricsOverride', {
      width,
      height: 900,
      deviceScaleFactor: 1,
      mobile: false,
    })
    await settle(page)
    expect(await cutOff(page)).toEqual([])
  })
})

describe('with settings of the system', () => {
  let browser: Browser
  beforeAll(async () => {
    browser = await start()
  })
  afterAll(() => browser?.close())

  async function pageWith(file: string, features: Record<string, string>): Promise<Page> {
    const page = await browser.page(inLook(file))
    await page.send('Emulation.setEmulatedMedia', {
      features: Object.entries(features).map(([name, value]) => ({ name, value })),
    })
    await page.eval(() => (document.activeElement as HTMLElement).blur())
    return page
  }
  /** A picture of an element with some room around it. Not at the left edge of the window: that gives another place. */
  async function picture(page: Page, selector: string): Promise<string> {
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 0, y: 0 })
    await settle(page)
    const clip = await page.eval((selector) => {
      const element = document.querySelector(selector)!
      element.scrollIntoView({ block: 'nearest' })
      const { x, y, width, height } = element.getBoundingClientRect()
      return {
        x: x + scrollX - 6,
        y: y + scrollY - 6,
        width: width + 12,
        height: height + 12,
        scale: 1,
      }
    }, selector)
    const { data } = await page.send('Page.captureScreenshot', { clip })
    return data
  }

  it.each(['none', 'active'])('shows every state, with forced colours: %s', async (forced) => {
    const page = await pageWith('index.html', { 'forced-colors': forced, 'prefers-reduced-motion': 'reduce' })
    for (const [selector, click] of [
      ['[role=switch]', '[role=switch]'],
      ['[role=checkbox]', '[role=checkbox]'],
      ['#kit [role=radio]', '#kit > div:last-child [role=radio]'],
      ['#side > div', '#side > div:last-child [role=radio]'],
      ['#steps', '#next'],
      ['#progress', '#next'],
      ['#main', '#loading'],
    ] as const) {
      const before = await picture(page, selector)
      await page.click(click)
      await page.eval(() => (document.activeElement as HTMLElement).blur())
      expect(await picture(page, selector), selector).not.toBe(before)
    }

    const popup = await pageWith('popup.html', { 'forced-colors': forced, 'prefers-reduced-motion': 'reduce' })
    const tab = '[role=tab]:last-child'
    const before = await picture(popup, tab)
    await popup.click(tab)
    await popup.eval(() => (document.activeElement as HTMLElement).blur())
    expect(await picture(popup, tab), tab).not.toBe(before)
  })

  it.each(['none', 'active'])('shows the focus everywhere, with forced colours: %s', async (forced) => {
    for (const file of ['index.html', 'popup.html']) {
      const page = await pageWith(file, { 'forced-colors': forced, 'prefers-reduced-motion': 'reduce' })
      const rings = new Set<string>()
      for (let i = 0; i < 40; i++) {
        await page.key('Tab')
        const { name, ring, colours, inner } = await ringOf(page)
        if (name === 'body')
          break
        rings.add(name)
        expect(ring, name).toBe(true)
        expect((await contrastOf(page, [colours]))[0], name).toBeGreaterThanOrEqual(3)
        // Forced colours take every shadow away.
        expect(inner, name).toBe(forced === 'none')
      }
      expect(rings.size, file).toBeGreaterThan(10)
    }
  })

  it('shows and hides everything at once with reduced motion', async () => {
    const page = await pageWith('popup.html', { 'prefers-reduced-motion': 'reduce' })
    await page.click('#add')
    const durations = await page.eval(() => [
      ...document.querySelectorAll('*'),
    ].map((element) => {
      const { animationDuration, transitionDuration } = getComputedStyle(element)
      return Math.max(Number.parseFloat(animationDuration), Number.parseFloat(transitionDuration))
    }))
    expect(Math.max(...durations)).toBeLessThan(0.001)
    await page.key('Escape')
    await expect.poll(() => page.eval(() => !document.querySelector('[role=dialog]'))).toBe(true)
  })
})
