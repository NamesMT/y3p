import type { Platform } from '@local/app/platform'
import { useBrowser } from '@local/locales'
import { handOver } from './handover'
import { openLicenses, openWebsite } from './open'
import { askPermission, hasPermission, keepPermissions, maySend } from './permissions'
import { values } from './values'
import { startWorker } from './workers'

if (import.meta.env.FIREFOX)
  useBrowser('Firefox')

const SILENT_LIMIT = 15_000

/** For the pages. The background worker has only `values`. */
export const platform: Platform = {
  ...values,
  isWebsite: false,
  startWorker,
  permissions: {
    has: hasPermission,
    ask: askPermission,
    keep: keepPermissions,
    ...(import.meta.env.FIREFOX && { maySend }),
  },

  signIn: {
    // Of the build, never in the repository.
    clients: {
      googleDrive: import.meta.env.WXT_GOOGLE_CLIENT_ID,
      oneDrive: import.meta.env.WXT_MICROSOFT_CLIENT_ID,
    },
    returnAddress(type) {
      // Without the permission, there is no `chrome.identity`.
      const address = chrome.identity?.getRedirectURL() ?? ''
      // Google takes only domains whose owner is known, and this one is Mozilla's. Firefox catches both.
      return import.meta.env.FIREFOX && type === 'googleDrive'
        ? `http://127.0.0.1/mozoauth2/${new URL(address).hostname.split('.')[0]}`
        : address
    },
    async visit(url, way) {
      const interactive = way === 'window'
      try {
        return await chrome.identity.launchWebAuthFlow({
          url,
          interactive,
          // Firefox refuses what it doesn't know.
          ...(!interactive && !import.meta.env.FIREFOX && {
            abortOnLoadForNonInteractive: false,
            timeoutMsForNonInteractive: SILENT_LIMIT,
          }),
        }) ?? ''
      }
      catch (error) {
        if ((error as Error).message.includes('could not be loaded'))
          throw error
        return null
      }
    },
  },

  canUsePasskeys: !import.meta.env.FIREFOX,

  // `background/clipboard.ts` does it: this page can be closed by then.
  async clearClipboardAt(time) {
    if (time === null)
      await chrome.alarms.clear('clipboard')
    else
      await chrome.alarms.create('clipboard', { when: time })
  },
  openLicenses,
  openWebsite,

  get handOver() {
    // The window for passkeys closes as soon as the website has its answer.
    return location.pathname === '/passkey.html' || chrome.extension.getViews({ type: 'popup' }).includes(globalThis as unknown as Window)
      ? handOver
      : null
  },
}
