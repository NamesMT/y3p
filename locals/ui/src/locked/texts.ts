import type { HistoryField } from '@y3p/core'
import type { EntryView } from '../model'
import { t } from '@local/locales'
import { isolated } from '../lib/texts'
import { secretOf } from '../vault/texts'

/** Whether the code, password or token in use needs the key of the entry. */
export const isSealed = ({ kind, sealed }: Pick<EntryView, 'kind' | 'sealed'>): boolean => kind !== null && sealed.includes(secretOf[kind])

/** For a toast */
export function addedText(name: string): string {
  return name
    ? t('locked.added', { name })
    : t('locked.addedUnnamed')
}

/** For a toast */
export function removedText(name: string): string {
  return name
    ? t('locked.removed', { name })
    : t('locked.removedUnnamed')
}

/** A secret that does not open, although the key is right */
export function unreadableText(field: HistoryField, name: string): { title: string, text: string } {
  return {
    title: t('locked.unreadable', {
      field,
      name: isolated(name || t('entry.noName')),
    }),
    text: t('locked.unreadableAbout'),
  }
}
