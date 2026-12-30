import type { EntryView } from '@local/ui'
import type { Bytes, Core, Vault } from '@y3p/core'
import type { Source } from '../vault/entries'
import { entriesOf } from '../vault/entries'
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
  /** Not copied, because only a later version understands them. */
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
 * `null` for a backup that was opened with its kit alone, which doesn't give the secret key.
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
  const { entries, refused, conflicts } = source.copyTo(vault, null, withTrash, true)
  const views = new Map(entriesOf(source, source.list(), true).map(entry => [entry.id, entry]))
  const viewsOf = (ids: Bytes[]) => ids.map(id => views.get(id.toHex())!)
  return {
    vault,
    copied: entries.length,
    refused: viewsOf(refused),
    conflicts: viewsOf(conflicts),
    hasUnknown: source.hasUnknownOutsideEntries(),
  }
}
