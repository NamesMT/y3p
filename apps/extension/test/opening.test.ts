import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { goToSettings, press, shows } from './daily-help'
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
  // eslint-disable-next-line vars-on-top
  var looked: number[]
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
      globalThis.looked = []
      const post = Worker.prototype.postMessage
      Worker.prototype.postMessage = function (message, transfer) {
        if (message?.name === 'look')
          looked.push(message.args[0])
        // The second vault is a large one.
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

const lastRows = () => page.eval(() => globalThis.drawn?.at(-1)?.rows).catch(() => [])

async function startOpening() {
  await shows(page, 'No codes in Personal yet')
  await page.eval(() => location.reload())
  await expect.poll(lastRows, { timeout: 15_000 }).toContain('Vault02')
}

it('has the place of every vault from the first moment on', async () => {
  await startOpening()
  await page.eval(() => dispatchEvent(new Event('open-second')))
  await expect.poll(lastRows, { timeout: 15_000 }).toEqual(['Personal01', `${work.replaceAll(' ', '')}02`, 'Vault03locked'])
  const drawn = await page.eval(() => globalThis.drawn)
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
  await expect.poll(lastRows, { timeout: 15_000 }).toContain('Vault02locked')
})

it('reads each locked vault only once at startup', async () => {
  await app.eval(() => vaults.lockAll())
  await page.eval(() => location.reload())
  await expect.poll(() => page.eval(() => globalThis.drawn?.length && globalThis.looked).catch(() => []), { timeout: 15_000 }).toEqual([1, 2, 3, 4])
})
