import type { DifferenceView, DifferentFieldView, EntryView, StoreProblemView } from '../model'
import { t } from '@local/locales'
import { entryName } from '../entry/texts'
import { dateText, listText } from '../lib/texts'
import { kindName, valueText, websiteWithMatch } from '../vault/texts'

/**
 * What the vault is compared with: a backup, an earlier copy on this device, a vault in "Removed vaults", the
 * old vault of a removed device, or what was not taken after a damage.
 */
export type CopyKind = 'backup' | 'earlier' | 'removed' | 'device' | 'other'

/** For a line with other facts. `at`: when it was saved, if that is known */
export function copyName(kind: CopyKind, at: number | null = null): string {
  return at === null
    ? t('compare.copy', { kind })
    : t('compare.copyFrom', {
        kind,
        date: dateText(at),
      })
}

/**
 * Why nothing was brought back.
 * - `tooLarge`: too many versions of one secret, or too much for one vault.
 * - `changed`: the vault was changed since it was compared. The app compares again first.
 * - `diskFull`, `failed`: it was not saved.
 */
export type CompareProblem = 'tooLarge' | 'changed' | 'diskFull' | 'failed'

/** `crowded` are the names of entries with many chosen versions of one secret. */
export function compareProblemText(problem: CompareProblem, vault: string, crowded: string[]): string {
  switch (problem) {
    case 'tooLarge':
      return crowded.length
        ? t('compare.crowded', {
            names: listText(crowded),
          })
        : t('compare.tooLarge', { vault })
    case 'changed':
      return t('compare.changed', { vault })
    case 'diskFull':
      return t('compare.noSpace')
    case 'failed':
      return t('common.somethingWrong')
  }
}

/** What the user calls it. Several values of one field have a number each. */
export function fieldTitle({ field, number }: Pick<DifferentFieldView, 'field' | 'number'>): string {
  const names = {
    name: t('field.name'),
    account: t('field.account'),
    icon: t('field.icon'),
    hue: t('field.colour'),
    expiresOn: t('field.expiryDate'),
    website: t('form.website'),
    notes: t('field.notes'),
    otp: t('field.otp'),
    password: t('field.password'),
    token: t('field.token'),
    sitePasskey: t('field.sitePasskey'),
    siteRecoveryCodes: t('field.siteRecoveryCodes'),
    usedRecoveryCodes: t('compare.usedCodes'),
  }
  return number
    ? t('compare.numbered', { name: names[field], number })
    : names[field]
}

/** Those are the fields that keep earlier versions. */
export function isSecret({ field }: Pick<DifferentFieldView, 'field'>): boolean {
  return [
    'otp',
    'password',
    'sitePasskey',
    'token',
    'siteRecoveryCodes',
    'notes',
  ].includes(field)
}

/** A value that is no secret, or `null` if there is none. */
export function valueOf(entry: EntryView | null, { field, address }: Pick<DifferentFieldView, 'field' | 'address'>): string | null {
  switch (field) {
    case 'name':
    case 'account':
      return entry?.[field] || null
    case 'icon':
    case 'hue':
    case 'expiresOn':
      return entry && entry[field] !== null
        ? valueText(entry[field], field)
        : null
    case 'website': {
      const website = entry?.websites.find(website => website.address === address)
      return website
        ? websiteWithMatch(website)
        : null
    }
    default:
      return null
  }
}

export function nameOf(entry: EntryView): string {
  return [
    entryName(entry),
    entry.account,
  ].filter(Boolean).join(' · ')
}

/** What happens to an entry that is not in use here when it is chosen. */
export function returnText({ there, here, now }: DifferenceView, vault: string): string {
  return [
    there.kind && kindName(there.kind),
    there.inTrashSince !== null && t('compare.trashOfCopy'),
    (now ?? there).locked && t('locked.name'),
    here === 'inTrash' && t('compare.inTrash'),
    here === 'erased' && t('compare.erased'),
    here === 'missing' && t('compare.missing', { vault }),
  ].filter(Boolean).join(' · ')
}

export function storeTitle(problem: StoreProblemView, vault: string): string {
  return t('compare.problem', {
    state: problem.state,
    vault,
  })
}
