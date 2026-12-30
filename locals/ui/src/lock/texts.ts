import type { LockAfter, VaultView } from '../model'
import { t } from '@local/locales'

/** `01` */
export function numberText(number: number): string {
  return String(number).padStart(2, '0')
}

/** Its name, or `Vault 01` while that is not known. */
export function vaultName({ name, number }: Pick<VaultView, 'name' | 'number'>): string {
  return name ?? t('vault.unnamed', {
    number: numberText(number),
  })
}

const times = [
  'everyTime',
  '5',
  '30',
  '60',
  '240',
  '1440',
] as const satisfies `${LockAfter}`[]

/** For a `Select`, whose values are texts. */
export function lockTimes(): { value: `${LockAfter}`, label: string }[] {
  return times.map(value => ({
    value,
    label: t('vault.lockAfter', { time: value }),
  }))
}
