import { usePlatform } from '@local/app/platform'
import { deviceSettings } from '@local/app/settings'
import { forgetFailure } from '@local/app/vault/marks'
import { values } from '../values'
import { clearClipboard } from './clipboard'
import { startFilling } from './fill'
import { watchLocks } from './locking'
import { startLogins } from './logins'
import { startSitePasskeys } from './passkeys'
import { startUploads } from './upload'

/**
 * Starts every part of the background worker. Chrome stops the worker after 30 seconds and starts it again for
 * an event. So each part adds its listeners at once: what comes later misses the event. The worker never
 * restarts the extension, also not for an update: that would lock every vault.
 */
export function startBackground(): void {
  usePlatform(values)
  // Pages of the extension can still read it, and scripts in web pages cannot.
  if (!import.meta.env.FIREFOX)
    void chrome.storage.local.setAccessLevel({ accessLevel: 'TRUSTED_CONTEXTS' })
  watchLocks()
  startFilling({
    isWanted: async () => (await deviceSettings.getValue()).fillFromMenu,
    onChange: changed => deviceSettings.watch(changed),
  })
  startLogins()
  clearClipboard()
  startUploads()
  startSitePasskeys()
  chrome.runtime.onInstalled.addListener(({ reason }) => {
    if (reason === 'update')
      void forgetFailure().catch(() => {})
  })
}
