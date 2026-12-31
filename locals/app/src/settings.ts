import type { DeviceSettings, VaultSettings } from '@local/ui'
import { localValue, platform } from './platform'

// In `platform.local`. Pages change them through `openVaults`, which knows whether a vault is open.

/** `name` is that of the vault while `showName` is true, and otherwise `null`. */
export interface KeptSettings extends VaultSettings {
  name: string | null
  /** When the user put off the reminder of the trash. */
  trashLaterAt?: number
  /** The user has read that the save of this time is from later. */
  savedLaterRead?: number
  /** When the master password was typed last: see `isPasswordDue`. */
  typedAt?: number
  /** In hex, for `makePasskey` */
  passkeyUser?: string
  /** It has passkeys for websites: see `site-passkeys/known.ts`. */
  hasSitePasskeys?: boolean
}

export const VAULT_SETTINGS: KeptSettings = {
  lockAfter: 30,
  lockWithComputer: true,
  showName: false,
  lockWhenHidden: true,
  name: null,
}

export const deviceSettings = localValue<DeviceSettings>('settings', {
  showCodes: false,
  rememberWebsites: true,
  fillFromMenu: false,
  clearAfter: 30,
})

const DAY = 24 * 3_600_000

/** Whoever never types the master password forgets it. So a passkey does not take its place for ever. */
export const isPasswordDue = ({ typedAt = 0 }: KeptSettings): boolean => Math.abs(Date.now() - typedAt) > 14 * DAY

const keyOf = (number: number) => `settings-${number}`

/** The number of the vault to which a value in `platform.local` belongs. */
export function settingsNumber(name: string): number | null {
  const number = /^settings-(\d+)$/.exec(name)?.[1]
  return number
    ? Number(number)
    : null
}

export async function readSettings(number: number): Promise<KeptSettings> {
  const { [keyOf(number)]: kept } = await platform.local.get<Record<string, KeptSettings>>(keyOf(number))
  return {
    ...VAULT_SETTINGS,
    ...kept,
  }
}

/** One page after the other, so that no late one brings back a name that was deleted. */
export async function writeSettings(number: number, change: (now: KeptSettings) => KeptSettings): Promise<KeptSettings> {
  return await navigator.locks.request(`settings-${number}`, {
    signal: AbortSignal.timeout(5000),
  }, async () => {
    const changed = change(await readSettings(number))
    await platform.local.set({ [keyOf(number)]: changed })
    return changed
  })
}
