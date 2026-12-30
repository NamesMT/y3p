import type { Browser } from '../src/index'
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statfsSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { hasSmallDisks, launch, takeViolations } from '../src/index'

// With a small extension of its own. Mostly that nothing passes for nothing: `src/check.ts` fails a test
// only if everything that goes wrong is seen.

declare const seen: string[]
declare const isBackground: boolean

const extension = path.join(import.meta.dirname, 'extension')

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  let browser: Browser
  beforeAll(async () => {
    browser = await launch({ extension, chrome: version })
  })
  afterAll(() => browser?.close())

  it('reaches the background worker', async () => {
    const background = await browser.background()
    expect(await background.eval(() => isBackground)).toBe(true)
  })

  it('is the version that was asked for', async () => {
    const { product } = await browser.send('Browser.getVersion')
    expect(product.startsWith('Chrome/157.')).toBe(version === '157')
  })

  it('clicks the button in the toolbar, which gives access to the page in front', async () => {
    const site = await browser.site({ '/': '<title>In front</title>' })
    const page = await browser.page(site.url('/', 'shop.localhost'))
    await browser.click(page)
    const popup = await browser.popup()
    expect(await popup.eval(async () => {
      const [tab] = await chrome.tabs.query({ active: true })
      const [found] = await chrome.scripting.executeScript({
        target: { tabId: tab!.id! },
        func: () => document.title,
      })
      return found!.result
    })).toBe('In front')
    expect(site.requests).toContain(site.url('/', 'shop.localhost'))
    await popup.close()
  })

  it('finds a page that the extension opened', async () => {
    const page = await browser.page('popup.html')
    await page.eval(() => chrome.tabs.create({ url: '/popup.html?second#place' }))
    const second = await browser.opened('popup.html')
    expect(await second.eval(() => location.hash)).toBe('#place')
    await second.close()
    await page.close()
  })

  it('types, clicks and presses keys in the popup', async () => {
    const site = await browser.site({ '/': 'A page' })
    await browser.click(await browser.page(site.url('/')))
    const popup = await browser.popup()
    await popup.click('input')
    await popup.type('Ä text')
    expect(await popup.eval(() => document.querySelector('input')!.value)).toBe('Ä text')
    await popup.key('Tab')
    await popup.key('Enter')
    expect(await popup.eval(() => seen.splice(0))).toEqual(['input', 'Tab', 'Enter', 'button'])
    await popup.key('Tab', { shift: true })
    expect(await popup.eval(() => document.activeElement!.localName)).toBe('input')
    await popup.key('ArrowLeft', { repeats: 2 })
    expect(await popup.eval(() => seen)).toEqual([
      'Tab',
      'ArrowLeft',
      'ArrowLeft',
      'ArrowLeft',
    ])
    expect(await popup.isOpen()).toBe(true)
    await popup.key('Escape')
    await popup.closed()
  })

  it('sees what goes wrong in a page', async () => {
    const page = await browser.page('popup.html')
    await page.eval(() => {
      console.warn('[Vue warn]', 'something')
      setTimeout(() => {
        throw new Error('an error')
      })
      const style = document.createElement('style')
      style.textContent = 'p { color: red }'
      document.head.append(style)
    })
    expect((await page.violations()).sort()).toEqual([
      expect.stringMatching(/^Applying inline style violates/),
      expect.stringMatching(/^Error: an error/),
      '[Vue warn] something',
    ])
  })

  it('sees what went wrong in a page that is closed', async () => {
    const page = await browser.page('popup.html')
    await page.eval(() => console.error('before it closed'))
    await page.close()
    expect(await takeViolations()).toEqual(['before it closed'])
  })

  it('sees what goes wrong in a page that the extension opened', async () => {
    const page = await browser.page('popup.html')
    await page.eval(async () => {
      await chrome.tabs.create({ url: 'popup.html?opened' })
      let opened: (Window & typeof globalThis) | undefined
      while (opened?.document.readyState !== 'complete') {
        await new Promise(resolve => setTimeout(resolve, 20))
        opened = chrome.extension.getViews().find(view => view.location.search === '?opened') as typeof opened
      }
      opened.console.error('in the opened page')
      const style = opened.document.createElement('style')
      style.textContent = 'p { color: red }'
      opened.document.head.append(style)
    })
    expect((await takeViolations()).sort()).toEqual([
      expect.stringMatching(/^Applying inline style violates/),
      'in the opened page',
    ])
    expect(await takeViolations()).toEqual([])
  })

  it('sees what goes wrong in a popup that the test never asked for, and only once', async () => {
    const page = await browser.page('popup.html')
    await browser.click(page)
    await page.eval(async () => {
      let popup: (Window & typeof globalThis) | undefined
      while (popup?.document.readyState !== 'complete') {
        await new Promise(resolve => setTimeout(resolve, 20))
        popup = chrome.extension.getViews({ type: 'popup' })[0] as typeof popup
      }
      popup.console.error('in the popup')
    })
    expect(await takeViolations()).toEqual(['in the popup'])
    const popup = await browser.popup()
    expect(await popup.violations()).toEqual([])
    await popup.close()
  })

  it('sees what goes wrong in a worker', async () => {
    const page = await browser.page('popup.html')
    await page.eval(() => {
      const policy = window.trustedTypes!.createPolicy('mine', {
        createScriptURL: url => url,
      })
      for (const name of ['fine', 'broken'])
        void new Worker(policy.createScriptURL('worker.js') as unknown as string, { name })
    })
    expect(await page.violation()).toContain('broken worker')
    const worker = await page.worker('fine')
    await worker.eval(() => console.error('from the worker'))
    expect(await page.violation()).toBe('from the worker')
    await worker.eval(() => void Promise.reject(new Error('nobody caught it')))
    expect(await page.violation()).toContain('nobody caught it')
    await worker.eval(() => fetch('http://127.0.0.1:1/').catch(() => {}))
    // One message is about the policy, and one about the request.
    expect(await page.violation()).toContain('violates')
    expect(await page.violation()).toContain('violates')
  })

  it('gives the workers that still run', async () => {
    const page = await browser.page('popup.html')
    await page.eval(() => {
      const policy = window.trustedTypes!.createPolicy('mine', {
        createScriptURL: url => url,
      })
      const start = () => new Worker(policy.createScriptURL('worker.js') as unknown as string, { name: 'fine' })
      Object.assign(globalThis, {
        ended: start(),
        running: start(),
      })
    })
    await expect.poll(() => page.workers('fine').length).toBe(2)
    await page.eval(() => (globalThis as unknown as { ended: Worker }).ended.terminate())
    await expect.poll(() => page.workers('fine').length).toBe(1)
    expect(await (await page.worker('fine')).eval(() => name)).toBe('fine')
    expect(page.workers('other')).toEqual([])
  })

  it('freezes a page', async () => {
    const page = await browser.page('popup.html')
    await browser.freeze(page)
    const background = await browser.background()
    await expect.poll(() => background.eval(async () => (await chrome.tabs.query({ frozen: true })).length)).toBe(1)
  })
})

