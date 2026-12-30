import type { OpenProblem } from '@local/ui'
import type { VaultErrorCode } from '../../vault/protocol'
import { t } from '@local/locales'
import { errorText } from '../../vault/texts'

/** Why a backup file did not open. `hasKit`: a kit was typed, so the file itself was read before. */
export function openProblem(code: VaultErrorCode, hasKit: boolean): OpenProblem {
  switch (code) {
    case 'TypingMistake':
      return 'mistyped'
    case 'WrongCredential':
    case 'PasswordTooShort': // Shorter than any can be
      return 'wrong'
    case 'NeedsNewerVersion':
      return hasKit
        ? 'newerKit'
        : 'newerFile'
    case 'Damaged':
    case 'UnknownFormat':
    case 'TooLarge':
      return 'damaged'
    default:
      return 'failed'
  }
}

/** The kit in the name that `exportBackup` suggests. Anybody can rename a file. */
export function kitOf(file: string): string | null {
  return /^y3p-\d{4}-\d\d-\d\d-\d{4}-([0-9A-Z]{4})\b/.exec(file)?.[1] ?? null
}

/** Why a backup was not restored. */
export function restoreText(code: VaultErrorCode): string {
  switch (code) {
    case 'Damaged':
      return t('backup.restoreDamaged')
    case 'DiskFull':
      return t('common.noSpace')
    default:
      return errorText(code)
  }
}

/** Why a comparison could not be made. */
export function compareText(code: VaultErrorCode): string {
  switch (code) {
    case 'NotFound':
      return t('compare.gone')
    case 'Damaged':
    case 'UnknownFormat':
    case 'WrongPlace':
      return t('compare.unreadable')
    case 'NeedsNewerVersion':
      return t('compare.needsNewer')
    default:
      return errorText(code)
  }
}

/** After a try to type the master password of an open vault. */
export function triesText({ type, wait }: { type: 'wrong' | 'wait', wait: number }): string {
  const seconds = Math.ceil(wait / 1000)
  if (type === 'wrong') {
    return seconds
      ? t('plainExport.wrongPasswordWait', { seconds })
      : t('plainExport.wrongPassword')
  }
  return seconds
    ? t('plainExport.wait', { seconds })
    : ''
}

/** Why a file without encryption was not saved. */
export function plainText(code: VaultErrorCode): string {
  switch (code) {
    case 'WriteBackup':
      return t('plainExport.notWritten')
    case 'ReadBack':
      return t('plainExport.notChecked')
    default:
      return errorText(code)
  }
}
