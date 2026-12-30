// codes.md, section 5: local secrets.

import { join, label, utf8 } from './bytes.ts'
import { deriveKey, open, seal } from './crypto.ts'
import { check } from './errors.ts'

export type LocalPurpose = 'storage' | 'draft'

export function localSecretKey(vaultKey: Uint8Array, vaultId: Uint8Array, deviceId: Uint8Array, purpose: LocalPurpose) {
  const info = join(label('local'), vaultId, deviceId, utf8(purpose))
  return {
    info,
    key: deriveKey(vaultKey, new Uint8Array(), info),
  }
}

export function sealLocalSecret(vaultKey: Uint8Array, vaultId: Uint8Array, deviceId: Uint8Array, purpose: LocalPurpose, nonce: Uint8Array, plain: Uint8Array): Uint8Array {
  const { info, key } = localSecretKey(vaultKey, vaultId, deviceId, purpose)
  return join(nonce, seal(key, nonce, info, plain))
}

export function openLocalSecret(vaultKey: Uint8Array, vaultId: Uint8Array, deviceId: Uint8Array, purpose: LocalPurpose, secret: Uint8Array): Uint8Array {
  check(secret.length >= 40, 'Damaged')
  const { info, key } = localSecretKey(vaultKey, vaultId, deviceId, purpose)
  const plain = open(key, secret.slice(0, 24), info, secret.slice(24))
  check(plain !== undefined, 'Damaged')
  return plain
}
