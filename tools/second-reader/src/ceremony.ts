// passkeys.md, sections 2 to 7. One registration, a sign-in and an export.

import type { Fields } from './json.ts'
import { Buffer } from 'node:buffer'
import { createECDH, createHmac, createPrivateKey, createPublicKey, verify } from 'node:crypto'
import { hex, join, unhex, utf8 } from './bytes.ts'
import { encode } from './cbor.ts'
import { sha256 } from './crypto.ts'
import { toJson } from './json.ts'

const base64 = (bytes: Uint8Array): string => Buffer.from(bytes).toString('base64url')

export function ceremony(input: Fields, now: bigint, signature: string): Fields {
  const random = unhex(input.random)
  const credential = random.slice(0, 16)
  const d = random.slice(16, 48)
  const secret = random.slice(48, 80)
  const id = random.slice(80, 96)
  const curve = createECDH('prime256v1')
  curve.setPrivateKey(d)
  const point = curve.getPublicKey()
  const x = point.subarray(1, 33)
  const y = point.subarray(33)
  const key = createPrivateKey({
    format: 'jwk',
    key: {
      kty: 'EC',
      crv: 'P-256',
      x: base64(x),
      y: base64(y),
      d: base64(d),
    },
  })
  const publicKey = createPublicKey(key)
  const common = [
    1n,
    credential,
    input.rp_id,
    unhex(input.user_handle),
  ]
  const info = toJson([
    ...common,
    input.user_name,
    input.display_name,
    now,
  ])

  // Section 1, "Requests from Android": an app has a certificate and no origin.
  const origin = input.certificate === undefined
    ? input.origin
    : `android:apk-key-hash:${base64(unhex(input.certificate))}`

  /** The client data and their hash. A browser on Android gives only the hash. */
  function client(type: string, challenge?: string, hash?: string): [Uint8Array, Uint8Array] {
    if (hash !== undefined) {
      return [
        new Uint8Array(),
        unhex(hash),
      ]
    }
    const data = utf8(JSON.stringify({
      type,
      challenge: base64(unhex(challenge!)),
      origin,
      crossOrigin: typeof input.top_origin === 'string',
      topOrigin: input.top_origin ?? undefined,
    }))
    return [
      data,
      sha256(data),
    ]
  }

  const rp = sha256(utf8(input.rp_id))
  const flags = input.verified || input.open_vault_verifies
    ? 0x0D
    : 0x09
  const registration = join(
    rp,
    Uint8Array.of(flags | 0x40, 0, 0, 0, 0),
    unhex('cf4e3769075a4d16a3fb676737ed010a0010'),
    credential,
    unhex('a5010203262001215820'),
    x,
    unhex('225820'),
    y,
  )
  const attestation = join(
    Uint8Array.of(0xA3),
    encode('fmt'),
    encode('none'),
    encode('attStmt'),
    Uint8Array.of(0xA0),
    encode('authData'),
    encode(registration),
  )
  const assertion = join(rp, Uint8Array.of(flags | (input.backed_up ? 0x10 : 0), 0, 0, 0, 0))
  const [data, hash] = client('webauthn.get', input.sign_in, input.sign_in_hash)
  if (!verify('sha256', join(assertion, hash), publicKey, unhex(signature)))
    throw new Error('Invalid signature')

  const prf = input.prf.map((value: string) => {
    const salt = sha256(join(utf8('WebAuthn PRF\0'), unhex(value)))
    return createHmac('sha256', secret).update(salt).digest('hex')
  })
  return {
    id: hex(id),
    secret: toJson([...common, d, secret, 0n]),
    info,
    create: {
      credential_id: hex(credential),
      client_data: hex(client('webauthn.create', input.create, input.create_hash)[0]),
      authenticator_data: hex(registration),
      attestation_object: hex(attestation),
      public_key: hex(publicKey.export({ format: 'der', type: 'spki' })),
      prf,
    },
    sign_in: {
      credential_id: hex(credential),
      user_handle: input.user_handle,
      client_data: hex(data),
      authenticator_data: hex(assertion),
      signature,
      prf,
    },
    export: {
      info,
      private_key: hex(key.export({ format: 'der', type: 'pkcs8' })),
      prf_secret: hex(secret),
      counts_by_time: false,
    },
  }
}
