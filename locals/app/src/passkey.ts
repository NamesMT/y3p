import { platform } from './platform'

// Passkeys that unlock a vault: `spec/codes.md`, section 7. The browser asks the user for a fingerprint, their face, the
// PIN of the device or a security key, and gives 32 secret bytes for that. Nobody checks a signature: without these bytes,
// nothing opens. For a second salt it gives others, which open the entries with the extra lock: unlocking never asks for them.

/** What is saved beside the vault, in hex: neither is secret. */
export interface Passkey {
  id: string
  /** Random. The same one gives the same secret again. */
  salt: string
  /** The same for the entries with the extra lock */
  lockSalt: string
}

/** What it gave. Who gets these wipes them. */
export interface PasskeySecrets {
  /** For `salt` */
  key: Uint8Array
  /** For `lockSalt` */
  lock: Uint8Array
}

/** `none`: nobody answered, or the user gave up: a browser never says which. `cannot`: that one has no secret to give. */
export type PasskeyAnswer<T> = T | 'none' | 'cannot'

/** The user has to answer within this time. */
const LIMIT = 120_000

/** Whether this browser can ask. Not whether the user has something that answers: that only shows then. */
export const hasPasskeys = (): boolean => platform.canUsePasskeys && typeof PublicKeyCredential === 'function'

function random(length: number): Uint8Array<ArrayBuffer> {
  return crypto.getRandomValues(new Uint8Array(length))
}

/** The bytes of an answer for so many salts, if the user was verified and not only there. */
function secretsIn(credential: PublicKeyCredential, data: ArrayBuffer, count: 1 | 2): Uint8Array[] | null {
  const { first, second } = credential.getClientExtensionResults().prf?.results ?? {}
  // After the hash of the address: bit 2 is "user verified".
  const isVerified = (new Uint8Array(data)[32]! & 4) !== 0
  // Never a copy, which nobody would wipe
  const secrets = [first, second].filter(given => given !== undefined).map(given => ArrayBuffer.isView(given)
    ? new Uint8Array(given.buffer, given.byteOffset, given.byteLength)
    : new Uint8Array(given))
  if (isVerified && secrets.length === count && secrets.every(({ length }) => length === 32))
    return secrets
  secrets.forEach(secret => secret.fill(0))
  return null
}

/** `null` if one is missing. */
function bothOf(secrets: Uint8Array[] | null): PasskeySecrets | null {
  return secrets && { key: secrets[0]!, lock: secrets[1]! }
}

function whyNot(error: unknown): 'none' | 'cannot' {
  return error instanceof DOMException && ['NotSupportedError', 'ConstraintError', 'SecurityError'].includes(error.name)
    ? 'cannot'
    : 'none'
}

async function ask(id: string, [first, second]: [string, string?], signal: AbortSignal): Promise<PasskeyAnswer<Uint8Array[]>> {
  try {
    const credential = await navigator.credentials.get({
      signal,
      publicKey: {
        challenge: random(32),
        timeout: LIMIT,
        userVerification: 'required',
        allowCredentials: [
          {
            type: 'public-key',
            id: Uint8Array.fromHex(id),
          },
        ],
        extensions: {
          prf: {
            eval: {
              first: Uint8Array.fromHex(first),
              ...second !== undefined && {
                second: Uint8Array.fromHex(second),
              },
            },
          },
        },
      },
    }) as PublicKeyCredential
    const { authenticatorData } = credential.response as AuthenticatorAssertionResponse
    return secretsIn(credential, authenticatorData, second === undefined
      ? 1
      : 2) ?? 'cannot'
  }
  catch (error) {
    return whyNot(error)
  }
}

/**
 * For unlocking the vault, or with `lock` for an action on entries with the extra lock. Only in the handler of a click,
 * before anything is waited for. Who gets the secret wipes it.
 */
export async function askPasskey({ id, salt, lockSalt }: Passkey, signal: AbortSignal, what: 'key' | 'lock' = 'key'): Promise<PasskeyAnswer<Uint8Array>> {
  const answer = await ask(id, [
    what === 'key'
      ? salt
      : lockSalt,
  ], signal)
  return typeof answer === 'string'
    ? answer
    : answer[0]!
}

/** The same for adding one that did not give both when it was made. */
export async function askForBoth({ id, salt, lockSalt }: Passkey, signal: AbortSignal): Promise<PasskeyAnswer<PasskeySecrets>> {
  const answer = await ask(id, [salt, lockSalt], signal)
  return typeof answer === 'string'
    ? answer
    : bothOf(answer)!
}

/**
 * Makes one, also only in the handler of a click. `user`: in hex, always the same for a vault on this device, so that a new
 * passkey takes the place of the old one. `name`: whoever keeps the passkeys shows it, so it is never that of the vault.
 * `secrets` is `null` if it gives them only when it is asked again, and nobody answered then: Safari may want another click.
 */
export async function makePasskey(user: string, name: string, signal: AbortSignal): Promise<PasskeyAnswer<Passkey & { secrets: PasskeySecrets | null }>> {
  const [salt, lockSalt] = [
    random(32),
    random(32),
  ]
  try {
    const credential = await navigator.credentials.create({
      signal,
      publicKey: {
        rp: { name: 'y3p' },
        user: {
          id: Uint8Array.fromHex(user),
          name,
          displayName: name,
        },
        challenge: random(32),
        timeout: LIMIT,
        pubKeyCredParams: [-7, -8, -257].map(alg => ({ type: 'public-key', alg })),
        authenticatorSelection: {
          userVerification: 'required',
          // On Android, only these have a secret.
          residentKey: 'preferred',
        },
        extensions: {
          prf: {
            eval: { first: salt, second: lockSalt },
          },
        },
      },
    }) as PublicKeyCredential
    const made = {
      id: new Uint8Array(credential.rawId).toHex(),
      salt: salt.toHex(),
      lockSalt: lockSalt.toHex(),
    }
    const secrets = bothOf(secretsIn(credential, (credential.response as AuthenticatorAttestationResponse).getAuthenticatorData(), 2))
      ?? (credential.getClientExtensionResults().prf?.enabled === false
        ? 'cannot'
        // Some give it only when they are asked for the second time.
        : await askForBoth(made, signal))
    if (secrets === 'cannot') {
      dropPasskey(made.id)
      return secrets
    }
    return {
      ...made,
      secrets: secrets === 'none'
        ? null
        : secrets,
    }
  }
  catch (error) {
    return whyNot(error)
  }
}

/** Tells whoever keeps the passkeys that this one is of no use any more. Not all of them listen, and Chrome does nothing for an extension. */
export function dropPasskey(id: string): void {
  void PublicKeyCredential.signalUnknownCredential?.({
    rpId: location.hostname,
    credentialId: Uint8Array.fromHex(id).toBase64({ alphabet: 'base64url', omitPadding: true }),
  }).catch(() => {})
}
