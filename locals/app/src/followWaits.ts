import type { DeviceSettings } from '@local/ui'
import { waits } from '@local/ui'
import { deviceSettings } from './settings'

/** Gives `locals/ui` the times that the user chose, from now on. */
export async function followWaits(): Promise<void> {
  let isNewer = false
  const apply = ({ buttonDelay, hideAfter, passwordReminder }: DeviceSettings) => {
    waits.buttons = buttonDelay
    waits.shown = hideAfter * 1000
    waits.password = passwordReminder === null
      ? Infinity
      : passwordReminder * 24 * 3_600_000
  }
  deviceSettings.watch((changed) => {
    isNewer = true
    apply(changed)
  })
  const found = await deviceSettings.getValue().catch(() => deviceSettings.fallback)
  if (!isNewer)
    apply(found)
}