it('keeps a profile that was given, also after a crash, and deletes its own', async () => {
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-profile-'))
  try {
    const first = await launch({ extension, chrome: 'current', profile })
    await (await first.background()).eval(() => chrome.storage.local.set({ kept: 1 }))
    await first.kill()
    const second = await launch({ extension, chrome: 'current', profile })
    expect(await (await second.background()).eval(() => chrome.storage.local.get())).toEqual({ kept: 1 })
    await second.close()
    expect(existsSync(profile)).toBe(true)
  }
  finally {
    rmSync(profile, { recursive: true, force: true })
  }
})

it.runIf(hasSmallDisks())('starts with a copy of a profile, on a disk that is almost full', async () => {
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-test-'))
  writeFileSync(path.join(profile, 'mine'), 'kept')
  try {
    const browser = await launch({
      extension,
      chrome: 'current',
      profile,
      disk: 50,
      free: 2000,
    })
    try {
      const { bavail, bsize } = statfsSync(browser.profile)
      expect(bavail * bsize).toBeLessThanOrEqual(2000 * 1024)
      expect(readFileSync(path.join(browser.profile, 'mine'), 'utf8')).toBe('kept')
    }
    finally {
      await browser.close()
    }
    expect(readdirSync(profile)).toEqual(['mine'])
  }
  finally {
    rmSync(profile, { recursive: true, force: true })
  }
})

it.runIf(hasSmallDisks())('fills a disk that only this browser has, and no other', async () => {
  const small = await launch({ extension, chrome: 'current', disk: 50 })
  const other = await launch({ extension, chrome: 'current' })
  try {
    const page = await small.page('popup.html')
    const write = () => page.eval(async () => {
      const folder = await navigator.storage.getDirectory()
      const file = await (await folder.getFileHandle('file', { create: true })).createWritable()
      await file.write(new Uint8Array(1_000_000))
      await file.close()
      return 'written'
    })
    expect(await write()).toBe('written')
    small.fillDisk(100)
    await expect(write()).rejects.toThrow('QuotaExceededError')
    small.fillDisk(10_000)
    expect(await write()).toBe('written')
    expect(() => other.fillDisk(0)).toThrow('Not the small disk')
  }
  finally {
    await small.close()
    await other.close()
  }
})
