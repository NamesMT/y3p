import type { BrowserContext, Page } from 'playwright'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { chromium } from 'playwright'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { draw, file, LINK } from '../src/testing'

// The built package in a tiny unpacked extension, in headless Chromium. Needs `pnpm build`, and once
// `pnpm exec playwright install chromium`.

const root = path.resolve(import.meta.dirname, '..')

let extension: string
let context: BrowserContext
let page: Page
beforeAll(async () => {
  extension = mkdtempSync(path.join(tmpdir(), 'y3p-extension-'))
  cpSync(path.join(root, 'test/extension'), extension, { recursive: true })
  mkdirSync(path.join(extension, 'dist'))
  // What a bundler does: a browser finds no package by its name.
  const code = readFileSync(path.join(root, 'dist/index.js'), 'utf8')
  writeFileSync(path.join(extension, 'dist/index.js'), code.replace('"@y3p/core"', '"./core/index.js"'))
  cpSync(path.join(root, '../core/dist'), path.join(extension, 'dist/core'), { recursive: true })
  cpSync(path.join(root, 'pkg/import_bg.wasm'), path.join(extension, 'pkg/import_bg.wasm'))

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

/** Calls a function of `page.js`. */
function call(name: string, ...values: unknown[]): Promise<unknown> {
  return page.evaluate(`${name}(...${JSON.stringify(values)})`)
}

const picture = {
  ...draw(),
  rgba: Array.from(draw().rgba),
}

it('reads a canvas', async () => {
  expect(await call('readCanvas', picture)).toEqual([LINK])
})

it('reads a frame of a camera', async () => {
  expect(await call('readCamera', picture)).toEqual([LINK])
})

it('reads a backup, with a module that the page has compiled', async () => {
  const backup = Array.from(file('authenticator-8.0.2-password.json'))
  expect(await call('readBackup', backup, 'Caf\u00E9 au lait ')).toBeGreaterThan(1)
  expect(await call('readBackup', backup, 'Caf\u00E9 au lait')).toBe('ImportError: WrongPassword')
})
