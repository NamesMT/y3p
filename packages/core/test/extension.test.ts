import type { BrowserContext, Page } from 'playwright'
import { cpSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { chromium } from 'playwright'
import { afterAll, beforeAll, expect, it } from 'vitest'

// The built package in a tiny unpacked extension, in headless Chromium. Needs `pnpm build`, and once
// `pnpm exec playwright install chromium`.

const root = path.resolve(import.meta.dirname, '..')

let extension: string
let context: BrowserContext
let page: Page
beforeAll(async () => {
  extension = mkdtempSync(path.join(tmpdir(), 'y3p-extension-'))
  cpSync(path.join(root, 'test/extension'), extension, { recursive: true })
  cpSync(path.join(root, 'dist'), path.join(extension, 'dist'), { recursive: true })
  cpSync(path.join(root, 'pkg/core_bg.wasm'), path.join(extension, 'pkg/core_bg.wasm'))

  context = await chromium.launchPersistentContext('', {
    // The whole browser: the smaller one for tests has no extensions.
    channel: 'chromium',
    args: [`--disable-extensions-except=${extension}`, `--load-extension=${extension}`],
  })
  const worker = context.serviceWorkers()[0] ?? await context.waitForEvent('serviceworker')
  page = await context.newPage()
  await page.goto(new URL('page.html', worker.url()).href)
})

afterAll(async () => {
  await context?.close()
  rmSync(extension, { recursive: true, force: true })
})

for (const place of ['inPage', 'inWorker']) {
  it(`works ${place === 'inPage'
    ? 'in an extension page'
    : 'in its service worker'}`, async () => {
    await expect(page.evaluate(`${place}()`)).resolves.toEqual({ name: 'Home', value: 'a secret' })
  })
}

// `src/website.test.ts` runs in Node.js, whose addresses differ from Chrome's here.
it.each([
  ['two words', null],
  ['two\u3000words', null],
  ['a*b.example', null],
  ['bücher.example', 'https://xn--bcher-kva.example'],
])('gives the written form of %j in Chrome', async (text, address) => {
  await expect(page.evaluate(`websiteAddress(${JSON.stringify(text)})`)).resolves.toBe(address)
})
