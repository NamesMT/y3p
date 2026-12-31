import type { Approval, Bytes, Core } from '@y3p/core'
import type { Store } from '../store/save'
import type { Row } from '../store/second'
import type { Saving } from '../vault/operations'
import type { Typed } from '../vault/protocol'
import { rewriteCopies } from '../backup/copies'
import { credentialOf } from '../backup/restore'
import { codeOf, VaultError } from '../vault/protocol'
import { unlock } from '../vault/unlock'

// After another device changed the password or the kit: `spec/merging.md`, section 7. The user may not know the new
// one. So the last file that opens with a known one stays, and unlocks the vault too, until the user has shown the
// new one or set another. The password and the kit each have their own: one can be answered long before the other.

type Slot = 'password' | 'kit'

/**
 * These are answered. Writes the earlier copies again but for those that are still needed. Gives how many could not
 * be written, and are gone.
 */
export async function answerFor({ vault, found, store, changes }: Saving, slots: Slot[]): Promise<number> {
  const left = { ...found.oldAccess }
  slots.forEach(slot => delete left[slot])
  const needed = [left.password, left.kit]
  const { deleted, changes: { copies, ...rest } } = await rewriteCopies(vault, store, found.number, found.file)
  Object.assign(changes, rest, {
    copies: copies.filter(({ id }) => !needed.includes(id)),
  })
  changes.row = {
    ...changes.row,
    oldAccess: left.password || left.kit
      ? left
      : undefined,
  }
  return deleted
}

/**
 * For what would help an attacker at an open vault: the core does it only for the password or the kit. An old one is
 * enough as long as it still unlocks the vault here.
 */
export async function approved<T>({ found, store }: { found: Row, store: Pick<Store, 'copies'> }, typed: Typed, run: (approval: Approval) => T): Promise<T> {
  const credential = credentialOf(typed, found)
  try {
    return run({ credential })
  }
  catch (error) {
    const kept = found.oldAccess?.['kit' in typed
      ? 'kit'
      : 'password']
    if (!kept || !['WrongCredential', 'NeedsNewerVersion'].includes(codeOf(error)))
      throw error
    const old = (await store.copies(found.number)).find(({ id }) => id === kept)?.file
    if (!old)
      throw error
    return run({ credential, old })
  }
}

/** The user knows the new password or has the new kit. Without `typed`: has read that there is no kit any more. */
export async function confirmAccess(saving: Saving, typed: Typed | null): Promise<number> {
  const { core, vault, found, changes } = saving
  if (!found.oldAccess)
    return 0
  if (!typed) {
    if (vault.kit())
      throw new VaultError('KitRequired')
    return await answerFor(saving, ['kit'])
  }
  unlock(core, found, credentialOf(typed, found)).lock()
  if (!('kit' in typed))
    return await answerFor(saving, ['password'])
  changes.row = { kitSaved: vault.kit()?.id ?? null }
  // It opens the vault whatever the password is: a normal kit sets a new one, and a strict one came with it.
  return await answerFor(saving, ['password', 'kit'])
}

/** The vault was unlocked with the password of this `passwordId`, and not with an old one that still works. */
export async function passwordShown(saving: Saving, passwordId: string): Promise<void> {
  const { oldAccess, passwordId: now } = saving.found
  // Another one can have come since.
  if (!oldAccess?.password || now !== passwordId)
    return
  // Copies that would be gone are only for `confirmAccess`, where the user is told.
  if (await answerFor(saving, ['password']))
    throw new VaultError('ConfirmAccess')
}

/** As long as somebody may need them, nobody deletes the earlier copies. */
export function checkAccess({ oldAccess }: Row): void {
  if (oldAccess)
    throw new VaultError('ConfirmAccess')
}

/**
 * The key of the vault. If what is typed does not open the saved file, it can still open the one that is kept for it:
 * then it `isOld`.
 */
export async function keyOf(core: Core, row: Row, typed: Typed, readCopies: () => Promise<{ id: string, file: Bytes | null }[]>): Promise<{ key: Bytes, isOld: boolean }> {
  try {
    const vault = unlock(core, row, credentialOf(typed, row))
    const key = vault.sessionKey()
    vault.lock()
    return { key, isOld: false }
  }
  catch (error) {
    const kept = row.oldAccess?.['kit' in typed
      ? 'kit'
      : 'password']
    // A newer version can have changed the password.
    if (!kept || !['WrongCredential', 'NeedsNewerVersion'].includes(codeOf(error)))
      throw error
    const file = (await readCopies()).find(({ id }) => id === kept)?.file
    if (!file)
      throw error
    try {
      // This device can have taken a new id since.
      const { device } = core.readIds(file)
      const vault = unlock(core, { ...row, file, deviceId: device }, credentialOf(typed, row))
      const key = vault.sessionKey()
      vault.lock()
      return { key, isOld: true }
    }
    catch (second) {
      // These say nothing about what was typed.
      throw ['CoreStopped', 'OutOfMemory'].includes(codeOf(second))
        ? second
        : error
    }
  }
}
