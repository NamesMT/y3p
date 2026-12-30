import type { VaultErrorCode } from '../vault/protocol'
import { t } from '@local/locales'
import { vaultName } from '@local/ui'
import { errorText } from '../vault/texts'

/** Why there is no new kit on the screen. `old`: the kit that worked before. */
export function kitText(code: VaultErrorCode, old?: string): string {
  switch (code) {
    case 'NotKnown':
      return old
        ? t('keys.kitLostAfter', { id: old })
        : t('keys.kitLost')
    case 'DiskFull':
      return t('common.noSpace')
    // Only a strict kit needs the password.
    case 'NeedsNewerVersion':
      return t('keys.strictNewer')
    default:
      return errorText(code)
  }
}

/** Why the vault does not know yet that the user has the kit. */
export function confirmText(code: VaultErrorCode): string {
  switch (code) {
    case 'NotKnown':
      return t('keys.kitNotNoted')
    case 'DiskFull':
      return t('common.noSpace')
    default:
      return errorText(code)
  }
}

/** Why the password is the old one, or may be. */
export function passwordText(code: VaultErrorCode): string {
  switch (code) {
    case 'NotKnown':
      return t('keys.passwordUnknown')
    case 'DiskFull':
      return t('common.noSpace')
    default:
      return errorText(code)
  }
}

/** If the page that says it is gone. `lacksMore`: something that only a newer version understands, and that is no entry of the old vault. No names: a vault was locked, and the other one may be next. */
export function copiedText(newVault: number, oldVault: number, entries: number, forms: number, lacksMore: boolean): string {
  const nameOf = (number: number) => vaultName({ number, name: null })
  const to = nameOf(newVault)
  const from = nameOf(oldVault)
  if (lacksMore)
    return t('keys.leftNewer', { to })
  if (entries && forms)
    return t('keys.leftBoth', { to, from, entries, forms })
  if (entries)
    return t('keys.leftEntries', { to, from, entries })
  if (forms)
    return t('keys.leftForms', { to, from, forms })
  return t('keys.copiesInNew', { vault: to })
}

/** Why a new vault was not made. */
export function newVaultText(code: VaultErrorCode, fromBackup = false): string {
  switch (code) {
    case 'DiskFull':
      return t('common.noSpace')
    case 'TooLarge':
      return fromBackup
        ? t('keys.backupTooLarge')
        : t('keys.tooLarge')
    default:
      return errorText(code)
  }
}
