import type { ClipboardPlan } from '@local/app/clipboard'
import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it } from 'vitest'
import { closePages, moveClock, openApp, openPopup, stopBackground } from './vault-help'

// Copying, and that nothing copied stays on the clipboard. A web site that may read the clipboard looks.

describe('the clipboard', () => {
  let browser: Browser
  let site: Page
  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: 'current' })
    const { url } = await browser.site({ '/': 'A page' })
    await browser.send('Browser.grantPermissions', {
      origin: url('').replace(/\/$/, ''),
      permissions: ['clipboardReadWrite', 'clipboardSanitizedWrite'],
    })
    site = await browser.page(url('/'))
    await site.send('Emulation.setFocusEmulationEnabled', { enabled: true })
  })
  afterEach(closePages)
  afterAll(() => browser?.close())

  const read = () => site.eval(() => navigator.clipboard.readText())
  const write = (text: string) => site.eval(text => navigator.clipboard.writeText(text), text)
  const copy = (page: Page, text: string) => page.eval(text => modules.copy(text), text)
  const plan = (page: Page) => page.eval(async () => ({
    ...await chrome.storage.session.get<ClipboardPlan>(['clipboard', 'clipboardCleared']),
    alarm: (await chrome.alarms.get('clipboard'))?.scheduledTime,
  }))
  const clearAfter = (page: Page, seconds: 15 | 30 | 60 | null) => page.eval(async seconds =>
    await modules.deviceSettings.setValue({
      ...await modules.deviceSettings.getValue(),
      clearAfter: seconds,
    }), seconds)

  /** A page in front, that can copy, with nothing planned. */
  async function openPage(): Promise<Page> {
    const page = await openApp(browser)
    await page.eval(async () => {
      await chrome.storage.session.clear()
      await chrome.alarms.clear('clipboard')
    })
    await clearAfter(page, 30)
    await write('other')
    await page.send('Page.bringToFront')
    return page
  }
  /** Its plan ends in 3 seconds instead of 30. */
  async function openQuick(): Promise<Page> {
    const page = await openPage()
    await moveClock(page, -27_000)
    return page
  }

  it.each([15, 30, 60] as const)('plans to clear after %i seconds', async (seconds) => {
    const page = await openPage()
    await clearAfter(page, seconds)
    expect(await copy(page, '123456')).toBe(true)
    expect(await read()).toBe('123456')
    const { clipboard, alarm } = await plan(page)
    expect(alarm).toBe(clipboard!.at)
    expect(Math.abs(clipboard!.at - Date.now() - seconds * 1000)).toBeLessThan(3000)
  })

  it('is cleared with every page closed and the background worker stopped', async () => {
    const page = await openQuick()
    const later = await openApp(browser)
    await page.send('Page.bringToFront')
    expect(await copy(page, '123456')).toBe(true)
    await page.close()
    await stopBackground(browser)
    expect(await read()).toBe('123456')
    await expect.poll(read, { timeout: 15_000 }).toBe('')
    const { clipboard, clipboardCleared } = await plan(later)
    expect(clipboardCleared).toBe(clipboard!.at)
    const next = await openApp(browser, { ahead: 60_000 })
    expect(await isNotCleared(next)).toBe(false)
  })

  async function isNotCleared(page: Page): Promise<boolean> {
    return await page.eval(async () => {
      const { notCleared } = modules.watchClipboard()
      await new Promise(resolve => setTimeout(resolve, 200))
      return notCleared.value
    })
  }

  it('is not cleared early after something else was copied', async () => {
    const page = await openQuick()
    await copy(page, 'first')
    const { clipboard } = await plan(page)
    // The alarm of the first one comes when the second one is planned.
    await page.eval(async () => {
      const { create } = chrome.alarms
      chrome.alarms.create = (async (...args: unknown[]) => {
        await new Promise(resolve => setTimeout(resolve, 5000))
        return await (create as any)(...args)
      }) as typeof create
    })
    await moveClock(page, 27_000)
    expect(await copy(page, 'second')).toBe(true)
    const now = await plan(page)
    expect(now.alarm).toBe(now.clipboard!.at)
    expect(now.clipboard!.at).toBeGreaterThan(clipboard!.at)
    expect(now.clipboardCleared).toBe(undefined)
    expect(await read()).toBe('second')
  })

  it('stays as it is if the user wants that, also with an earlier plan', async () => {
    const page = await openPage()
    await copy(page, 'first')
    await clearAfter(page, null)
    expect(await copy(page, 'second')).toBe(true)
    expect(await read()).toBe('second')
    await expect.poll(() => plan(page)).toEqual({})
  })

  it.each(['plan', 'alarm', 'clipboard'])('has nothing new if the %s is refused', async (what) => {
    const page = await openPage()
    await page.eval((what) => {
      const refuse = () => Promise.reject(new Error('Invented'))
      if (what === 'plan')
        chrome.storage.session.set = refuse
      else if (what === 'alarm')
        chrome.alarms.create = refuse
      else
        navigator.clipboard.writeText = refuse
    }, what)
    expect(await copy(page, '123456')).toBe(false)
    expect(await read()).toBe('other')
  })

  it('that could not be cleared is told by the next page, until the user knows', async () => {
    const page = await openQuick()
    const background = await browser.background()
    await background.eval(() => {
      const { clipboard } = navigator
      const { writeText } = clipboard
      clipboard.writeText = () => {
        clipboard.writeText = writeText
        return Promise.reject(new Error('Invented'))
      }
      // It is an error in the console of the background worker.
      addEventListener('unhandledrejection', event => event.preventDefault())
    })
    await copy(page, '123456')
    await expect.poll(async () => (await plan(page)).alarm, { timeout: 15_000 }).toBe(undefined)
    expect(await read()).toBe('123456')
    const next = await openApp(browser)
    expect(await isNotCleared(next)).toBe(false)
    // Not before an alarm can no longer be late.
    const later = await openApp(browser, { ahead: 10_000 })
    expect(await isNotCleared(later)).toBe(true)
    await later.eval(() => modules.watchClipboard().forget())
    expect(await isNotCleared(later)).toBe(false)
  })

  it('is cleared at the alarm if the clock went back since the copy', async () => {
    const page = await openPage()
    await copy(page, '123456')
    // One hour, for the plan. The alarm comes now.
    await page.eval(async () => {
      const { clipboard } = await chrome.storage.session.get<ClipboardPlan>('clipboard')
      await chrome.storage.session.set({
        clipboard: { ...clipboard!, at: clipboard!.at + 3_600_000 },
      })
      await chrome.alarms.create('clipboard', {
        when: Date.now(),
      })
    })
    await expect.poll(read, { timeout: 15_000 }).toBe('')
    const { clipboard, clipboardCleared } = await plan(page)
    expect(clipboardCleared).toBe(clipboard!.at)
  })

  it('is left alone by an alarm from before Chrome was closed', async () => {
    const page = await openPage()
    await page.eval(() => chrome.alarms.create('clipboard', {
      when: Date.now(),
    }))
    await expect.poll(async () => (await plan(page)).alarm, { timeout: 15_000 }).toBe(undefined)
    expect(await read()).toBe('other')
  })

  it('never has a code without a plan if the popup closes after the click', async () => {
    const page = await openPage()
    const seen: string[] = []
    for (let ms = 0; ms <= 60; ms += 5) {
      await write('other')
      await page.eval(() => chrome.alarms.clear('clipboard'))
      const popup = await openPopup(browser)
      await popup.eval((ms) => {
        const button = document.createElement('button')
        button.textContent = 'Copy'
        button.onclick = () => {
          void modules.copy('123456')
          setTimeout(() => window.close(), ms)
        }
        document.body.append(button)
      }, ms)
      await popup.click('button')
      await popup.closed()
      const text = await read()
      if (text === '123456')
        expect((await plan(page)).alarm, `${ms} ms`).toBeGreaterThan(Date.now())
      else
        expect(text).toBe('other')
      seen.push(text)
    }
    // Otherwise this shows nothing.
    expect(seen).toContain('123456')
  }, 120_000)
})
