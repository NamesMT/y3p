import type { DeviceSettings } from '@local/ui'
import type { Ref } from 'vue'
import { onScopeDispose, shallowRef } from 'vue'
import { deviceSettings } from './settings'

/** As they are saved, also after another page changed them. To change them: `changeDeviceSettings`. */
export function useDeviceSettings(): Readonly<Ref<DeviceSettings>> {
  const settings = shallowRef(deviceSettings.fallback)
  let isNewer = false
  onScopeDispose(deviceSettings.watch((changed) => {
    isNewer = true
    settings.value = changed
  }))
  // In doubt, nothing is shown that was hidden.
  deviceSettings.getValue().then((found) => {
    if (!isNewer)
      settings.value = found
  }, () => {})
  return settings
}
