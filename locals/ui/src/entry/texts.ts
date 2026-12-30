import type { EntryType } from '@y3p/core'
import type { EntryView, Outcome } from '../model'
import { locale, t } from '@local/locales'
import { dateOfDay } from '../lib/texts'

/** For a title or a tab. Inside of a sentence, the sheets have the sentence for each kind. */
export const kindsTitle = (kind: EntryType): string => t('entry.titles', { kind })

export function entryName({ name }: Pick<EntryView, 'name'>): string {
  return name || t('entry.noName')
}

/** The name of a button in a row, such as "Copy code for GitHub, alex@example.com". Never the code itself. */
export function spokenName(action: 'copy' | 'fill' | 'show' | 'hide' | 'open', entry: Pick<EntryView, 'kind' | 'name' | 'account'>): string {
  const name = [
    entryName(entry),
    entry.account,
  ].filter(Boolean).join(', ')
  return action === 'open'
    ? t('entry.openFor', { name })
    : t(`entry.${action}For`, { kind: entry.kind ?? 'code', name })
}

/** `123 456` */
export function codeText(code: string): string {
  const half = Math.floor(code.length / 2)
  return `${code.slice(0, half)} ${code.slice(half)}`
}

/** A website as people read it. Any other scheme, every subdomain and an unusual port stay. */
export function address(website: string): string {
  return website.replace(/^https:\/\//, '')
}

const DAY = 24 * 60 * 60 * 1000

/** `day` as in `EntryView.expiresOn`. It is good to the end of that day. */
export function expiry(day: number, now: number): string {
  const today = new Date(now)
  const date = dateOfDay(day)
  const text = new Intl.DateTimeFormat(locale(), {
    day: 'numeric',
    month: 'short',
    year: date.getUTCFullYear() === today.getFullYear()
      ? undefined
      : 'numeric',
    timeZone: 'UTC',
  }).format(date)
  return day * DAY < Date.UTC(today.getFullYear(), today.getMonth(), today.getDate())
    ? t('entry.expired', { date: text })
    : t('entry.expires', { date: text })
}

export function outcomeText(outcome: Outcome, kind: EntryType, now: number): string {
  switch (outcome.type) {
    case 'copied': {
      if (outcome.until === null)
        return t('entry.copied', { kind })
      const seconds = Math.ceil((outcome.until - now) / 1000)
      return seconds > 0
        ? t('entry.copiedCode', { seconds })
        : t('entry.copiedOldCode')
    }
    case 'copyFailed':
      return t('entry.copyFailed', { kind })
    case 'filled':
      return t('entry.filled', {
        website: address(outcome.address),
      })
    case 'saved':
      return t('entry.saved', { kind, vault: outcome.vault })
  }
}
