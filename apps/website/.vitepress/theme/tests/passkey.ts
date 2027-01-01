import type { Bytes } from './values'
import { fromBase64, toBase64 } from './values'

// A website with passkeys, without its server: this page asks, and also checks the answers as a server would.

/** What a website keeps of a passkey. None of it is secret. */
export interface Known {
  id: string
  key: string
  algorithm: number
  isOfY3p: boolean
}
export interface SignedIn {
  isVerified: boolean
}

/** Says “y3p” in every passkey that it makes: `spec/passkeys.md` */
const Y3P = 'cf4e3769075a4d16a3fb676737ed010a'
const ES256 = -7
const RS256 = -257
/** In milliseconds: enough to unlock a vault first */
const TIMEOUT = 300_000

const random = (length: number): Bytes => crypto.getRandomValues(new Uint8Array(length))

/** Older browsers have passkeys without what this page needs to check them. */
export function canUsePasskeys(): boolean {
  return 'PublicKeyCredential' in globalThis
    && ['getAuthenticatorData', 'getPublicKey', 'getPublicKeyAlgorithm'].every(name => name in AuthenticatorAttestationResponse.prototype)
}

/** Throws whatever is not as the page asked for it. */
function must(is: boolean, what: string): void {
  if (!is)
    throw new Error(`Wrong ${what}`)
}

/** Checks what stands in every answer, and gives its flags. */
async function check(response: AuthenticatorResponse, data: Bytes, type: string, challenge: Bytes): Promise<number> {
  const client = JSON.parse(new TextDecoder().decode(response.clientDataJSON))
  must(client.type === type, 'type')
  must(client.origin === location.origin, 'origin')
  must(client.challenge === toBase64(challenge.buffer).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, ''), 'challenge')
  const site = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(location.hostname))
  must(toBase64(site) === toBase64(data.slice(0, 32).buffer), 'website')
  const flags = data[32]!
  must((flags & 1) === 1, 'presence')
  return flags
}

export async function create(signal: AbortSignal): Promise<Known> {
  const challenge = random(32)
  const credential = await navigator.credentials.create({
    signal,
    publicKey: {
      challenge,
      timeout: TIMEOUT,
      rp: { id: location.hostname, name: 'y3p tests' },
      user: {
        id: random(16),
        name: 'alex',
        displayName: 'alex',
      },
      pubKeyCredParams: [
        { type: 'public-key', alg: ES256 },
        { type: 'public-key', alg: RS256 },
      ],
      authenticatorSelection: { residentKey: 'required', userVerification: 'preferred' },
    },
  }) as PublicKeyCredential
  const response = credential.response as AuthenticatorAttestationResponse
  const data = new Uint8Array(response.getAuthenticatorData())
  await check(response, data, 'webauthn.create', challenge)
  const key = response.getPublicKey()
  must(!!key, 'key')
  return {
    id: toBase64(credential.rawId),
    key: toBase64(key!),
    algorithm: response.getPublicKeyAlgorithm(),
    isOfY3p: Array.from(data.slice(37, 53), byte => byte.toString(16).padStart(2, '0')).join('') === Y3P,
  }
}

export async function signIn(known: Known, signal: AbortSignal): Promise<SignedIn> {
  const challenge = random(32)
  const credential = await navigator.credentials.get({
    signal,
    publicKey: {
      challenge,
      timeout: TIMEOUT,
      rpId: location.hostname,
      allowCredentials: [
        {
          type: 'public-key',
          id: fromBase64(known.id),
        },
      ],
      userVerification: 'preferred',
    },
  }) as PublicKeyCredential
  const response = credential.response as AuthenticatorAssertionResponse
  const data = new Uint8Array(response.authenticatorData)
  const flags = await check(response, data, 'webauthn.get', challenge)
  const signed = new Uint8Array([
    ...data,
    ...new Uint8Array(await crypto.subtle.digest('SHA-256', response.clientDataJSON)),
  ])
  must(await isSigned(known, new Uint8Array(response.signature), signed), 'signature')
  return { isVerified: (flags & 4) !== 0 }
}

async function isSigned({ key, algorithm }: Known, signature: Bytes, signed: Bytes): Promise<boolean> {
  const isCurve = algorithm === ES256
  const kind = isCurve
    ? { name: 'ECDSA', namedCurve: 'P-256', hash: 'SHA-256' }
    : { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' }
  const publicKey = await crypto.subtle.importKey('spki', fromBase64(key), kind, false, ['verify'])
  return await crypto.subtle.verify(kind, publicKey, isCurve
    ? sideBySide(signature)
    : signature, signed)
}

/** WebCrypto wants the two numbers of a signature side by side, each with 32 bytes, and passkeys give them in DER. */
function sideBySide(der: Bytes): Bytes {
  const both = new Uint8Array(64)
  let at = 2
  for (const end of [32, 64]) {
    const length = der[at + 1]!
    const number = der.slice(at + 2, at + 2 + length).slice(-32)
    both.set(number, end - number.length)
    at += 2 + length
  }
  return both
}
