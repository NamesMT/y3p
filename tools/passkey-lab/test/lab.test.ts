import type { Browser, BrowserContext, CDPSession, Frame, Page } from 'playwright'
import type { Lab } from '../src/lab.ts'
import { Buffer } from 'node:buffer'
import { createHash } from 'node:crypto'
import { chromium } from 'playwright'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { PRF_FIRST, startLab } from '../src/lab.ts'

// The lab itself, with Chrome's virtual authenticator: it must accept right answers and refuse wrong ones.

declare global {
  // eslint-disable-next-line vars-on-top
  var lab: any
}

interface Result { kind: string, error?: string, isReason?: boolean, json?: any, toJSON?: any, held?: boolean, verdict?: { verified: boolean, error: string | null, userName: string | null } }

let browser: Browser
let lab: Lab
let context: BrowserContext
let page: Page
let cdp: CDPSession
let authenticator: string

beforeAll(async () => {
  browser = await chromium.launch({
    args: ['--ignore-certificate-errors'],
  })
  lab = await startLab()
})
afterAll(async () => {
  await browser?.close()
  await lab?.close()
})

/** A new profile with an authenticator in it, like a phone with a fingerprint. */
async function authenticate(options: { hasUserVerification?: boolean, hasPrf?: boolean } = {}): Promise<void> {
  context = await browser.newContext()
  page = await context.newPage()
  cdp = await context.newCDPSession(page)
  await cdp.send('WebAuthn.enable')
  ;({ authenticatorId: authenticator } = await cdp.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      ctap2Version: 'ctap2_1',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: options.hasUserVerification ?? true,
      isUserVerified: true,
      hasPrf: options.hasPrf ?? true,
      automaticPresenceSimulation: true,
    },
  }))
}
beforeEach(() => authenticate())
afterEach(async () => {
  lab.answers.length = 0
  await context?.close()
})

async function open(path: string, url = lab.url(path)): Promise<Page> {
  await page.goto(url)
  return page
}

function call(where: Page | Frame, type: 'register' | 'signIn', options: object = {}): Promise<Result> {
  return where.evaluate(([type, options]) => globalThis.lab[type](options), [type, options] as const)
}

/** Registers alex on the page, and gives the answer. */
async function register(path = '/button', name = 'alex'): Promise<Result> {
  await open(path)
  const result = await call(page, 'register', { name })
  expect(result.verdict, JSON.stringify(result)).toMatchObject({ verified: true, userName: name })
  return result
}

const base = (data: Uint8Array) => data.toBase64({ alphabet: 'base64url', omitPadding: true })
const bytes = (text: string) => Uint8Array.fromBase64(text, { alphabet: 'base64url' })
/** A copy of the answer, with one part of the response changed. */
function changed(json: any, part: string, change: (data: Uint8Array) => Uint8Array): any {
  const copy = structuredClone(json)
  copy.response[part] = base(change(bytes(copy.response[part])))
  return copy
}
function withClientData(json: any, change: (data: any) => object): any {
  return changed(json, 'clientDataJSON', data => new TextEncoder().encode(JSON.stringify(change(JSON.parse(new TextDecoder().decode(data))))))
}
function flip(index: number) {
  return (data: Uint8Array) => {
    const copy = data.slice()
    copy[index < 0
      ? copy.length + index
      : index]! ^= 1
    return copy
  }
}

