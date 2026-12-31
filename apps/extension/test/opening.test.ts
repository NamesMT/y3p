import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { goToSettings, press, shows, text } from './daily-help'
import { create, isLockedIn, kept, openApp } from './vault-help'

// The full page while it opens with several vaults.

/** What the left column looked like in each frame. */
interface Frame {
  /** The vaults, without spaces */
  rows: string[]
  /** Where that begins which stands below them */
  below: number
}
declare global {
  // eslint-disable-next-line vars-on-top
  var drawn: Frame[]
}

const work = 'Work accounts for suppliers and partners overseas'
let browser: Browser
let page: Page
let app: Page

beforeAll(async () => {
  browser = await launch({ extension: 'test', chrome: 'current' })
  app = await openApp(browser)
  for (const name of [
    'Personal',
    work,
    'Locked',
    'Removed',
  ])
    await create(app, name)
  await app.eval(async () => {
    await vaults.lock(3)
    await vaults.removeVault(4)
  })
  page = await browser.page('vault.html#1')
  await page.send('Page.enable')
  await page.send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
      // The second vault is a large one.
      const post = Worker.prototype.postMessage
      Worker.prototype.postMessage = function (message, transfer) {
        const isSlow = message?.name === 'open' && message.args[0] === 2
        if (isSlow)
          addEventListener('open-second', () => post.call(this, message, transfer), { once: true })
        else
          post.call(this, message, transfer)
      }
      globalThis.drawn = []
      requestAnimationFrame(function look() {
        requestAnimationFrame(look)
        const column = document.querySelector('nav')
        const below = Array.from(column?.querySelectorAll('button') ?? []).find(({ textContent }) => textContent.trim().startsWith('Codes'))
        if (!below)
          return
        const rows = Array.from(column.querySelectorAll('button')).filter(button => button.compareDocumentPosition(below) & Node.DOCUMENT_POSITION_FOLLOWING && button.checkVisibility())
        drawn.push({
          rows: rows.map(({ textContent }) => textContent.replaceAll(/\\s+/g, '')),
          below: below.getBoundingClientRect().top,
        })
      })
    `,
  })
})
afterAll(() => browser?.close())

async function startOpening() {
  await shows(page, 'No codes in Personal yet')
  await page.eval(() => location.reload())
  await expect.poll(() => page.eval(() => globalThis.drawn?.at(-1)?.rows.includes('Vault02')).catch(() => false), { timeout: 15_000 }).toBe(true)
}

it('has the place of every vault from the first moment on', async () => {
  await startOpening()
  await page.eval(() => dispatchEvent(new Event('open-second')))
  await expect.poll(() => text(page, 'nav').catch(() => ''), { timeout: 15_000 }).toMatch(/Work.*Vault 03/)
  const drawn = await page.eval(() => globalThis.drawn)
  expect(drawn.at(-1)!.rows).toEqual(['Personal01', `${work.replaceAll(' ', '')}02`, 'Vault03locked'])
  // The first one did not wait for the second one, whose name nobody knew yet.
  expect(drawn[0]!.rows).toEqual(['Personal01', 'Vault02', 'Vault03locked'])
  expect(new Set(drawn.map(({ below }) => below)).size).toBe(1)
  await page.eval(() => document.querySelectorAll<HTMLButtonElement>('nav button')[1]!.focus())
  await shows(page, work, '[data-tooltip]')
})

it('locks even a vault that is still opening', async () => {
  await startOpening()
  await goToSettings(page, 'Unlocking')
  await press(page, 'Lock all vaults now')
  for (const number of [1, 2]) {
    await isLockedIn(app, number)
    expect(await kept(app, number)).toEqual([])
  }
  await shows(page, 'Vault 02', 'nav')
  expect(await text(page, 'nav')).not.toContain('Work')
})
