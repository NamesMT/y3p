import type { DeviceView } from '../model'
import { t } from '@local/locales'

/** What a device is called. The name is what its user typed, and can be empty. */
export function deviceNameOf(devices: DeviceView[], id: string): string {
  const device = devices.find(device => device.id === id)
  return device?.name || (device?.name === null
    ? t('sync.unknownDevice')
    : t('sync.unnamedDevice'))
}

/** Those that got access through this one, and through those. Never this device itself, or what only that added. */
export function addedThrough(devices: DeviceView[], id: string): DeviceView[] {
  const found: DeviceView[] = []
  const next = [id]
  while (next.length) {
    const by = next.pop()!
    for (const device of devices) {
      if (device.addedBy === by && device.id !== id && !device.isThis && !found.includes(device)) {
        found.push(device)
        next.push(device.id)
      }
    }
  }
  return devices.filter(device => found.includes(device))
}

/**
 * Those that could have come in through this one all the same: nobody can say any more who let the device in that added
 * them. `kinds`: see `lostAdder`.
 */
export function perhapsThrough(devices: DeviceView[], id: string, kinds: DeviceView['lostAdder'][] = ['known', 'unknown']): DeviceView[] {
  const sure = addedThrough(devices, id)
  const lost = devices.filter(({ isThis, lostAdder }) => !isThis && lostAdder && kinds.includes(lostAdder))
  const found = lost.flatMap(device => [
    device,
    ...addedThrough(devices, device.id),
  ])
  return devices.filter(device => device.id !== id && !sure.includes(device) && found.includes(device))
}
