import type { EntryType } from '@y3p/core'
import type { FormAnswer } from './forms'
import type { VaultErrorCode } from './protocol'
import { t } from '@local/locales'

/** Why something could not be done. */
export function errorText(code: VaultErrorCode): string {
  switch (code) {
    case 'PickBackup':
      return t('errors.pickBackup')
    case 'WriteBackup':
      return t('errors.writeBackup')
    case 'ReadBack':
      return t('errors.readBack')
    case 'RecordBackup':
      return t('errors.recordBackup')
    case 'KitRequired':
      return t('errors.kitRequired')
    case 'PasswordRequired':
      return t('errors.passwordRequired')
    case 'Changed':
      return t('errors.changed')
    case 'DiskFull':
      return t('errors.diskFull')
    case 'CannotOpen':
    case 'NoDatabase':
      return t('errors.noDatabase')
    case 'NewerDatabase':
      return t('errors.newerVersion')
    case 'NotSaved':
      return t('errors.notSaved')
    case 'NotKnown':
      return t('errors.notKnown')
    case 'NoDraft':
      return t('errors.noDraft')
    case 'DraftOpen':
      return t('errors.draftOpen')
    case 'TooLarge':
      return t('errors.tooLarge')
    case 'Busy':
      return t('errors.busy')
    case 'NotOpen':
      return t('errors.locked')
    case 'OnlyHere':
      return t('errors.onlyHere')
    case 'ConfirmAccess':
      return t('errors.confirmAccess')
    case 'ReadOnly':
      return t('errors.readOnly')
    case 'NeedsNewerVersion':
      return t('errors.newerVersion')
    default:
      return t('errors.other')
  }
}

/** Between two clicks, another page can have done that. */
export const entryGone = (): string => t('errors.entryGone')

/** Why an entry was not moved. */
export function moveText(code: VaultErrorCode): string {
  switch (code) {
    case 'NotOpen':
      return t('errors.moveLocked')
    case 'TooLarge':
      return t('errors.moveTooLarge')
    case 'ReadOnly':
      return t('errors.moveReadOnly')
    // Also of one in the trash
    case 'NotAllowedForType':
    case 'NotFound':
      return entryGone()
    default:
      return errorText(code)
  }
}

/** Why a vault did not open, with a kit of this kind or with the password. */
export function unlockText(code: VaultErrorCode, kit: 'normal' | 'strict' | 'passkey' | null): string {
  switch (code) {
    case 'WrongCredential':
      if (kit === 'passkey')
        return t('errors.wrongPasskey')
      return kit === 'strict'
        ? t('errors.wrongKitAndPassword')
        : t('errors.wrongKit')
    case 'TypingMistake':
      return t('errors.typingMistake')
    case 'NeedsNewerVersion':
      return kit === 'normal'
        ? t('errors.newerVersion')
        : t(kit === 'strict'
            ? 'errors.newerPasswordStrict'
            : 'errors.newerPassword')
    case 'NotOpen':
      return t('errors.lockedMeanwhile')
    default:
      return errorText(code)
  }
}

/** At the secret of a form, after `wrongSecret`. */
export function secretText(kind: EntryType, why: Extract<FormAnswer, { type: 'wrongSecret' }>['why']): string {
  return why === 'missing'
    ? t('form.enterSecret', { kind })
    : t('errors.notSetupKey')
}

/** While `OpenForm.isKept` is false. */
export const notKept = (): string => t('errors.notKept')
