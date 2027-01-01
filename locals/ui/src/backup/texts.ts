import type { EntryType } from '@y3p/core'
import type { BackupView } from '../model'
import { t } from '@local/locales'
import { dateText, listText } from '../lib/texts'

/** The state of the backup of a vault, the same everywhere. */
export function backupText(backup: BackupView, now = Date.now()): string {
  switch (backup.state) {
    case 'none':
      return t('backup.none')
    case 'behind': {
      // Small changes count only when there are many, and say little beside a missing entry.
      const { entries, others } = backup
      return entries
        ? t('backup.entriesBehind', { number: entries })
        : t('backup.changesBehind', { number: others })
    }
    case 'unknown':
      return t('backup.unknown')
    case 'fine':
      return t('backup.last', {
        date: dateText(backup.exportedAt, now),
      })
    case 'synced':
      return t('backup.synced')
  }
}

/** "11 codes, 3 passwords and 2 tokens". `null` if there are no entries: that needs a sentence of its own. */
export function contents({ code, password, token }: Record<EntryType, number>): string | null {
  const parts = [
    code && t('backup.codes', { number: code }),
    password && t('backup.passwords', { number: password }),
    token && t('backup.tokens', { number: token }),
  ].filter(part => part !== 0)
  return parts.length
    ? listText(parts)
    : null
}

/**
 * Why a backup did not open.
 * - `mistyped`: the code is wrong in itself.
 * - `newerKit`, `newerFile`: made by a later version of y3p.
 * - `wrong`: what was typed is right in itself, but does not open this file.
 * - `damaged`: it is no backup, or not a whole one.
 * - `failed`: anything else.
 */
export type OpenProblem = 'mistyped' | 'newerKit' | 'wrong' | 'damaged' | 'newerFile' | 'failed'

/** Another code or password does not help. */
export function unreadable(problem: OpenProblem): boolean {
  return problem === 'damaged' || problem === 'newerFile'
}

export function problemText(problem: OpenProblem, way: 'kit' | 'strict'): string {
  switch (problem) {
    case 'mistyped':
      return t('errors.typingMistake')
    case 'newerKit':
    case 'damaged':
    case 'newerFile':
    case 'failed':
      return t(`backup.${problem}`)
    case 'wrong':
      return t('backup.wrong', { way })
  }
}

/**
 * As `spec/export.md` says. `json`: everything. `csv`: only the passwords, for password managers. `links`: only the
 * codes, as `otpauth://` links.
 */
export type PlainFormat = 'json' | 'csv' | 'links'

/** What an export without encryption has. */
export interface PlainParts {
  /** Without the trash */
  entries: number
  trash: number
  /** Entries that give a link. Not those in `unreadable` */
  codes: number
  /** Entries that give a row with a password. Not those in `unreadable` */
  passwords: number
  /** Passkeys left out of the chosen format, excluding the trash. */
  omittedPasskeys: number
  /** Entries whose recovery codes the chosen format lacks, excluding the trash. */
  omittedRecoveryCodes: number
  /** Names of entries whose passkeys cannot be written to JSON. */
  unreadablePasskeys: string[]
  /** How many of the entries in the file of the chosen format have the extra lock */
  locked: number
  /**
   * The names of those with a secret that does not open, only for the chosen format: `json` lacks these secrets, and
   * `csv` and `links` the whole entry. An entry that the format leaves out anyway is not here.
   */
  unreadable: string[]
  /** The names of entries of which it lacks something that only a later version understands */
  leftOut: string[]
  /** It also lacks something outside of the entries, and nobody knows what. */
  hasUnknown: boolean
}
