import type { SiteAnswer, SiteCall, WaitingCall } from '@local/app/site-passkeys/types'
import type { Browser, Page } from '@local/browser-tests'
import { cpSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { ANY_SITE, launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { withReader } from './site-passkeys'
import { closePages, create, lock, openApp, stopBackground } from './vault-help'

// How y3p gets the request of a website for a passkey, and what it leaves to the browser. A page of the tests stands in for the window.

declare global {
  // eslint-disable-next-line vars-on-top
  var results: ({ value?: unknown, error?: unknown } | null)[]
  // eslint-disable-next-line vars-on-top
  var ask: (type: 'get' | 'create', publicKey?: object, more?: object) => number
  // eslint-disable-next-line vars-on-top
  var natives: { type: string, isSame: boolean, isRight: boolean }[]
}

const HOSTS = ['https://*/*', 'http://localhost/*']
const ID = 'AAECAwQFBgcICQoLDA0ODw'

/** What the website has. `{ bytes }` in the options becomes a buffer. */
const SCRIPT = `
  globalThis.results = []
  const bytes = length => new Uint8Array(length).fill(7)
  const base = {
    get: () => ({ challenge: bytes(32) }),
    create: () => ({
      challenge: bytes(32),
      rp: { name: 'Shop' },
      user: { id: bytes(8), name: 'alex', displayName: 'Alex' },
      pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
    }),
  }
  const revive = value => value?.bytes !== undefined
    ? Uint8Array.fromBase64(value.bytes, { alphabet: 'base64url' })
    : Array.isArray(value)
      ? value.map(revive)
      : typeof value === 'object' && value && !(value instanceof AbortSignal) && !ArrayBuffer.isView(value)
        ? Object.fromEntries(Object.entries(value).map(([name, value]) => [name, revive(value)]))
        : value
  globalThis.ask = (type, publicKey, more) => {
    const number = results.push(null) - 1
    const options = { publicKey: publicKey === null ? undefined : { ...base[type](), ...revive(publicKey) }, ...more }
    globalThis.given = options
    navigator.credentials[type](options).then(
      value => { globalThis.credential = value; results[number] = { value: value?.id ?? value } },
      error => results[number] = { error: error?.name ?? error })
    return number
  }`
const HTML = `<title>Shop</title><input autocomplete="username webauthn"><script>${SCRIPT}</script>`
/** Notes what reaches the browser. y3p puts itself in front of it, as it does with that of another extension. */
const NATIVE = `<script>
  globalThis.natives = []
  for (const type of ['get', 'create']) {
    CredentialsContainer.prototype[type] = function (...args) {
      natives.push({ type, isSame: args.length === 1 && args[0] === given, isRight: this === navigator.credentials })
      // It waits in the field until the user chooses something.
      return type === 'get' && args[0]?.mediation === 'conditional' && !globalThis.isQuick
        ? new Promise(() => {})
        : Promise.resolve('browser')
    }
  }
  PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable = async () => false
</script>`

let folder: string
beforeAll(() => {
  // The page of the tests is also the window.
  folder = mkdtempSync(path.join(tmpdir(), 'y3p-catching-'))
  const build = path.resolve(import.meta.dirname, '../dist-test')
  cpSync(build, folder, { recursive: true })
  cpSync(path.join(build, 'test.html'), path.join(folder, 'passkey.html'))
})
afterAll(() => rmSync(folder, { recursive: true, force: true }))

let browser: Browser
let app: Page
const opened: Page[] = []

async function begin(hosts: string[] = []): Promise<void> {
  browser = await launch({
    extension: folder,
    chrome: 'current',
    args: ANY_SITE,
    hosts,
  })
}
/** A vault with nothing in it, and one more for each name. */
async function openVault(): Promise<number> {
  app = await openApp(browser)
  await app.eval(() => chrome.action.setPopup({ popup: 'test.html' }))
  return await create(app, 'Home')
}
async function clean(): Promise<void> {
  for (const page of opened.splice(0)) {
    if (await page.isOpen())
      await page.close()
  }
  await app.eval(async () => {
    for (const { id } of await chrome.windows.getAll({
      windowTypes: ['popup'],
    }))
      await chrome.windows.remove(id!)
    await chrome.storage.local.clear()
  })
  await closePages()
}

/** After what nobody can undo in a browser */
async function restart(hosts?: string[]): Promise<void> {
  opened.splice(0)
  await closePages()
  await browser.close()
  await begin(hosts)
  app = await openApp(browser)
}

async function visit(url: string): Promise<Page> {
  const page = await browser.page(url)
  opened.push(page)
  return page
}
async function siteOf(body = HTML, host = 'shop.example', routes: Record<string, string> = {}): Promise<{ url: (path: string, host?: string) => string }> {
  const site = await browser.site({ '/': body, '/second': body, ...routes }, { secure: true })
  return {
    url: (path, other = host) => site.url(path, other),
  }
}
const ready = (page: Page) => vi.waitFor(async () => expect(await page.eval(() => 'modules' in globalThis)).toBe(true), 10_000)

/** A click on the button of y3p, whose popup then does what the real one does. */
async function arm(page: Page): Promise<string> {
  await browser.click(page)
  const popup = await browser.popup('test.html')
  await ready(popup)
  const state = await popup.eval(async () => {
    const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
    return await modules.armTab(tab!)
  })
  await popup.close()
  return state
}

/** With a click of the user in the page, unless `isQuiet`. In the frame of `inside`, if there is one. */
async function ask(page: Page, type: 'get' | 'create', publicKey: object | null = {}, more: object = {}, isQuiet = false): Promise<number> {
  const { result, exceptionDetails } = await page.send('Runtime.evaluate', {
    expression: `ask(${JSON.stringify([type, publicKey, more]).slice(1, -1)})`,
    userGesture: !isQuiet,
    returnByValue: true,
  })
  expect(exceptionDetails).toBeUndefined()
  return result.value
}
const resultOf = (page: Page, number: number) => page.eval(number => results[number], number)
async function ends(page: Page, number: number, result: object): Promise<void> {
  await expect.poll(() => resultOf(page, number), { timeout: 8000 }).toEqual(result)
}
const goesToBrowser = (page: Page, number: number) => ends(page, number, { value: 'browser' })

async function windows(): Promise<number> {
  return await app.eval(async () => (await chrome.windows.getAll({
    windowTypes: ['popup'],
  })).length)
}
async function theWindow(): Promise<{ page: Page, waiting: WaitingCall }> {
  const page = await browser.opened('passkey.html')
  await ready(page)
  return { page, waiting: (await page.eval(() => modules.readCall(location.hash.slice(1))))! }
}
async function answers(page: Page, waiting: WaitingCall, answer: SiteAnswer, closes = true): Promise<boolean> {
  const isTaken = await page.eval((waiting, answer) => modules.answer(waiting, answer), waiting, answer)
  if (closes)
    await page.close()
  return isTaken
}
const REFUSED: SiteAnswer = { type: 'refused', name: 'NotAllowedError' }

async function addPasskey(number: number, rpId = 'shop.example'): Promise<void> {
  await app.eval((number, rpId, id) => vaults.run(number, 'addEntries', [
    {
      kind: 'password',
      edits: [
        { type: 'name', value: 'Shop' },
        {
          type: 'sitePasskey',
          credentialId: Uint8Array.fromBase64(id, { alphabet: 'base64url' }),
          algorithm: 1,
          privateKey: new Uint8Array(32).fill(1),
          prfSecret: null,
          countsByTime: false,
          rpId,
          userHandle: new Uint8Array(8).fill(7),
          userName: 'alex',
          displayName: 'Alex',
          createdMs: 1n,
        },
      ],
    },
  ]), number, rpId, ID)
}

describe('after one click', () => {
  beforeAll(() => begin())
  afterEach(clean)
  afterAll(() => browser?.close())

  /** A page that y3p was opened on, where `natives` has what reached the browser. */
  async function armed(host?: string, body = NATIVE + HTML): Promise<Page> {
    const page = await visit((await siteOf(body, host)).url('/'))
    expect(await arm(page)).toBe('armed')
    return page
  }
  /** Once, with the same arguments and `this`. */
  async function isNative(page: Page, type: 'get' | 'create', publicKey?: object | null, more?: object, isQuiet = false): Promise<void> {
    const before = await page.eval(() => natives.length)
    const number = await ask(page, type, publicKey, more, isQuiet)
    await goesToBrowser(page, number)
    expect(await page.eval(before => natives.slice(before), before)).toEqual([
      { type, isSame: true, isRight: true },
    ])
    expect(await windows()).toBe(0)
  }

  it('gets the request, and gives the answer to the page', async () => {
    await addPasskey(await openVault())
    const page = await visit((await siteOf()).url('/'))
    // Before the click, nothing of y3p is there.
    expect(await page.eval(() => navigator.credentials.get.toString())).toContain('get()')
    expect(await arm(page)).toBe('armed')
    expect(await arm(page)).toBe('armed')

    const created = await ask(page, 'create', {
      excludeCredentials: [
        {
          type: 'public-key',
          id: { bytes: ID },
        },
      ],
      extensions: {
        credProps: true,
        prf: {
          eval: {
            first: { bytes: 'AQID' },
          },
        },
      },
      timeout: 1000,
    })
    const { page: first, waiting } = await theWindow()
    const { origin } = new URL(await page.eval(() => location.href))
    expect(waiting).toMatchObject({
      call: {
        type: 'create',
        rpId: null,
        rpName: 'Shop',
        challenge: 'BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc',
        user: { id: 'BwcHBwcHBwc', name: 'alex', displayName: 'Alex' },
        exclude: [ID],
        verification: 'preferred',
        timeout: 1000,
        prf: {
          eval: { first: 'AQID', second: null },
        },
        wantsCredProps: true,
      } satisfies SiteCall,
      asker: { origin, topOrigin: null, frameId: 0 },
    })
    // A website cannot make it too short for the user.
    expect(waiting.until - Date.now()).toBeGreaterThan(60_000)
    const json = {
      id: ID,
      rawId: ID,
      type: 'public-key' as const,
      authenticatorAttachment: 'platform' as const,
      clientExtensionResults: {
        credProps: { rk: true },
        prf: {
          enabled: true,
          results: { first: 'AQID' },
        },
      },
      response: {
        clientDataJSON: 'e30',
        attestationObject: 'oA',
        authenticatorData: 'AAAA',
        publicKey: 'AQ',
        publicKeyAlgorithm: -7,
        transports: ['internal'],
      },
    }
    expect(await answers(first, waiting, { type: 'credential', json })).toBe(true)
    await ends(page, created, { value: ID })
    expect(await page.eval(() => {
      const { credential } = globalThis as unknown as { credential: PublicKeyCredential }
      const response = credential.response as AuthenticatorAttestationResponse
      const results = credential.getClientExtensionResults()
      const names = []
      for (const name in credential)
        names.push(name)
      return {
        isReal: credential instanceof PublicKeyCredential && response instanceof AuthenticatorAttestationResponse,
        text: String(credential),
        names,
        rawId: new Uint8Array(credential.rawId).length,
        key: response.getPublicKey()!.byteLength,
        algorithm: response.getPublicKeyAlgorithm(),
        transports: response.getTransports(),
        data: new TextDecoder().decode(response.clientDataJSON),
        authenticator: response.getAuthenticatorData().byteLength,
        prf: results.prf!.results!.first instanceof ArrayBuffer,
        json: JSON.parse(JSON.stringify(credential)),
      }
    })).toEqual({
      isReal: true,
      text: '[object PublicKeyCredential]',
      names: expect.arrayContaining([
        'id',
        'rawId',
        'response',
        'type',
        'getClientExtensionResults',
        'toJSON',
      ]),
      rawId: 16,
      key: 1,
      algorithm: -7,
      transports: ['internal'],
      data: '{}',
      authenticator: 3,
      prf: true,
      json,
    })

    const got = await ask(page, 'get')
    const { page: second, waiting: signingIn } = await theWindow()
    const answer = {
      ...json,
      clientExtensionResults: {},
      response: {
        clientDataJSON: 'e30',
        authenticatorData: 'AAAA',
        signature: 'AQID',
        userHandle: 'Bw',
      },
    }
    expect(await answers(second, signingIn, { type: 'credential', json: answer })).toBe(true)
    await ends(page, got, { value: ID })
    expect(await page.eval(() => {
      const { response } = (globalThis as unknown as { credential: PublicKeyCredential }).credential
      const { signature, userHandle } = response as AuthenticatorAssertionResponse
      return [
        response instanceof AuthenticatorAssertionResponse,
        signature.byteLength,
        userHandle!.byteLength,
      ]
    })).toEqual([true, 3, 1])
  })

  it('stays for the website in this tab, and nowhere else', async () => {
    await addPasskey(await openVault())
    const site = await siteOf()
    const page = await visit(site.url('/'))
    await arm(page)
    const isIn = () => page.eval(() => !navigator.credentials.get.toString().includes('get()'))
    async function go(url: string): Promise<void> {
      await page.send('Page.enable')
      await page.eval(() => void ((globalThis as any).isOld = true))
      await page.send('Page.navigate', { url })
      await vi.waitFor(async () => expect(await page.eval(() => !('isOld' in globalThis) && document.readyState)).toBe('complete'), 10_000)
    }
    expect(await isIn()).toBe(true)
    await go(site.url('/'))
    expect(await isIn()).toBe(true)
    await go(site.url('/second'))
    expect(await isIn()).toBe(true)
    const number = await ask(page, 'get')
    const { page: window, waiting } = await theWindow()
    await answers(window, waiting, REFUSED)
    await ends(page, number, { error: 'NotAllowedError' })

    // Another tab with the same website
    const other = await visit(site.url('/'))
    expect(await other.eval(() => navigator.credentials.get.toString())).toContain('get()')
    await go(site.url('/', 'login.shop.example'))
    expect(await isIn()).toBe(false)
    await go(site.url('/'))
    expect(await isIn()).toBe(false)
  })

  it('gets an autofill request from while the page loads, after a reload', async () => {
    await addPasskey(await openVault())
    const site = await siteOf(`${HTML}<script>ask('get', {}, { mediation: 'conditional' })</script>`)
    const page = await visit(site.url('/'))
    await arm(page)
    const tab = await app.eval(async () => (await chrome.tabs.query({ active: true, lastFocusedWindow: true }))[0]!.id!)
    const held = () => app.eval(tab => modules.heldFor(tab), tab)
    expect(await held()).toBeNull()
    await page.send('Page.reload')
    await expect.poll(held).toMatchObject({
      call: { type: 'get', isConditional: true },
    })
    expect(await app.eval(tab => chrome.action.getBadgeText({ tabId: tab }), tab)).toBe('1')
    expect(await windows()).toBe(0)
    const waiting = (await held())!
    expect(await answers(app, waiting, {
      type: 'credential',
      json: {
        id: ID,
        rawId: ID,
        type: 'public-key',
        clientExtensionResults: {},
        response: { clientDataJSON: 'e30', authenticatorData: 'AAAA', signature: 'AQID' },
      },
    }, false)).toBe(true)
    await ends(page, 0, { value: ID })
    expect(await held()).toBeNull()
    expect(await app.eval(tab => chrome.action.getBadgeText({ tabId: tab }), tab)).toBe('')
  })

  it.each<[string, 'get' | 'create', object | null, object?]>([
    [
      'nothing that fits',
      'get',
      { rpId: 'login.shop.example' },
    ],
    [
      'other passkeys by name',
      'get',
      {
        allowCredentials: [
          {
            type: 'public-key',
            id: { bytes: 'AQID' },
          },
        ],
      },
    ],
    [
      'a wrong RP ID',
      'create',
      {
        rp: { id: 'other.example', name: 'Shop' },
      },
    ],
    [
      'a public suffix',
      'create',
      {
        rp: { id: 'example', name: 'Shop' },
      },
    ],
    [
      'no ES256',
      'create',
      {
        pubKeyCredParams: [
          { type: 'public-key', alg: -257 },
        ],
      },
    ],
    [
      'a key or a phone',
      'create',
      {
        authenticatorSelection: { authenticatorAttachment: 'cross-platform' },
      },
    ],
    [
      'the hint for a key',
      'create',
      {
        hints: ['security-key'],
      },
    ],
    [
      'the hint for a phone',
      'get',
      {
        hints: ['hybrid', 'client-device'],
      },
    ],
    [
      'the attestation of a company',
      'create',
      { attestation: 'enterprise' },
    ],
    [
      'a payment',
      'create',
      {
        extensions: {
          payment: { isPayment: true },
        },
      },
    ],
    [
      'an old key',
      'get',
      {
        allowCredentials: [
          {
            type: 'public-key',
            id: { bytes: 'AQID' },
          },
        ],
        extensions: { appid: 'https://shop.example' },
      },
    ],
    [
      'a large blob read',
      'get',
      {
        extensions: {
          largeBlob: { read: true },
        },
      },
    ],
    [
      'a large blob write',
      'get',
      {
        extensions: {
          largeBlob: {
            write: { bytes: 'AQ' },
          },
        },
      },
    ],
    [
      'a large blob',
      'create',
      {
        extensions: {
          largeBlob: { support: 'required' },
        },
      },
    ],
    [
      'prf values for unknown ids',
      'get',
      {
        extensions: {
          prf: {
            evalByCredential: {
              AQID: {
                first: { bytes: 'AQID' },
              },
            },
          },
        },
      },
    ],
    [
      'a password',
      'get',
      null,
      { password: true },
    ],
    [
      'a password too',
      'get',
      {},
      { password: true },
    ],
    [
      'silence',
      'get',
      {},
      { mediation: 'silent' },
    ],
    [
      'a passkey without a question',
      'create',
      {},
      { mediation: 'conditional' },
    ],
    [
      'a challenge that is text',
      'get',
      { challenge: 'text' },
    ],
    [
      'no challenge',
      'get',
      { challenge: null },
    ],
    [
      'a user without an id',
      'create',
      {
        user: { name: 'alex', displayName: 'Alex' },
      },
    ],
    [
      'too much',
      'create',
      {
        rp: {
          name: 'x'.repeat(5000),
        },
      },
    ],
    [
      'a list that is none',
      'get',
      { allowCredentials: 'all' },
    ],
    [
      'a verification that nobody knows',
      'get',
      { userVerification: 'always' },
    ],
  ])('leaves %s to the browser', async (_what, type, publicKey, more) => {
    await addPasskey(await openVault())
    const page = await armed()
    await isNative(page, type, publicKey, more)
  })

  it('takes a hint for a key only if the website names a passkey that is here', async () => {
    await addPasskey(await openVault())
    const page = await armed()
    const number = await ask(page, 'get', {
      hints: ['security-key'],
      allowCredentials: [
        {
          type: 'public-key',
          id: { bytes: ID },
        },
      ],
    })
    const { page: window, waiting } = await theWindow()
    expect(await answers(window, waiting, { type: 'browser' })).toBe(true)
    await goesToBrowser(page, number)
    expect(await page.eval(() => natives)).toEqual([
      { type: 'get', isSame: true, isRight: true },
    ])
  })

  it('takes a request that is also for old keys', async () => {
    await addPasskey(await openVault())
    const page = await armed()
    for (const [type, publicKey] of [
      [
        'get',
        {
          extensions: { appid: 'https://shop.example' },
        },
      ],
      [
        'create',
        {
          extensions: { appidExclude: 'https://shop.example' },
        },
      ],
    ] as const) {
      const number = await ask(page, type, publicKey)
      const { page: window, waiting } = await theWindow()
      if (waiting.call.type === 'get')
        expect(waiting.call.wantsAppid).toBe(true)
      await answers(window, waiting, REFUSED)
      await ends(page, number, { error: 'NotAllowedError' })
    }
  })

  it('takes a passkey of a parent, but not across a public suffix', async () => {
    await addPasskey(await openVault(), 'shop.com')
    const page = await armed('login.shop.com')
    await isNative(page, 'get')
    const number = await ask(page, 'get', { rpId: 'shop.com' })
    const { page: window, waiting } = await theWindow()
    await answers(window, waiting, REFUSED)
    await ends(page, number, { error: 'NotAllowedError' })

    const hosted = await armed('alex.github.io')
    await isNative(hosted, 'create', {
      rp: { id: 'github.io', name: 'Shop' },
    })
  })

  it('leaves everything to the browser without a vault, or if no locked one is known to have passkeys', async () => {
    await restart()
    await app.eval(() => chrome.action.setPopup({ popup: 'test.html' }))
    const page = await armed()
    await isNative(page, 'create')
    expect(await page.eval(() => PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable())).toBe(false)

    const vault = await create(app, 'Home')
    expect(await page.eval(() => PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable())).toBe(true)
    expect(await page.eval(() => PublicKeyCredential.getClientCapabilities())).toMatchObject({
      conditionalGet: expect.any(Boolean),
      passkeyPlatformAuthenticator: true,
      userVerifyingPlatformAuthenticator: true,
    })
    await lock(app, vault)
    await isNative(page, 'create')
    await isNative(page, 'get')
    await page.eval(() => void ((globalThis as any).isQuick = true))
    await isNative(page, 'get', {}, { mediation: 'conditional' })
  })

  it.each(['is locked', 'is open "Every time"', 'was asleep'])('asks to unlock if a vault with passkeys %s', async (what) => {
    const vault = await openVault()
    await app.eval(number => modules.keepHasSitePasskeys(number, true), vault)
    if (what === 'is locked') {
      await lock(app, vault)
    }
    else if (what === 'was asleep') {
      await app.eval(() => chrome.storage.session.set({ beat: Date.now() - 4 * 60_000 }))
    }
    else {
      await app.eval(async (number) => {
        const key = (await modules.readKeys()).get(number)!
        await modules.removeKey(number)
        await modules.writeKey(number, key, 'everyTime')
      }, vault)
    }
    const page = await armed()
    for (const type of ['get', 'create'] as const) {
      const number = await ask(page, type)
      const { page: window, waiting } = await theWindow()
      await answers(window, waiting, { type: 'browser' })
      await goesToBrowser(page, number)
    }
    // Whether it is one of its passkeys, nobody knows.
    await isNative(page, 'get', {
      hints: ['security-key'],
      allowCredentials: [
        {
          type: 'public-key',
          id: { bytes: ID },
        },
      ],
    })
    // The popup can still answer, once the vault is open. No window opens.
    await ask(page, 'get', {}, { mediation: 'conditional' })
    await expect.poll(() => app.eval(async () =>
      (await modules.allCalls()).some(({ call }) => call.type === 'get' && call.isConditional))).toBe(true)
    expect(await windows()).toBe(0)
  })

  it('refuses for the website if the window is closed', async () => {
    await openVault()
    const page = await armed()
    const number = await ask(page, 'create')
    const { page: window } = await theWindow()
    await window.close()
    await ends(page, number, { error: 'NotAllowedError' })
    expect(await page.eval(() => natives)).toEqual([])
    expect(await app.eval(() => modules.allCalls())).toEqual([])
  })

  it('answers also after the background worker was stopped', async () => {
    await openVault()
    const page = await armed()
    const number = await ask(page, 'create')
    const { page: window } = await theWindow()
    await stopBackground(browser)
    await window.close()
    await ends(page, number, { error: 'NotAllowedError' })
  })

  it('closes the window if the website changes its mind, and gives its reason', async () => {
    await openVault()
    const page = await armed()
    await page.send('Runtime.evaluate', {
      expression: `globalThis.controller = new AbortController(); ask('create', {}, { signal: controller.signal })`,
      userGesture: true,
    })
    const { page: window, waiting } = await theWindow()
    await page.eval(() => (globalThis as any).controller.abort('changed my mind'))
    await ends(page, 0, { error: 'changed my mind' })
    await window.closed()
    expect(await app.eval((waiting, answer) => modules.answer(waiting, answer), waiting, REFUSED)).toBe(false)

    // One that was ended before is for the browser, and so is a signal that is none.
    for (const signal of ['AbortSignal.abort()', '{}']) {
      const number: number = await page.eval(async () => results.length)
      await page.eval(code => void (0, eval)(`ask('create', {}, { signal: ${code} })`), signal) // eslint-disable-line no-eval
      await goesToBrowser(page, number)
    }
    expect(await windows()).toBe(0)
  })

  it('opens one window at a time, and only one for a page that nobody has clicked', async () => {
    await openVault()
    const page = await armed()
    const numbers = []
    for (let i = 0; i < 20; i++)
      numbers.push(await ask(page, 'create', {}, {}, true))
    const { page: window } = await theWindow()
    await expect.poll(async () => (await page.eval(() => results)).filter(Boolean).length).toBe(19)
    expect(await windows()).toBe(1)
    await window.close()
    await expect.poll(async () => (await page.eval(() => results)).filter(result => result?.error).length).toBe(1)
    await sleep(5500)
    await goesToBrowser(page, await ask(page, 'create', {}, {}, true))
    expect(await windows()).toBe(0)

    const number = await ask(page, 'create')
    const { page: second, waiting } = await theWindow()
    await answers(second, waiting, REFUSED)
    await ends(page, number, { error: 'NotAllowedError' })
  })

  it('opens no other window for a page that loads itself again, until somebody clicks there', async () => {
    await openVault()
    const site = await browser.site({ '/': HTML })
    const page = await visit(site.url('/', 'localhost'))
    await withReader(page)
    expect(await arm(page)).toBe('armed')
    async function reload(): Promise<void> {
      await page.eval(() => void setTimeout(() => location.reload()))
      await sleep(500)
      await expect.poll(() => page.eval(() => document.readyState === 'complete' && results.length)).toBe(0)
    }
    await ask(page, 'create', {}, {}, true)
    await (await theWindow()).page.close()
    await reload()
    await ends(page, await ask(page, 'create', {}, {}, true), {
      value: expect.stringMatching(/^[\w-]{20,}$/),
    })
    expect(await windows()).toBe(0)
    await reload()
    const number = await ask(page, 'create')
    await (await theWindow()).page.close()
    await ends(page, number, { error: 'NotAllowedError' })
    // From then on, one more.
    await reload()
    await ask(page, 'create', {}, {}, true)
    await (await theWindow()).page.close()
  })

  it.each(['closes', 'loads another page'])('forgets the autofill request when the tab %s', async (what) => {
    await addPasskey(await openVault())
    const page = await armed()
    const tab = await app.eval(async () => (await chrome.tabs.query({ active: true, lastFocusedWindow: true }))[0]!.id!)
    const badge = () => app.eval(tabId => chrome.action.getBadgeText({ tabId }), tab)
    await ask(page, 'get', {}, { mediation: 'conditional' })
    await expect.poll(badge).toBe('1')
    if (what === 'closes') {
      await page.close()
    }
    else {
      await page.send('Page.navigate', { url: await page.eval(() => new URL('/second', location.href).href) })
      await expect.poll(badge).toBe('')
    }
    await expect.poll(() => app.eval(async tab => (await modules.allCalls()).filter(({ asker }) => asker.tabId === tab), tab)).toEqual([])
  })

  it('ends the request even when the page comes back from the back/forward cache', async () => {
    await openVault()
    const page = await armed()
    await ask(page, 'create')
    const { waiting } = await theWindow()
    await page.send('Page.navigate', { url: await page.eval(() => new URL('/second', location.href).href) })
    await expect.poll(() => page.eval(() => location.pathname).catch(() => '')).toBe('/second')
    await expect.poll(() => app.eval(id => modules.readCall(id), waiting.id)).toBeNull()
    expect(await answers(app, waiting, REFUSED, false)).toBe(false)
    await page.eval(() => void setTimeout(() => history.back()))
    await expect.poll(() => page.eval(() => location.pathname).catch(() => '')).toBe('/')
    await ends(page, 0, { error: 'NotAllowedError' })
  })

  it('works in a page that has replaced everything, and believes nothing of it', async () => {
    await openVault()
    const page = await armed('shop.example', NATIVE + HTML)
    await page.eval(() => {
      const evil = () => {
        throw new Error('replaced')
      }
      Object.assign(globalThis, {
        Promise: evil,
        JSON: null,
        MessageChannel: evil,
        MessageEvent: evil,
        Proxy: evil,
        setTimeout: evil,
        structuredClone: evil,
        dispatchEvent: evil,
      })
      for (const prototype of [
        Array.prototype,
        MessagePort.prototype,
        EventTarget.prototype,
        Function.prototype,
        Uint8Array.prototype,
      ]) {
        for (const name of [
          'map',
          'push',
          'forEach',
          'postMessage',
          'dispatchEvent',
          'addEventListener',
          'apply',
          'call',
          'bind',
          'toBase64',
        ]) {
          if (Object.hasOwn(prototype, name) && !(prototype === Array.prototype && (name === 'map' || name === 'push')))
            (prototype as any)[name] = evil
        }
      }
    })
    const number = await ask(page, 'create', { origin: 'https://bank.example' })
    const { page: window, waiting } = await theWindow()
    expect(waiting.asker.origin).toMatch(/^https:\/\/shop\.example/)
    await answers(window, waiting, { type: 'refused', name: 'InvalidStateError' })
    await ends(page, number, { error: 'InvalidStateError' })
  })

  it('looks like what was there', async () => {
    await openVault()
    const page = await visit((await siteOf()).url('/'))
    const look = () => page.eval(async () => {
      const { value, ...rest } = Object.getOwnPropertyDescriptor(CredentialsContainer.prototype, 'create')!
      const other = await value.call({}, {}).then(() => 'fine', (error: Error) => error.name)
      const nothing = await navigator.credentials.create().then(value => value, (error: Error) => error.name)
      return {
        ...rest,
        other,
        nothing,
        name: value.name,
        length: value.length,
        isNative: value.toString().includes('[native code]'),
        keys: Object.keys(navigator.credentials),
        globals: Object.keys(globalThis).filter(name => /y3p|passkey/i.test(name)),
        isNew: Reflect.ownKeys(value).join(),
      }
    })
    const before = await look()
    await arm(page)
    expect(await look()).toEqual(before)
    expect(before.other).toBe('TypeError')
  })

  it('says that another extension has fixed its own function', async () => {
    await openVault()
    const page = await visit((await siteOf(`${HTML}<script>
      Object.defineProperty(navigator.credentials, 'get', { value: () => Promise.resolve('other'), writable: false, configurable: false })
    </script>`)).url('/'))
    const tab = await app.eval(async () => (await chrome.tabs.query({ active: true, lastFocusedWindow: true }))[0]!.id!)
    await arm(page)
    await expect.poll(() => app.eval(tab => modules.pageNotice(tab), tab)).toBe('taken')
    await ends(page, await ask(page, 'get'), { value: 'other' })
    await page.send('Page.reload')
    await sleep(500)
    expect(await page.eval(() => document.readyState)).toBe('complete')
  })

  it('goes on with the browser after y3p was updated', async () => {
    await openVault()
    const page = await armed()
    const number = await ask(page, 'create')
    await theWindow()
    await app.eval(() => void setTimeout(() => chrome.runtime.reload(), 100))
    await goesToBrowser(page, number)
    await isNativeAtOnce(page)
    // For the next tests
    await restart()
  })
  async function isNativeAtOnce(page: Page): Promise<void> {
    const started = Date.now()
    await goesToBrowser(page, await ask(page, 'create'))
    expect(Date.now() - started).toBeLessThan(1000)
  }

  it('needs an address that can have passkeys', async () => {
    await openVault()
    const site = await browser.site({ '/': HTML })
    expect(await arm(await visit(site.url('/')))).toBe('notAllowed')
    const page = await visit(site.url('/', 'localhost'))
    expect(await arm(page)).toBe('armed')
    const number = await ask(page, 'create')
    const { page: window, waiting } = await theWindow()
    expect(waiting.asker.origin).toMatch(/^http:\/\/localhost:/)
    await answers(window, waiting, REFUSED)
    await ends(page, number, { error: 'NotAllowedError' })
  })
})

describe('on every website', () => {
  let vault: number
  beforeAll(() => begin(HOSTS))
  beforeEach(async () => {
    vault = await openVault()
    expect(await turn(true)).toBe(true)
  })
  afterEach(clean)
  afterAll(() => browser?.close())

  /** The switch asks in the click on it. */
  async function turn(isOn: boolean): Promise<boolean> {
    const { result, exceptionDetails } = await app.send('Runtime.evaluate', {
      expression: `modules.setEverywhere(${isOn})`,
      userGesture: true,
      awaitPromise: true,
      returnByValue: true,
    })
    expect(exceptionDetails).toBeUndefined()
    return result.value
  }
  const isIn = (page: Page) => page.eval(() => !navigator.credentials.get.toString().includes('get()'))

  it('is there before the scripts of a page, once', async () => {
    const page = await visit((await siteOf(`<script>globalThis.first = navigator.credentials.get.toString()</script>${HTML}`)).url('/'))
    expect(await page.eval(() => (globalThis as any).first)).not.toContain('get()')
    // The click adds nothing: the page would ask twice.
    const own = () => page.eval(() => void ((globalThis as any).own = navigator.credentials.get))
    await own()
    expect(await arm(page)).toBe('armed')
    expect(await page.eval(() => (globalThis as any).own === navigator.credentials.get)).toBe(true)
    expect(await app.eval(async () => (await chrome.scripting.getRegisteredContentScripts()).map(({ id }) => id).sort())).toEqual([
      'every-bridge',
      'every-page',
      'quick-field',
      'save-login',
    ])
  })

  it('leaves passkeys of the browser as they are', async () => {
    const site = await browser.site({ '/': HTML })
    const page = await visit(site.url('/', 'localhost'))
    await withReader(page)
    expect(await isIn(page)).toBe(true)
    // The user goes on with the browser.
    const number = await ask(page, 'create', {
      authenticatorSelection: { residentKey: 'required', userVerification: 'required' },
    })
    const { page: window, waiting } = await theWindow()
    await answers(window, waiting, { type: 'browser' })
    await expect.poll(() => resultOf(page, number), { timeout: 8000 }).toEqual({
      value: expect.stringMatching(/^[\w-]{20,}$/),
    })
    const { value } = (await resultOf(page, number))!

    // Nothing of y3p fits from here on.
    await ends(page, await ask(page, 'get'), { value })
    await ends(page, await ask(page, 'get', {}, { mediation: 'conditional' }), { value })
    await ends(page, await ask(page, 'create', {
      excludeCredentials: [
        {
          type: 'public-key',
          id: { bytes: value },
        },
      ],
      hints: ['security-key'],
    }), { error: 'InvalidStateError' })
    expect(await windows()).toBe(0)
  })

  it('leaves an autofill request to the browser too, and ends it with the page or the answer', async () => {
    const site = await browser.site({ '/': HTML })
    await addPasskey(vault, 'localhost')
    const page = await visit(site.url('/', 'localhost'))
    const tab = await app.eval(async () => (await chrome.tabs.query({ active: true, lastFocusedWindow: true }))[0]!.id!)
    const held = () => app.eval(tab => modules.heldFor(tab), tab)
    const conditional = (signal: string) => page.eval(code => void (0, eval)( // eslint-disable-line no-eval
      `globalThis.controller = new AbortController(); ask('get', {}, { mediation: 'conditional'${code} })`,
    ), signal)

    await conditional(', signal: controller.signal')
    await expect.poll(held).not.toBeNull()
    await page.eval(() => (globalThis as any).controller.abort('enough'))
    await ends(page, 0, { error: 'enough' })
    expect(await held()).toBeNull()

    // Its own passkey, while y3p holds the request
    await conditional('')
    await expect.poll(held).not.toBeNull()
    await withReader(page)
    const waiting = (await held())!
    expect(await app.eval((waiting, answer) => modules.answer(waiting, answer), waiting, {
      type: 'credential' as const,
      json: {
        id: ID,
        rawId: ID,
        type: 'public-key',
        clientExtensionResults: {},
        response: { clientDataJSON: 'e30', authenticatorData: 'AAAA', signature: 'AQID' },
      },
    })).toBe(true)
    await ends(page, 1, { value: ID })

    // The browser waits for nothing any more, or it would refuse this one.
    const number = await ask(page, 'create')
    const { page: window, waiting: next } = await theWindow()
    await answers(window, next, { type: 'browser' })
    await expect.poll(() => resultOf(page, number), { timeout: 8000 }).toEqual({
      value: expect.stringMatching(/^[\w-]{20,}$/),
    })
  })

  /** The page in a frame, over the protocol. Another website has a process of its own. */
  async function inFrame(allow: string, { sandbox = '', host = 'frame.example', path = '/', body = HTML } = {}): Promise<{ top: Page, run: (code: string) => Promise<any> }> {
    const inner = await siteOf(body, host, {
      '/nested': `<iframe id=inner src="/" allow="publickey-credentials-get"></iframe>`,
    })
    const outer = await siteOf(`<title>Top</title><iframe id=frame allow="${allow}" ${sandbox} src="${inner.url(path)}"></iframe>`)
    const top = await visit(outer.url('/'))
    const id = await app.eval(async () => (await chrome.tabs.query({ active: true, lastFocusedWindow: true }))[0]!.id!)
    async function run(code: string): Promise<any> {
      return await app.eval(async (id, code, host) => {
        const frames = await chrome.scripting.executeScript({
          target: { tabId: id, allFrames: true },
          world: 'MAIN',
          func: (code: string, host: string) => location.hostname === host && 'ask' in globalThis
            // eslint-disable-next-line no-eval
            ? (0, eval)(code)
            : null,
          args: [code, host],
        })
        return frames.map(({ result }) => result).find(result => result !== null) ?? null
      }, id, code, host)
    }
    await expect.poll(() => run('1')).toBe(1)
    return { top, run }
  }

  it.each([
    ['', '/'],
    ['in another frame, ', '/nested'],
  ])('takes a frame of another website only if %sthe page lets it, and names both', async (_where, path) => {
    await addPasskey(vault, 'frame.example')
    const { run } = await inFrame('publickey-credentials-get; publickey-credentials-create', { path })
    expect(await run(`ask('get')`)).toBe(0)
    const { page: window, waiting } = await theWindow()
    expect(waiting.asker).toMatchObject({
      origin: expect.stringMatching(/^https:\/\/frame\.example/),
      topOrigin: expect.stringMatching(/^https:\/\/shop\.example/),
    })
    await answers(window, waiting, REFUSED)
    await expect.poll(() => run('results[0]')).toEqual({ error: 'NotAllowedError' })
    // A new one only outside of frames
    await run(`ask('create')`)
    await sleep(1000)
    expect(await windows()).toBe(0)
    expect(await app.eval(() => modules.allCalls())).toEqual([])
  })

  it.each([
    ['is not allowed to', '', ''],
    ['has no origin', 'publickey-credentials-get', 'sandbox="allow-scripts"'],
  ])('leaves a frame to the browser that %s', async (_what, allow, sandbox) => {
    await addPasskey(vault, 'frame.example')
    const { run } = await inFrame(allow, { sandbox })
    await run(`ask('get')`)
    await expect.poll(() => run('results[0]')).toEqual({
      error: expect.any(String),
    })
    expect(await windows()).toBe(0)
  })

  it.each(['switch', 'permission'])('leaves a loaded frame to the browser when the %s goes away', async (what) => {
    await addPasskey(vault, 'frame.example')
    // Keep host access so we can observe the browser in the frame, even with the switch off.
    async function stop(): Promise<void> {
      await app.eval(async () => {
        await modules.forgetEverywhere()
        await modules.updateScripts()
      })
    }
    await stop()
    const { top, run } = await inFrame('publickey-credentials-get', { body: NATIVE + HTML })
    expect(await arm(top)).toBe('armed')
    expect(await turn(true)).toBe(true)
    await run(`ask('get')`)
    const { waiting } = await theWindow()
    const badge = () => app.eval(tabId => chrome.action.getBadgeText({ tabId }), waiting.asker.tabId)
    await run(`ask('get', {}, { mediation: 'conditional' })`)
    await expect.poll(badge).toBe('1')
    if (what === 'switch') {
      await stop()
    }
    else {
      await app.eval(() => chrome.permissions.remove({
        origins: ['http://localhost/*'],
      }))
    }
    await expect.poll(windows).toBe(0)
    await expect.poll(() => run('results[0]'), { timeout: 8000 }).toEqual({ value: 'browser' })
    expect(await badge()).toBe('')
    expect(await app.eval(() => modules.allCalls())).toEqual([])

    // The browser can revoke a permission before the background worker clears the switch.
    if (what === 'permission')
      await app.eval(() => chrome.storage.local.set({ passkeysEverywhere: true }))
    await run(`ask('get', {}, { mediation: 'conditional' })`)
    await expect.poll(() => run('natives.length')).toBe(3)
    expect(await app.eval(() => modules.allCalls())).toEqual([])
    if (what === 'permission')
      await restart(HOSTS)
  })

  it('leaves the pages alone after it was turned off, and gives the access back', async () => {
    const before = await visit((await siteOf()).url('/'))
    expect(await isIn(before)).toBe(true)
    expect(await turn(false)).toBe(false)
    expect(await app.eval(() => chrome.scripting.getRegisteredContentScripts())).toEqual([])
    expect(await app.eval(async () => (await chrome.permissions.getAll()).origins)).toEqual(['http://localhost/*'])
    await app.eval(() => modules.keepPermissions([]))
    expect(await app.eval(async () => (await chrome.permissions.getAll()).origins)).toEqual([])
    const after = await visit((await siteOf()).url('/'))
    expect(await isIn(after)).toBe(false)
    // Nobody can answer the question for it in this browser again.
    await restart(HOSTS)
  })

  it('ends when the user takes the access back in the settings of the browser', async () => {
    await app.eval(() => chrome.permissions.remove({
      origins: ['https://*/*'],
    }))
    await expect.poll(() => app.eval(() => chrome.scripting.getRegisteredContentScripts())).toEqual([])
    await restart(HOSTS)
  })
})

describe('beside a storage for sync', () => {
  const STORAGE = 'https://storage.example/*'
  beforeAll(() => begin([...HOSTS, STORAGE]))
  afterAll(() => browser?.close())

  it('keeps both permissions while it is on, and asks for that of the storage again when it is turned off', async () => {
    await openVault()
    const origins = () => app.eval(async () => (await chrome.permissions.getAll()).origins!.sort())
    const click = (code: string) => app.send('Runtime.evaluate', {
      expression: code,
      userGesture: true,
      awaitPromise: true,
      returnByValue: true,
    })
    await click('modules.setEverywhere(true)')
    await app.eval(() => modules.keepPermissions(['https://storage.example/y3p']))
    expect(await origins()).toEqual([...HOSTS, STORAGE].sort())

    // Chrome has no answer here, so the test only sees that y3p asks, and that Chrome lets it.
    await app.eval(() => {
      const request = chrome.permissions.request.bind(chrome.permissions)
      chrome.permissions.request = (async (wanted: chrome.permissions.Permissions) => {
        const asked = Object.assign(globalThis, {
          asked: { wanted, error: '' },
        }).asked
        void request(wanted).catch((error: Error) => asked.error = error.message)
        await new Promise(resolve => setTimeout(resolve, 500))
        return true
      }) as typeof chrome.permissions.request
    })
    await click('modules.setEverywhere(false)')
    expect(await app.eval(() => (globalThis as any).asked)).toEqual({
      wanted: {
        origins: [STORAGE],
      },
      error: '',
    })
    await closePages()
  })
})
