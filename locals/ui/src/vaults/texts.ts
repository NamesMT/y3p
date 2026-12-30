import type { LastBackupView, RemovedVaultView } from '../model'
import { t } from '@local/locales'
import { dateText, momentText, sentences } from '../lib/texts'

/** Why the last backup may not bring a vault back after "Delete for good". `null` if a file and its kit can. */
export function backupDoubt(backup: LastBackupView | null): { title: string, text: string } | null {
  if (!backup) {
    return {
      title: t('vaults.noBackup'),
      text: t('vaults.noBackupAbout'),
    }
  }
  const { kit, doubt } = backup
  if (doubt === 'empty') {
    return {
      title: t('vaults.emptyBackup'),
      text: t('vaults.emptyBackupAbout'),
    }
  }
  if (kit === null) {
    return {
      title: t('vaults.noKit'),
      text: t('vaults.noKitAbout'),
    }
  }
  switch (doubt) {
    case 'kitNotSaved':
      return {
        title: t('vaults.kitNotSaved'),
        text: t('vaults.kitNotSavedAbout', { id: kit }),
      }
    case 'notSure':
      return {
        title: t('vaults.mayBeDamaged'),
        text: t('vaults.mayBeDamagedAbout', { id: kit }),
      }
    default:
      return null
  }
}

/** What is lost for good, with the dates that tell whether a backup has it. */
export function deletingText({ changedAt, lastBackup, oldKept }: RemovedVaultView, now = Date.now()): string {
  return sentences(
    t('vaults.deleteAbout'),
    oldKept && t('vaults.oldKept'),
    changedAt !== null && t('vaults.lastChangeAt', {
      date: momentText(changedAt, now),
    }),
    lastBackup && t('vaults.lastBackupAt', {
      date: dateText(lastBackup.at, now),
    }),
    backupDoubt(lastBackup)?.text ?? t('vaults.onlyBackup', { id: lastBackup!.kit! }),
  )
}

/** Whether somebody typed the name that they see. */
export function isTyped(typed: string, name: string): boolean {
  const plain = (text: string) => text.normalize('NFC').replaceAll(/\s+/g, ' ').trim()
  return plain(typed) === plain(name)
}
