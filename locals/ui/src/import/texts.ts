import type { ImportParts, ImportReason, ImportRow, ImportSource, ReadProblem } from '../model'
import { t } from '@local/locales'
import { isolated, listText } from '../lib/texts'

const apps = {
  '2fas': '2FAS',
  'authenticator': 'authenticator.cc',
  'bitwarden': 'Bitwarden',
}
export function sourceName(source: ImportSource): string {
  switch (source) {
    case 'codes':
    case 'google':
    case 'passwords':
    case 'y3p':
      return t(`import.${source}`)
    default:
      return apps[source]
  }
}

export const problemTitle = (problem: ReadProblem): string => t(`import.${problem}Title`)
/** What it means, and what can be done. */
export const problemAbout = (problem: ReadProblem): string => t(`import.${problem}Text`)

/** What an entry is called, also if it has no name. */
export function nameOf({ name, index }: ImportRow): string {
  return name || t('import.unnamed', {
    number: String(index + 1),
  })
}

const reasonText = (reason: ImportReason): string => t(`import.${reason}Reason`)

const lackTexts = {
  fields: 'import.withoutFields',
  passkeys: 'import.withoutPasskeys',
  websiteRules: 'import.withoutWebsiteRules',
} as const

/** What an entry loses when it is imported */
export function withoutText({ leftOut, lostVersions, lacks = [] }: ImportRow, isAdded: boolean): string {
  return [
    leftOut.length && t(isAdded ? 'import.addedWithout' : 'import.withoutWebsites', {
      number: leftOut.length,
      websites: leftOut.map(isolated).join(', '),
    }),
    lostVersions && t('import.withoutVersions', { number: lostVersions }),
    ...lacks.map(lack => t(lackTexts[lack])),
  ].filter(Boolean).join(' · ')
}

/** Whether not all of them are codes, so that the texts speak of entries and passwords. */
export const hasOthers = (rows: readonly ImportRow[]): boolean => rows.some(({ kind = 'code' }) => kind !== 'code')

const kindTexts = {
  code: 'field.oneTimeCode',
  password: 'field.password',
  token: 'field.token',
} as const

/** Tells the password of a login from its code. Nothing for one that was refused: that says why instead. */
export function kindText({ already, kind = 'code', passkey }: ImportRow): string {
  if (already === 'invalid')
    return ''
  if (!passkey)
    return t(kindTexts[kind])
  const label = t('sitePasskeys.inEntry')
  return passkey === 'only'
    ? label
    : listText([
        t('field.password'),
        label,
      ])
}

/** What becomes of an entry, or why it cannot be imported. */
export function statusText({ already, name, withEntry, inTrash, differs, reason, trashed, archived, kind }: ImportRow): string {
  const values = {
    named: withEntry && withEntry !== name
      ? 'yes'
      : 'no',
    name: isolated(withEntry ?? ''),
    differs: differs.length
      ? 'yes'
      : 'no',
    details: differs.map(what => t('import.detail', { what })).join(', '),
  }
  if ((trashed || archived) && (already === 'no' || already === 'sameName')) {
    return t(trashed
      ? 'import.inTrashOfFile'
      : 'import.archivedInFile')
  }
  switch (already) {
    case 'no':
      return t('import.new')
    case 'same':
      return t('import.already', {
        ...values,
        place: inTrash
          ? 'trash'
          : 'vault',
      })
    case 'sameName':
      return kind === 'password'
        ? t('import.sameNamePassword')
        : t('import.sameName')
    case 'repeated':
      return t('import.repeated', values)
    case 'invalid':
      return reasonText(reason ?? 'unreadable')
  }
}

/** Says which are missing, or nothing. The count comes from the code, so this never loops over it. */
export function missingParts({ scanned, count }: ImportParts): string {
  const missing: string[] = []
  for (let part = 1; part <= count && missing.length < 7; part++) {
    if (!scanned.includes(part))
      missing.push(String(part))
  }
  const [first] = missing
  if (!first)
    return ''
  const of = String(count)
  if (missing.length === 1)
    return t('import.missingPart', { part: first, count: of })
  return missing.length === 7
    ? t('import.missingMore', {
        parts: missing.slice(0, 6).join(', '),
        count: of,
      })
    : t('import.missingParts', {
        parts: listText(missing),
        count: of,
      })
}
