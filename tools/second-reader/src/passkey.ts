// codes.md, section 7: unlocking with a passkey.

import { join, label } from './bytes.ts'
import { deriveKey, open, seal } from './crypto.ts'
import { check } from './errors.ts'

export function passkeyKey(vaultId: Uint8Array, secret: Uint8Array) {
  const info = join(label('passkey'), vaultId)
  return {
    info,
    key: deriveKey(secret, new Uint8Array(), info),
  }
}

export function sealForPasskey(vaultKey: Uint8Array, vaultId: Uint8Array, secret: Uint8Array, nonce: Uint8Array): Uint8Array {
  const { info, key } = passkeyKey(vaultId, secret)
  return join(nonce, seal(key, nonce, info, vaultKey))
}

export function openWithPasskey(vaultId: Uint8Array, secret: Uint8Array, sealed: Uint8Array): Uint8Array {
  check(sealed.length === 72, 'Damaged')
  const { info, key } = passkeyKey(vaultId, secret)
  const vaultKey = open(key, sealed.slice(0, 24), info, sealed.slice(24))
  check(vaultKey !== undefined, 'WrongCredential')
  return vaultKey
}
