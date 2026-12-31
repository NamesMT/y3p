// codes.md, section 7, and lock.md, section 2: the two keys for a passkey.

import { equal, join, label } from './bytes.ts'
import { deriveKey, open, seal } from './crypto.ts'
import { check } from './errors.ts'

type Purpose = 'passkey' | 'passkey/lock'

export function passkeyKey(purpose: Purpose, vaultId: Uint8Array, secret: Uint8Array) {
  const info = join(label(purpose), vaultId)
  return {
    info,
    key: deriveKey(secret, new Uint8Array(), info),
  }
}

export function sealForPasskey(purpose: Purpose, plain: Uint8Array, vaultId: Uint8Array, secret: Uint8Array, nonce: Uint8Array): Uint8Array {
  const { info, key } = passkeyKey(purpose, vaultId, secret)
  return join(nonce, seal(key, nonce, info, plain))
}

interface PasskeyInput {
  plain: Uint8Array
  secret: Uint8Array
  nonce: Uint8Array
}

export function sealPasskeyPair(vaultId: Uint8Array, vault: PasskeyInput, lock: PasskeyInput) {
  check(!equal(vault.secret, lock.secret), 'InvalidValue')
  return {
    sealedKey: sealForPasskey('passkey', vault.plain, vaultId, vault.secret, vault.nonce),
    sealedLockKey: sealForPasskey('passkey/lock', lock.plain, vaultId, lock.secret, lock.nonce),
  }
}

export function openWithPasskey(purpose: Purpose, vaultId: Uint8Array, secret: Uint8Array, sealed: Uint8Array): Uint8Array {
  check(sealed.length === 72, 'Damaged')
  const { info, key } = passkeyKey(purpose, vaultId, secret)
  const plain = open(key, sealed.slice(0, 24), info, sealed.slice(24))
  check(plain !== undefined, 'WrongCredential')
  return plain
}
