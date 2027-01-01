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

const DEVICE_SETTINGS: DeviceSettings = {
  showCodes: false,
  rememberWebsites: true,
  fillFromMenu: false,
  clearAfter: 30,
  buttonDelay: 500,
  hideAfter: 30,
  passwordReminder: 7,
}
const keptSettings = localValue<Partial<DeviceSettings>>('settings', {})
/** What was saved by an earlier version lacks the newer ones. */
function whole(kept: Partial<DeviceSettings>): DeviceSettings {
  const settings = {
    ...DEVICE_SETTINGS,
    ...kept,
  }
  // A damaged one could otherwise mean never.
  if (settings.passwordReminder !== null && !(settings.passwordReminder >= 1))
    settings.passwordReminder = DEVICE_SETTINGS.passwordReminder
  return settings
}
export const deviceSettings = {
  fallback: DEVICE_SETTINGS,
  getValue: async () => whole(await keptSettings.getValue()),
  setValue: (value: DeviceSettings) => keptSettings.setValue(value),
  /** One page after the other, or one would take back what another has just changed. */
  change: (changes: Partial<DeviceSettings>) => navigator.locks.request('settings', {
    signal: AbortSignal.timeout(5000),
  }, async () => keptSettings.setValue({
    ...whole(await keptSettings.getValue()),
    ...changes,
  })),
  watch: (changed: (value: DeviceSettings) => void) => keptSettings.watch(kept => changed(whole(kept))),
}

/** Whoever never types the master password forgets it. So a passkey takes its place only for the time that the user chose: `limit` of `waits`. */
export const isPasswordDue = (typedAt: number, limit: number): boolean => limit !== Infinity && (!typedAt || Math.abs(Date.now() - typedAt) >= limit)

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
