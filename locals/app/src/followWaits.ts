import type { DeviceSettings } from '@local/ui'
import { waits } from '@local/ui'
import { deviceSettings } from './settings'

/** Gives `locals/ui` the times that the user chose, from now on. */
export async function followWaits(): Promise<void> {
  const apply = ({ buttonDelay, hideAfter }: DeviceSettings) => {
    waits.buttons = buttonDelay
    waits.shown = hideAfter * 1000
  }
  deviceSettings.watch(apply)
  apply(await deviceSettings.getValue().catch(() => deviceSettings.fallback))
}
