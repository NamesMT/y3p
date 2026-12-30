import type { Algorithm, EntryType, HistoryField, Website } from '@y3p/core'
import type { FormValues, VaultView } from '../model'
import { t } from '@local/locales'
import { hueName } from '../entry/colour'
import { iconName } from '../entry/symbols'
import { address as websiteText } from '../entry/texts'
import { dateOfDay, dayText } from '../lib/texts'
import { numberText, vaultName } from '../lock/texts'

// The texts that several screens of the full page share.

const DAY = 24 * 60 * 60 * 1000

/** What a user calls the fields that keep earlier versions. */
export const secretName = (field: HistoryField): string => t(`field.${field}`)

export const algorithmNames: Record<Algorithm, string> = {
  sha1: 'SHA-1',
  sha256: 'SHA-256',
  sha512: 'SHA-512',
}

/** Where a kind of entry has its secret. */
export const secretOf: Record<EntryType, HistoryField> = { code: 'otp', password: 'password', token: 'token' }

/** "Code", alone or at the start of a line. */
export const kindName = (kind: EntryType): string => t('entry.title', { kind })

/** A vault as a choice in a `Select`. Nothing can be written to a locked one. */
export function optionOf(vault: VaultView): { value: string, label: string, disabled: boolean } {
  const { number, name, open, readOnly } = vault
  const title = name === null
    ? vaultName(vault)
    : `${name} · ${numberText(number)}`
  const disabled = !open || !!readOnly
  return {
    value: String(number),
    label: disabled
      ? t(open ? 'vault.readOnly' : 'vault.locked', { name: title })
      : title,
    disabled,
  }
}

/** As a date field has it: `2027-03-01`. */
export function isoDay(days: number): string {
  return dateOfDay(days).toISOString().slice(0, 10)
}

/** `null` if a date field has no date. */
export function daysOf(iso: string): number | null {
  const ms = Date.parse(`${iso}T00:00:00Z`)
  // `Date` takes 30 February for 2 March.
  return ms >= 0 && isoDay(ms / DAY) === iso
    ? ms / DAY
    : null
}

/** A token can be used until the end of the day. */
export function expiryText(days: number, now = Date.now()): string {
  const today = new Date(now)
  const passed = days < Date.UTC(today.getFullYear(), today.getMonth(), today.getDate()) / DAY
  return t(passed ? 'entry.expired' : 'entry.expires', {
    date: dayText(days),
  })
}

export function websiteWithMatch({ address: website, subdomains }: Website): string {
  const text = websiteText(website)
  return subdomains
    ? t('field.withSubdomains', { website: text })
    : text
}

/** The value of a field in a form, in words. */
export function valueText<K extends keyof FormValues>(value: FormValues[K], key: K): string {
  const values = { [key]: value } as Partial<FormValues>
  switch (key as keyof FormValues) {
    case 'algorithm':
      return algorithmNames[values.algorithm!]
    case 'digits':
      return t('field.digits', { number: values.digits! })
    case 'period':
      return t('field.seconds', { number: values.period! })
    case 'expiresOn':
      return values.expiresOn === null
        ? t('field.noDate')
        : dayText(values.expiresOn!)
    case 'icon':
      return values.icon
        ? iconName(values.icon)
        : t('field.firstLetter')
    case 'hue':
      return hueName(values.hue!)
    case 'websites':
      return values.websites!.map(websiteWithMatch).join(', ') || t('field.none')
    default:
      return String(value) || t('field.empty')
  }
}
