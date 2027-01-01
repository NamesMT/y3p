import type { Browser, Page } from '@local/browser-tests'
import type { Answer, Lab } from '@local/passkey-lab'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { ANY_SITE, launch } from '@local/browser-tests'
import { startLab } from '@local/passkey-lab'
import { afterAll, afterEach, beforeAll, beforeEach, expect, it } from 'vitest'
import { give, goToSettings, prepare, press, shows, unlockWith } from './daily-help'
import { calm, choose, passkeyWindow, withReader } from './site-passkeys'
import { PASSWORD } from './vault-help'

// A website checks the answers of the shipped extension with an independent WebAuthn library.
const AAGUID = 'cf4e3769-075a-4d16-a3fb-676737ed010a'
let profile: string
let browser: Browser
let settings: Page
let site: Lab
let number = 0
const pages: Page[] = []

beforeAll(async () => {
  profile = mkdtempSync(path.join(tmpdir(), 'y3p-interoperability-'))
  await prepare(profile, ['Home'])
  browser = await launch({
    extension: 'shipped',
    chrome: 'current',
    profile,
    args: ANY_SITE,
    hosts: ['https://*/*', 'http://localhost/*'],
  })
})
beforeEach(async () => {
  if (!settings) {
    settings = await browser.page('vault.html#1')
    await unlockWith(settings, PASSWORD)
    await shows(settings, 'Lock Home')
    await goToSettings(settings, 'Filling')
    await press(settings, 'Enable always-on site access')
    await shows(settings, 'Reload pages that are already open.')
  }
  site = await startLab({ host: `shop${++number}.example`, embedder: 'news.example' })
})
afterEach(async () => {
  for (const page of pages.splice(0))
    await page.close()
  await site?.close()
})
afterAll(async () => {
  await browser?.close()
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
})

async function visit(path: string): Promise<Page> {
  const page = await browser.page(site.url(path))
  pages.push(page)
  return page
}

async function approve(action: 'Create passkey' | 'Sign in', verify: boolean): Promise<Answer> {
  const before = site.answers.length
  const prompt = await passkeyWindow(browser)
  await shows(prompt, site.rpId)
  await choose(prompt, action)
  if (verify) {
    await shows(prompt, 'Confirm it’s you', '[role=dialog]')
    await calm()
    await give(prompt)
  }
  await prompt.closed()
  await expect.poll(() => site.answers[before], { timeout: 10_000 }).toMatchObject({
    verified: true,
    userName: 'alex',
    userVerified: verify,
    backedUp: false,
    counter: 0,
    aaguid: AAGUID,
    origin: site.origin,
  })
  const checked = site.answers[before]!
  expect(checked.toJSON).toEqual(checked.json)
  return checked
}

it.each([
  ['bare', false],
  ['appid', false],
  ['shape-webauthn-io', false],
  ['shape-google', false],
  ['shape-github', true],
  ['shape-microsoft', true],
  ['shape-amazon', false],
] as const)('creates and uses a passkey with the options of %s', async (path, verify) => {
  const page = await visit(`/${path}`)
  await page.click('#register')
  const created = await approve('Create passkey', verify)
  expect(created.kind).toBe('registration')
  await page.click('#sign-in')
  const used = await approve('Sign in', verify)
  expect(used).toMatchObject({ kind: 'authentication', credentialId: created.credentialId, crossOrigin: false })
  if (path === 'appid')
    expect(used.extensions).toEqual({ appid: false })
})

it('answers prf at creation, with two inputs and for one named passkey', async () => {
  const page = await visit('/prf')
  await page.click('#register')
  const created = await approve('Create passkey', true)
  expect(created.extensions?.prf).toMatchObject({
    enabled: true,
    results: {
      first: expect.stringMatching(/^[\w-]{43}$/),
    },
  })
  const { results } = created.extensions!.prf as { results: { first: string } }
  await page.click('#sign-in')
  const used = await approve('Sign in', true)
  expect(used.extensions?.prf).toEqual({
    results: {
      first: results.first,
      second: expect.stringMatching(/^[\w-]{43}$/),
    },
  })
  expect((used.extensions?.prf as { results: { second: string } }).results.second).not.toBe(results.first)
  const named = await visit('/prf?variant=enable')
  await named.click('#sign-in')
  expect((await approve('Sign in', true)).extensions?.prf).toEqual({ results })
})

it('hands over to the browser and leaves it the sign-in for its own passkey', async () => {
  const page = await visit('/exclude')
  await withReader(page)
  await page.click('#register')
  const prompt = await passkeyWindow(browser)
  await shows(prompt, site.rpId)
  await choose(prompt, 'Use browser or security key')
  await prompt.closed()
  await shows(page, 'Verified: alex', 'output')
  expect(site.answers[0]?.aaguid).not.toBe(AAGUID)
  await page.click('#sign-in')
  await expect.poll(() => site.answers[1], { timeout: 10_000 }).toMatchObject({
    verified: true,
    kind: 'authentication',
    credentialId: site.answers[0]!.credentialId,
  })
})
