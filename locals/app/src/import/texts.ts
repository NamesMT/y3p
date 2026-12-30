import type { VaultErrorCode } from '../vault/protocol'
import { t } from '@local/locales'
import { errorText } from '../vault/texts'

/** Why `Review.add` saved nothing. */
export function addErrorText(code: VaultErrorCode): string {
  switch (code) {
    case 'TooLarge':
      return t('import.tooMuch')
    case 'NotKnown':
      return t('import.interrupted')
    default:
      return errorText(code)
  }
}
