import type { Browser, Page } from '@local/browser-tests'
import { setTimeout as sleep } from 'node:timers/promises'
import { expect } from 'vitest'
import { press, shows } from './daily-help'

// A small website with passkeys. It checks every answer as a real one has to, with the WebCrypto of the browser.

/** What the website found out about an answer */
export interface Checked {
  id: string
  isVerified: boolean
  /** Of `prf`, in base64 */
  secret: string | null
  handle: string | null
  crossOrigin: boolean
}

declare global {
  // eslint-disable-next-line vars-on-top
  var outcomes: (Checked | { error: string } | null)[]
  // eslint-disable-next-line vars-on-top
  var known: Record<string, string>
}

const SCRIPT = `
  globalThis.outcomes = []
  globalThis.known = JSON.parse(localStorage.known ?? '{}')
  const base64 = bytes => new Uint8Array(bytes).toBase64()
  const fromUrl = text => Uint8Array.fromBase64(text, { alphabet: 'base64url' })
  const same = (a, b) => base64(a) === base64(b)
  function must(is, what) {
    if (!is)
      throw new Error('Wrong: ' + what)
  }
  /** WebCrypto takes the two numbers of a signature side by side, and not in DER. */
  function plain(der) {
    must(der[0] === 0x30 && der[1] === der.length - 2, 'signature')
    const numbers = []
    for (let at = 2; at < der.length; at += 2 + der[at + 1]) {
      must(der[at] === 2, 'number')
      const number = der.slice(at + 2, at + 2 + der[at + 1])
      const whole = new Uint8Array(32)
      const short = number.length > 32 ? number.slice(-32) : number
      whole.set(short, 32 - short.length)
      numbers.push(...whole)
    }
    return new Uint8Array(numbers)
  }
  async function check(type, credential, options, rpId) {
    const { response } = credential
    const client = JSON.parse(new TextDecoder().decode(response.clientDataJSON))
    must(client.type === 'webauthn.' + type, 'type')
    must(same(fromUrl(client.challenge), options.challenge), 'challenge')
    must(client.origin === location.origin, 'origin')
    must(same(fromUrl(credential.id), credential.rawId), 'id')
    const data = new Uint8Array(type === 'create' ? response.getAuthenticatorData() : response.authenticatorData)
    must(same(data.slice(0, 32), await crypto.subtle.digest('SHA-256', new TextEncoder().encode(rpId))), 'rpId')
    must(data[32] & 1, 'user present')
    const isVerified = !!(data[32] & 4)
    must(isVerified || options.userVerification !== 'required', 'verification')
    if (type === 'create') {
      must(response.getPublicKeyAlgorithm() === -7, 'algorithm')
      known[credential.id] = base64(response.getPublicKey())
      localStorage.known = JSON.stringify(known)
    }
    else {
      const key = await crypto.subtle.importKey('spki', Uint8Array.fromBase64(known[credential.id]), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify'])
      const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', response.clientDataJSON))
      must(await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, key, plain(new Uint8Array(response.signature)), new Uint8Array([...data, ...hash])), 'signature')
    }
    const first = credential.getClientExtensionResults().prf?.results?.first
    return {
      id: credential.id,
      isVerified,
      secret: first ? base64(first) : null,
      handle: response.userHandle ? new TextDecoder().decode(response.userHandle) : null,
      crossOrigin: client.crossOrigin,
    }
  }
  globalThis.start = (type, { user = 'alex', ids = [], rpId = location.hostname, verification, prf, mediation }) => {
    const list = ids.map(id => ({ type: 'public-key', id: fromUrl(id) }))
    const options = {
      challenge: crypto.getRandomValues(new Uint8Array(32)),
      extensions: prf ? { prf: { eval: { first: new TextEncoder().encode(prf) } } } : {},
      ...type === 'get'
        ? { rpId, allowCredentials: list, userVerification: verification }
        : {
            rp: { id: rpId, name: 'Shop' },
            user: { id: new TextEncoder().encode('id of ' + user), name: user, displayName: user },
            pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
            excludeCredentials: list,
            authenticatorSelection: { residentKey: 'required', userVerification: verification },
          },
    }
    const number = outcomes.push(null) - 1
    navigator.credentials[type]({ publicKey: options, mediation })
      .then(credential => credential === 'browser' ? { error: 'browser' } : check(type, credential, { ...options, userVerification: verification }, rpId))
      .catch(error => ({ error: error.name === 'Error' ? error.message : error.name }))
      .then(outcome => outcomes[number] = outcome)
    return number
  }`
/** In place of the browser, which would show a window of its own */
const BROWSER = `
  for (const type of ['get', 'create']) {
    CredentialsContainer.prototype[type] = options => options.mediation === 'conditional'
      ? new Promise(() => {})
      : Promise.resolve('browser')
  }`

export const RELOAD = `<!doctype html><title>Shop</title><input autocomplete="username webauthn"><script>${SCRIPT}</script>`
export const HTML = RELOAD.replace('<script>', `<script>${BROWSER}</script><script>`)

export interface Asked {
  user?: string
  /** Those that the website knows: only these can sign in, or none of them may be there. */
  ids?: string[]
  rpId?: string
  verification?: 'required' | 'preferred' | 'discouraged'
  prf?: string
  mediation?: 'conditional'
}

/** With a click of the user in the page. Gives the number of its outcome. */
export async function ask(page: Page, type: 'get' | 'create', asked: Asked = {}): Promise<number> {
  const { result, exceptionDetails } = await page.send('Runtime.evaluate', {
    expression: `start(${JSON.stringify(type)}, ${JSON.stringify(asked)})`,
    userGesture: true,
    returnByValue: true,
  })
  expect(exceptionDetails).toBeUndefined()
  return result.value
}
/** What the website has in the end */
export async function outcome(page: Page, number: number): Promise<Checked | { error: string }> {
  await expect.poll(() => page.eval(number => outcomes[number], number), { timeout: 15_000 }).toBeTruthy()
  return (await page.eval(number => outcomes[number], number))!
}

export const passkeyWindow = (browser: Browser): Promise<Page> => browser.opened('passkey.html')

/** Longer than a new window, or one that comes to the front again, takes no clicks. */
export const calm = () => sleep(600)
/** A button of the window, by somebody who has read it */
export async function choose(page: Page, name: string): Promise<void> {
  // The guard starts when the controls mount, which can be well after the window opens.
  await shows(page, name, 'body')
  await calm()
  await press(page, name)
}

/** Of the browser: a passkey that y3p has nothing to do with */
export async function withReader(page: Page): Promise<void> {
  await page.send('WebAuthn.enable')
  await page.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      ctap2Version: 'ctap2_1',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  })
}