describe('the button page', () => {
  it('registers and signs in, and keeps both answers', async () => {
    const before = lab.answers.length
    const created = await register()
    expect(created.json.clientExtensionResults.credProps).toEqual({ rk: true })
    // `toJSON` of the browser writes the same answer.
    expect(created.toJSON.id).toBe(created.json.id)
    expect(created.toJSON.response.attestationObject).toBe(created.json.response.attestationObject)
    const signedIn = await call(page, 'signIn')
    expect(signedIn.verdict).toMatchObject({ verified: true, userName: 'alex' })
    expect(signedIn.json.id).toBe(created.json.id)
    expect(lab.answers.slice(before).map(({ kind, verified, page, userVerified, crossOrigin }) => ({
      kind,
      verified,
      page,
      userVerified,
      crossOrigin,
    })))
      .toEqual([
        {
          kind: 'registration',
          verified: true,
          page: 'button',
          userVerified: true,
          crossOrigin: false,
        },
        {
          kind: 'authentication',
          verified: true,
          page: 'button',
          userVerified: true,
          crossOrigin: false,
        },
      ])
    expect(lab.credentials.get(created.json.id)).toMatchObject({ userName: 'alex', page: 'button' })
    expect(await page.locator('output').textContent()).toBe('Verified: alex')
  })

  it('says it on the page when the browser refuses', async () => {
    await open('/button')
    // A list of passkeys that the authenticator doesn't have
    const result = await call(page, 'signIn', {
      change: {
        allowCredentials: [
          {
            type: 'public-key',
            id: new Uint8Array(16),
          },
        ],
      },
      hold: true,
    })
    expect(result.error).toBe('NotAllowedError')
    expect(await page.locator('output').getAttribute('data-state')).toBe('error')
  })

  it('works over http on a name of this computer too', async () => {
    const plain = await startLab({ host: 'plain.localhost', secure: false })
    try {
      await page.goto(plain.url('/button'))
      expect((await call(page, 'register', { name: 'alex' })).verdict?.verified).toBe(true)
      expect((await call(page, 'signIn')).verdict?.verified).toBe(true)
    }
    finally {
      await plain.close()
    }
  })

  it('takes another RP ID: the parent of its host', async () => {
    const child = await startLab({ host: 'login.shop.localhost', rpId: 'shop.localhost' })
    try {
      await page.goto(child.url('/button'))
      expect((await call(page, 'register', { name: 'alex' })).verdict?.verified).toBe(true)
      expect((await call(page, 'signIn')).verdict?.verified).toBe(true)
    }
    finally {
      await child.close()
    }
  })
})

describe('changed answers', () => {
  it('accepts each challenge once, and only the answer that was signed', async () => {
    await register('/button', 'sam')
    const held = await call(page, 'signIn', { hold: true })
    const { json } = held
    expect(held.held).toBe(true)
    const wrong = {
      'signature': changed(json, 'signature', flip(-1)),
      'authenticator data': changed(json, 'authenticatorData', flip(-1)),
      'RP ID hash': changed(json, 'authenticatorData', flip(0)),
      'no UP': changed(json, 'authenticatorData', data => Object.assign(data.slice(), { 32: data[32]! & ~1 })),
      'origin': withClientData(json, data => ({ ...data, origin: lab.embedderOrigin })),
      'challenge': withClientData(json, data => ({
        ...data,
        challenge: base(new Uint8Array(32)),
      })),
      'type': withClientData(json, data => ({ ...data, type: 'webauthn.create' })),
      'cross origin': withClientData(json, data => ({ ...data, crossOrigin: true, topOrigin: lab.embedderOrigin })),
      'cross origin without top': withClientData(json, data => ({ ...data, crossOrigin: true })),
      'user handle': {
        ...json,
        response: {
          ...json.response,
          userHandle: base(new Uint8Array(16)),
        },
      },
      'unknown id': {
        ...json,
        id: base(new Uint8Array(16)),
        rawId: base(new Uint8Array(16)),
      },
    }
    for (const [what, answer] of Object.entries(wrong)) {
      const verdict = await lab.send(answer)
      expect(verdict.verified, what).toBe(false)
      expect(verdict.error, what).toBeTruthy()
    }
    expect(await lab.send(json)).toMatchObject({ verified: true, userName: 'sam' })
    expect(await lab.send(json)).toMatchObject({ verified: false, error: 'The challenge was used' })
  })

  it('accepts one sign-in per challenge even when two submissions arrive together', async () => {
    await register()
    const { json } = await call(page, 'signIn', { name: 'alex', hold: true })
    const results = await Promise.all([
      lab.send(json),
      lab.send(json),
    ])
    expect(results.filter(result => result.verified)).toHaveLength(1)
    expect(results.find(result => !result.verified)?.error).toBe('The challenge was used')
  })

  it('refuses a registration with something changed, and the same passkey twice', async () => {
    await open('/button')
    const { json } = await call(page, 'register', { name: 'kim', hold: true })
    const wrong = {
      // Nothing is signed in an attestation `none`: the website checks only what the authenticator data says.
      'RP ID hash': changed(json, 'attestationObject', (data) => {
        const hash = createHash('sha256').update(lab.rpId).digest()
        const at = Buffer.from(data).indexOf(hash)
        expect(at).toBeGreaterThan(0)
        return flip(at)(data)
      }),
      'origin': withClientData(json, data => ({ ...data, origin: 'https://other.localhost' })),
      'type': withClientData(json, data => ({ ...data, type: 'webauthn.get' })),
    }
    for (const [what, answer] of Object.entries(wrong))
      expect((await lab.send(answer)).verified, what).toBe(false)
    expect((await lab.send(json)).verified).toBe(true)
    expect((await lab.send(json)).verified).toBe(false)
    expect(lab.answers.at(-1)?.error).toBe('The challenge was used')
  })

  it('refuses answers to challenges that it never gave', async () => {
    const { json } = await register('/button', 'lee')
    expect(await lab.send(withClientData(json, data => ({
      ...data,
      challenge: base(new Uint8Array(32).fill(9)),
    }))))
      .toMatchObject({ verified: false, error: 'Unknown challenge' })
  })
})

