import type { Core, Lock, Vault } from '@y3p/core'
import type { Passkey, PasskeySecrets } from '../passkey'
import type { Row } from '../store/second'
import type { Saving } from '../vault/operations'
import type { Typed } from '../vault/protocol'
import { credentialOf } from '../backup/restore'
import { VaultError } from '../vault/protocol'

// See `edits` in `vault/operations.ts`, `spec/codes.md`, section 7, and `spec/lock.md`, section 2.

/**
 * From then on, whoever has this passkey and what is saved here opens the vault, and its entries with the extra lock. Not with an old password that still works:
 * the passkey would outlive it.
 */
export function addPasskey({ vault, found, changes }: Pick<Saving, 'vault' | 'found' | 'changes'>, typed: Typed, passkey: Passkey, secrets: PasskeySecrets): void {
  const sealed = vault.sealForPasskey({
    credential: credentialOf(typed, found),
  }, secrets.key, secrets.lock)
  changes.row = {
    passkey: {
      ...passkey,
      sealed,
      passwordId: found.passwordId,
    },
  }
}

/** Gives its id, for whoever keeps the passkeys. */
export function removePasskey({ found, changes }: Pick<Saving, 'found' | 'changes'>): string | null {
  changes.row = { passkey: undefined }
  changes.bothCopies = true
  return found.passkey?.id ?? null
}

/** The one that opens the vault now. A new master password ends it, also one from another device. */
export function passkeyOf({ passkey, passwordId }: Row): Row['passkey'] | null {
  return passkey?.passwordId === passwordId
    ? passkey
    : null
}

/** The key of the vault. */
export function keyFrom(core: Core, row: Row, secret: Uint8Array): Uint8Array<ArrayBuffer> {
  const passkey = passkeyOf(row)
  if (!passkey)
    throw new VaultError('WrongCredential')
  return core.openWithPasskey({
    vaultId: row.vaultId,
    secret,
    sealed: passkey.sealed.key,
  })
}

/** The key of the entries with the extra lock, from what the passkey gave for `lockSalt`. */
export function lockFrom(vault: Vault, row: Row, secret: Uint8Array): Lock {
  const passkey = passkeyOf(row)
  if (!passkey)
    throw new VaultError('WrongCredential')
  return vault.openLockWithPasskey(secret, passkey.sealed.lock)
}
