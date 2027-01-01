import type { Browser } from '@local/browser-tests'
import type { Lab } from '@local/passkey-lab'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { startLab } from '@local/passkey-lab'
import { afterAll, beforeAll, beforeEach, expect, it } from 'vitest'
import { goToSettings, lockLast, openPopup, prepare, press, shows, unlockWith } from './daily-help'
import { calm, choose, passkeyWindow } from './site-passkeys'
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
  await press(settings, 'Enable always-on site access')
  await shows(settings, 'Reload pages that are already open.')
  ready = true
})

afterAll(async () => {
  await browser?.close()
  await shop?.close()
  await other?.close()
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
})

async function registered() {
  if (!shop.answers.length) {
    const page = await browser.page(shop.url('/button'))
    await page.click('#register')
    const prompt = await passkeyWindow(browser)
    await shows(prompt, host)
    await shows(prompt, rpId)
    await choose(prompt, 'Create passkey')
    await prompt.closed()
    await shows(page, 'Verified: alex', 'output')
    await page.close()
  }
  expect(shop.answers[0]).toMatchObject({
    kind: 'registration',
    verified: true,
    origin: shop.origin,
    crossOrigin: false,
  })
  return shop.answers[0]!.credentialId
}

it('shows both websites before unlocking and before approving a related sign-in', async () => {
  const credentialId = await registered()
  const vault = await browser.page('vault.html#1')
  await lockLast(vault, 'Home')
  const page = await browser.page(shop.url('/button'))
  await page.click('#sign-in')
  const prompt = await passkeyWindow(browser)
  await shows(prompt, 'is asking for a passkey')
  await shows(prompt, host)
  await shows(prompt, rpId)
  await calm()
  await unlockWith(prompt, PASSWORD)
  await shows(prompt, 'Sign in with a passkey')
  await shows(prompt, host)
  await shows(prompt, rpId)
  await choose(prompt, 'Sign in')
  await prompt.closed()
  await shows(page, 'Verified: alex', 'output')
  // The independent verifier checks the RP ID hash and the origin in clientDataJSON.
  expect(shop.answers.at(-1)).toMatchObject({
    kind: 'authentication',
    verified: true,
    credentialId,
    origin: shop.origin,
    crossOrigin: false,
    userName: 'alex',
  })
})

it('asks again in the popup before signing a conditional request with the only matching passkey', async () => {
  const credentialId = await registered()
  const before = shop.answers.length
  const page = await browser.page(shop.url('/autofill'))
  const popup = await openPopup(browser, page)
  await choose(popup, 'Sign in with a passkey')
  await shows(popup, host, 'body')
  await shows(popup, rpId, 'body')
  expect(shop.answers).toHaveLength(before)
  await choose(popup, 'Sign in')
  await shows(page, 'Verified: alex', 'output')
  expect(shop.answers.at(-1)).toMatchObject({
    kind: 'authentication',
    verified: true,
    credentialId,
    origin: shop.origin,
  })
})

it('leaves the same host on an unlisted port to Chrome', async () => {
  const page = await browser.page(other.url('/button'))
  await page.click('#register')
  await shows(page, 'Error: SecurityError', 'output')
  expect(other.answers).toEqual([])
})

it('closes a pending related-origin prompt when access to all sites is revoked', async () => {
  await registered()
  const before = shop.answers.length
  const vault = await browser.page('vault.html#1')
  const page = await browser.page(shop.url('/button'))
  await page.click('#sign-in')
  const prompt = await passkeyWindow(browser)
  await shows(prompt, 'Sign in with a passkey')
  expect(await vault.eval(() => chrome.permissions.remove({
    origins: ['https://*/*'],
  }))).toBe(true)
  await prompt.closed()
  await expect.poll(() => vault.eval(async () => Object.keys(await chrome.storage.session.get(null)).filter(name => name.startsWith('site-call-')))).toEqual([])
  expect(shop.answers).toHaveLength(before)
})