describe('the pages', () => {
  it('strict: refuses UV 0, even when the client ignores what was asked', async () => {
    await register('/strict', 'uv')
    expect((await call(page, 'signIn')).verdict?.verified).toBe(true)
    // An authenticator that can't verify the user: the browser itself refuses `required`.
    await context.close()
    await authenticate({ hasUserVerification: false })
    const { json } = await register('/button', 'nouv')
    await open('/strict')
    expect((await call(page, 'signIn', { name: 'nouv' })).error).toBe('NotAllowedError')
    expect((await call(page, 'register', { name: 'nouv2' })).error).toBe('NotAllowedError')
    // A client that ignores `required`
    const lax = {
      change: {
        userVerification: 'discouraged',
        allowCredentials: [
          {
            type: 'public-key',
            id: bytes(json.id),
          },
        ],
      },
    }
    expect((await call(page, 'signIn', lax)).verdict).toMatchObject({
      verified: false,
      error: expect.stringMatching(/verification/i),
    })
    const laxCreate = {
      name: 'nouv3',
      change: {
        authenticatorSelection: { residentKey: 'required', userVerification: 'discouraged' },
      },
    }
    expect((await call(page, 'register', laxCreate)).verdict).toMatchObject({
      verified: false,
      error: expect.stringMatching(/verification/i),
    })
    expect(lab.answers.at(-1)?.userVerified).toBe(null)
  })

  it('the others take UV 0', async () => {
    await context.close()
    await authenticate({ hasUserVerification: false })
    await register('/exclude', 'nouv-ok')
    expect(lab.answers.at(-1)?.userVerified).toBe(false)
    const result = await call(page, 'signIn')
    expect(result.verdict?.verified).toBe(true)
    expect(lab.answers.at(-1)?.userVerified).toBe(false)
  })

  it('exclude: lists the user\'s passkeys, and the browser refuses another one', async () => {
    await register('/exclude', 'ex')
    expect((await call(page, 'register', { name: 'ex' })).error).toBe('InvalidStateError')
    // Another user has none.
    expect((await call(page, 'register', { name: 'ex2' })).verdict?.verified).toBe(true)
  })

  it('prf: the same input gives the same result, and another one another', async () => {
    const created = await register('/prf', 'prf')
    expect(created.json.clientExtensionResults.prf.enabled).toBe(true)
    const first = await call(page, 'signIn')
    const second = await call(page, 'signIn')
    expect(first.verdict?.verified && second.verdict?.verified).toBe(true)
    const results = [first, second].map(({ json }) => json.clientExtensionResults.prf.results)
    expect(results[0].first).toMatch(/^[\w-]{43}$/)
    expect(results[0]).toEqual(results[1])
    expect(results[0].first).not.toBe(results[0].second)
    expect(lab.answers.at(-1)?.extensions).toMatchObject({
      prf: { results: results[0] },
    })

    await open('/prf?variant=enable')
    const byPasskey = await call(page, 'signIn', { name: 'prf' })
    expect(byPasskey.verdict?.verified).toBe(true)
    expect(byPasskey.json.clientExtensionResults.prf.results.first).toBe(results[0].first)
    expect(PRF_FIRST).toMatch(/^[\w-]+$/)
  })

  it('autofill: asks while the page loads, and the browser answers', async () => {
    await register('/button', 'auto')
    await open('/autofill')
    const result: Result = await page.evaluate(() => globalThis.lab.started)
    expect(result.verdict).toMatchObject({ verified: true, userName: 'auto' })
    expect(lab.answers.at(-1)?.page).toBe('autofill')
  })

  it('abort: the page stops its request with its own reason', async () => {
    await cdp.send('WebAuthn.setAutomaticPresenceSimulation', { authenticatorId: authenticator, enabled: false })
    await open('/abort?type=create&after=300')
    const result: Result = await page.evaluate(() => globalThis.lab.started)
    expect(result, JSON.stringify(result)).toMatchObject({ error: 'Error', isReason: true })
  })

  it('appid: signs in, and says that the old address was not used', async () => {
    await register('/appid', 'app')
    const result = await call(page, 'signIn')
    expect(result.verdict?.verified, JSON.stringify(result)).toBe(true)
    expect(result.json.clientExtensionResults.appid).toBe(false)
  })

  it('bare: no RP ID, and only ES256', async () => {
    const created = await register('/bare', 'bare')
    expect(created.json.response.publicKeyAlgorithm).toBe(-7)
    const result = await call(page, 'signIn')
    expect(result.verdict?.verified, JSON.stringify(result)).toBe(true)
  })

  it.each([
    'shape-webauthn-io',
    'shape-google',
    'shape-github',
    'shape-microsoft',
    'shape-amazon',
  ])('%s: registers and signs in', async (shape) => {
    const name = `${shape}-user`
    await register(`/${shape}`, name)
    // Some sign in from a list of the user's passkeys, others without one.
    const result = await call(page, 'signIn', { name })
    expect(result.verdict).toMatchObject({ verified: true, userName: name })
    expect(lab.answers.at(-1)?.page).toBe(shape)
  })
})

