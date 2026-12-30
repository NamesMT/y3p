// format.md, section 2: algorithms and keys.

import { xchacha20poly1305 } from '@noble/ciphers/chacha.js'
import { argon2id } from '@noble/hashes/argon2.js'
import * as hkdf from '@noble/hashes/hkdf.js'
import { sha256 } from '@noble/hashes/sha2.js'
import { join, label } from './bytes.ts'

export { sha256 }

export const extract = (salt: Uint8Array, ikm: Uint8Array): Uint8Array => hkdf.extract(sha256, ikm, salt)

export const expand = (root: Uint8Array, info: Uint8Array): Uint8Array => hkdf.expand(sha256, root, info, 32)

export function deriveKey(ikm: Uint8Array, salt: Uint8Array, info: Uint8Array): Uint8Array {
  return expand(extract(salt, ikm), info)
}

/** The secret key that belongs to a vault key. */
export function secretKeyOf(vaultKey: Uint8Array, vaultId: Uint8Array): Uint8Array {
  return deriveKey(vaultKey, new Uint8Array(), join(label('secret'), vaultId)).slice(0, 16)
}

export function seal(key: Uint8Array, nonce: Uint8Array, aad: Uint8Array, plain: Uint8Array): Uint8Array {
  return xchacha20poly1305(key, nonce, aad).encrypt(plain)
}

/** The plain bytes, or `undefined` if anything was changed. */
export function open(key: Uint8Array, nonce: Uint8Array, aad: Uint8Array, sealed: Uint8Array): Uint8Array | undefined {
  try {
    return xchacha20poly1305(key, nonce, aad).decrypt(sealed)
  }
  catch {
    return undefined
  }
}

/** Argon2id with one of the two settings. The caller has refused any other. */
export function hashPassword(password: Uint8Array, salt: Uint8Array, setting: number): Uint8Array {
  const options = setting === 1
    ? { m: 65_536, t: 3 }
    : { m: 32_768, t: 6 }
  return argon2id(password, salt, {
    ...options,
    p: 1,
    dkLen: 32,
    version: 0x13,
  })
}
