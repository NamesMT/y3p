import type { VaultErrorCode } from '../vault/protocol'
import { t } from '@local/locales'
import { errorText } from '../vault/texts'

/** Why a vault was not renamed, removed, put back or deleted. */
export function vaultText(code: VaultErrorCode): string {
  switch (code) {
    case 'copyNewer':
    case 'copyDifferent':
    case 'olderThanMark':
    case 'missing':
      return t('vaults.somethingWrong')
    case 'NoVault':
      return t('vaults.notHere')
    case 'DiskFull':
      return t('common.noSpace')
    case 'NotKnown':
      return t('vaults.notSure')
    default:
      return errorText(code)
  }
}
