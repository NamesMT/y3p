import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { shows, text } from './daily-help'
import { create, openApp } from './vault-help'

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

let browser: Browser
let page: Page

beforeAll(async () => {
  browser = await launch({ extension: 'test', chrome: 'current' })
  const app = await openApp(browser)
  for (const name of [
    'Personal',
    'Work',
    'Locked',
    'Removed',
  ])
    await create(app, name)
  await app.eval(async () => {
    await vaults.lock(3)
    await vaults.removeVault(4)
  })
  page = await browser.page('vault.html#1')
})
afterAll(() => browser?.close())

it('has the place of every vault from the first moment on', async () => {
  await shows(page, 'No codes in Personal yet')
  await page.send('Page.enable')
  await page.send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
      // The second vault is a large one.
      const post = Worker.prototype.postMessage
      Worker.prototype.postMessage = function (message, transfer) {
        const isSlow = message?.name === 'open' && message.args[0] === 2
        setTimeout(() => post.call(this, message, transfer), isSlow ? 1500 : 0)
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
  await page.eval(() => location.reload())
  await expect.poll(() => text(page, 'nav').catch(() => ''), { timeout: 15_000 }).toMatch(/Work.*Vault 03/)
  const drawn = await page.eval(() => globalThis.drawn)
  expect(drawn.at(-1)!.rows).toEqual(['Personal01', 'Work02', 'Vault03locked'])
  // The first one did not wait for the second one, whose name nobody knew yet.
  expect(drawn[0]!.rows).toEqual(['Personal01', 'Vault02', 'Vault03locked'])
  expect(new Set(drawn.map(({ below }) => below)).size).toBe(1)
})
