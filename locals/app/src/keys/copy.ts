import type { EntryView } from '@local/ui'
import type { Bytes, Core, Vault } from '@y3p/core'
import type { Source } from '../vault/entries'
import { entriesOf, isKnown } from '../vault/entries'
import { lockOf } from '../vault/locks'
import { codeOf, VaultError } from '../vault/protocol'
import { CLOCK } from '../vault/unlock'

/** An open vault, or a backup of it */
export interface CopySource { number: number, key: Uint8Array, file?: Blob }

export interface CopyOptions {
  name: string
  device: string
  password: Uint8Array
  withTrash: boolean
}

/** What came into the new vault. Of the entries, only names and the like: no secrets. */
export interface CopiedEntries {
  copied: number
  /** Not copied: only a later version understands them, or, with `canEdit`, a secret with the extra lock does not open. */
  refused: EntryView[]
  /** Copied, with only the newest value in use. */
  conflicts: EntryView[]
  /** The source also has something outside of its entries that only a later version understands. */
  hasUnknown: boolean
}

interface OldKeys { file: Uint8Array, secretKey: Uint8Array }

/** The file with all keys that a password needs: then only the password decides. */
function opensWith(core: Core, { file, secretKey }: OldKeys, password: Uint8Array): boolean {
  try {
    core.openBackup({
      file,
      credential: { type: 'password', password, secretKey },
    }).wipe()
    return true
  }
  catch (error) {
    // A newer version changed the old one: nobody can tell, and the user must still get to new keys.
    if (['WrongCredential', 'PasswordTooShort', 'NeedsNewerVersion'].includes(codeOf(error)))
      return false
    throw error
  }
}

/**
 * A vault with new keys and all entries of `source`. Not saved yet. `old`: what the new password may not open.
 * `null` for a backup that was opened with its kit alone, which doesn't give the secret key. `Locked` if something in
 * `source` has the extra lock, and nobody has given the key for all of it.
 */
export function copyVault(core: Core, old: OldKeys | null, source: Source, { name, device, password, withTrash }: CopyOptions): CopiedEntries & { vault: Vault } {
  if (old && opensWith(core, old, password))
    throw new VaultError('OldPassword')
  const { vault } = core.createVault({
    password,
    setting: 'standard',
    vaultName: name,
    deviceName: device,
    kit: null,
    clock: CLOCK,
  })
  const here = lockOf(source)
  const there = here && vault.openLock({
    credential: {
      type: 'password',
      password,
      secretKey: vault.secretKey(),
    },
  })
  let made
  try {
    made = source.copyTo(vault, null, withTrash, true, { here, there })
  }
  catch (error) {
    vault.lock()
    throw error
  }
  finally {
    there?.wipe()
  }
  const { entries, refused, conflicts } = made
  const list = source.list()
  const isNewer = 'needsNewerVersion' in source
    ? source.needsNewerVersion()
    : source.isReadOnly()
  const views = new Map(entriesOf(source, list, true).map((entry, at) => [
    entry.id,
    // So the page can say why it was refused.
    { ...entry, canEdit: !isNewer && isKnown(list[at]!) },
  ]))
  const viewsOf = (ids: Bytes[]) => ids.map(id => views.get(id.toHex())!)
  return {
    vault,
    copied: entries.length,
    refused: viewsOf(refused),
    conflicts: viewsOf(conflicts),
    hasUnknown: source.hasUnknownOutsideEntries(),
  }
}