describe('frames', () => {
  const inner = async (): Promise<Frame> => {
    const frame = page.frames().find(frame => frame.url().startsWith(lab.origin) && frame !== page.mainFrame())
    expect(frame).toBeDefined()
    await frame!.waitForFunction(() => globalThis.lab)
    return frame!
  }

  it('of another website, with allow: signs in, with crossOrigin and topOrigin', async () => {
    await register('/button', 'framed')
    await open('', lab.embedderUrl('/frame-allow'))
    const result = await call(await inner(), 'signIn')
    expect(result.verdict).toMatchObject({ verified: true, userName: 'framed' })
    expect(lab.answers.at(-1)).toMatchObject({ crossOrigin: true, topOrigin: lab.embedderOrigin, origin: lab.origin })
  })

  it('in a frame in a frame, both with allow', async () => {
    await register('/button', 'nested')
    await open('', lab.embedderUrl('/frame-nested'))
    expect((await call(await inner(), 'signIn')).verdict?.verified).toBe(true)
    expect(lab.answers.at(-1)).toMatchObject({ crossOrigin: true, topOrigin: lab.embedderOrigin })
  })

  it('of another website, without allow: the browser refuses', async () => {
    await register('/button', 'denied')
    await open('', lab.embedderUrl('/frame-deny'))
    const frame = await inner()
    expect((await call(frame, 'signIn')).error).toBe('NotAllowedError')
    expect((await call(frame, 'register', { name: 'denied2' })).error).toBe('NotAllowedError')
  })

  it('allowing only get: no new passkey there', async () => {
    await register('/button', 'getonly')
    await open('', lab.embedderUrl('/frame-get-only'))
    const frame = await inner()
    expect((await call(frame, 'signIn')).verdict?.verified).toBe(true)
    expect((await call(frame, 'register', { name: 'getonly2' })).error).toBe('NotAllowedError')
  })

  it('of the same website: no crossOrigin', async () => {
    await register('/button', 'same')
    await open('/frame-same')
    expect((await call(await inner(), 'signIn')).verdict?.verified).toBe(true)
    expect(lab.answers.at(-1)).toMatchObject({ crossOrigin: false, topOrigin: null })
  })

  it('sandboxed: without an origin, the browser refuses', async () => {
    await register('/button', 'sandbox')
    await open('/frame-sandbox')
    const frame = page.frames().find(frame => frame !== page.mainFrame())!
    await frame.waitForFunction(() => globalThis.lab)
    const result = await call(frame, 'signIn')
    expect(result.error).toMatch(/^(?:NotAllowedError|SecurityError)$/)
  })
})
