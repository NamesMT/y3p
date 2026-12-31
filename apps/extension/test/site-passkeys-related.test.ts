import type { Browser } from '@local/browser-tests'
import type { Lab } from '@local/passkey-lab'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { startLab } from '@local/passkey-lab'
import { afterAll, beforeAll, beforeEach, expect, it } from 'vitest'
import { goToSettings, prepare, press, shows, unlockWith } from './daily-help'
import { choose, passkeyWindow } from './site-passkeys'
import { PASSWORD } from './vault-help'

const host = 'shop.example.org'
const rpId = 'accounts.example.com'
let profile: string
let browser: Browser
let shop: Lab
let other: Lab

beforeAll(async () => {
  profile = mkdtempSync(path.join(tmpdir(), 'y3p-related-'))
  await prepare(profile, ['Home'])
  shop = await startLab({ host, rpId, publishOrigin: true })
  other = await startLab({ host, rpId })
  // The RP serves its list on HTTPS port 443. Only the first shop's port is on it.
  browser = await launch({
    extension: 'shipped',
    chrome: 'current',
    profile,
    args: [
      `--host-resolver-rules=MAP ${rpId} 127.0.0.1:${new URL(shop.origin).port}, MAP * 127.0.0.1`,
      '--ignore-certificate-errors',
    ],
    hosts: ['https://*/*', 'http://localhost/*'],
  })
})

let ready = false
beforeEach(async () => {
  if (ready)
    return
  const settings = await browser.page('vault.html#1')
  await unlockWith(settings, PASSWORD)
  await shows(settings, 'Lock Home')
  await goToSettings(settings, 'Filling')
  await press(settings, 'Work on every website')
  await shows(settings, 'Reload pages that are already open.')
  ready = true
})

afterAll(async () => {
  await browser?.close()
  await shop?.close()
  await other?.close()
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
})

it('shows both websites and signs for the listed origin with the other website’s RP ID', async () => {
  const page = await browser.page(shop.url('/button'))
  for (const [button, action, kind] of [
    ['#register', 'Create passkey', 'registration'],
    ['#sign-in', 'Sign in', 'authentication'],
  ] as const) {
    await page.click(button)
    const prompt = await passkeyWindow(browser)
    await shows(prompt, host)
    await shows(prompt, rpId)
    await choose(prompt, action)
    await prompt.closed()
    // The independent verifier checks the RP ID hash and the origin in clientDataJSON.
    await expect.poll(() => shop.answers.at(-1), { timeout: 10_000 }).toMatchObject({
      kind,
      verified: true,
      origin: shop.origin,
      crossOrigin: false,
      userName: 'alex',
    })
  }
  expect(shop.answers[1]!.credentialId).toBe(shop.answers[0]!.credentialId)
})

it('leaves the same host on an unlisted port to Chrome', async () => {
  const page = await browser.page(other.url('/button'))
  await page.click('#register')
  await shows(page, 'Error: SecurityError', 'output')
  expect(other.answers).toEqual([])
})
