import { platform } from './platform'

// Passkeys that unlock a vault: `spec/codes.md`, section 7. The browser asks the user for a fingerprint, their face, the
// PIN of the device or a security key, and gives 32 secret bytes for that. Nobody checks a signature: without these bytes,
// nothing opens.

/** What is saved beside the vault, in hex: neither is secret. */
export interface Passkey {
  id: string
  /** Random. The same one gives the same secret again. */
  salt: string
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

/** The bytes of an answer, if the user was verified and not only there. */
function secretIn(credential: PublicKeyCredential, data: ArrayBuffer): Uint8Array | null {
  const { first } = credential.getClientExtensionResults().prf?.results ?? {}
  // After the hash of the address: bit 2 is "user verified".
  const isVerified = (new Uint8Array(data)[32]! & 4) !== 0
  if (!first)
    return null
  // Never a copy, which nobody would wipe
  const secret = ArrayBuffer.isView(first)
    ? new Uint8Array(first.buffer, first.byteOffset, first.byteLength)
    : new Uint8Array(first)
  if (isVerified && secret.length === 32)
    return secret
  secret.fill(0)
  return null
}

function whyNot(error: unknown): 'none' | 'cannot' {
  return error instanceof DOMException && ['NotSupportedError', 'ConstraintError', 'SecurityError'].includes(error.name)
    ? 'cannot'
    : 'none'
}

/** Only in the handler of a click, before anything is waited for. Who gets the secret wipes it. */
export async function askPasskey({ id, salt }: Passkey, signal: AbortSignal): Promise<PasskeyAnswer<Uint8Array>> {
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
              first: Uint8Array.fromHex(salt),
            },
          },
        },
      },
    }) as PublicKeyCredential
    return secretIn(credential, (credential.response as AuthenticatorAssertionResponse).authenticatorData) ?? 'cannot'
  }
  catch (error) {
    return whyNot(error)
  }
}

/**
 * Makes one, also only in the handler of a click. `user`: in hex, always the same for a vault on this device, so that a new
 * passkey takes the place of the old one. `name`: whoever keeps the passkeys shows it, so it is never that of the vault.
 * `secret` is `null` if it gives that only when it is asked again, and nobody answered then: Safari may want another click.
 */
export async function makePasskey(user: string, name: string, signal: AbortSignal): Promise<PasskeyAnswer<Passkey & { secret: Uint8Array | null }>> {
  const salt = random(32)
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
            eval: { first: salt },
          },
        },
      },
    }) as PublicKeyCredential
    const made = {
      id: new Uint8Array(credential.rawId).toHex(),
      salt: salt.toHex(),
    }
    const secret = secretIn(credential, (credential.response as AuthenticatorAttestationResponse).getAuthenticatorData())
      ?? (credential.getClientExtensionResults().prf?.enabled === false
        ? 'cannot'
        // Some give it only when they are asked for the second time.
        : await askPasskey(made, signal))
    if (secret === 'cannot') {
      dropPasskey(made.id)
      return secret
    }
    return {
      ...made,
      secret: secret === 'none'
        ? null
        : secret,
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
