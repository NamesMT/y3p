import type { Platform } from '@local/app/platform'
import { useBrowser } from '@local/locales'
import { handOver } from './handover'
import { openLicenses, openWebsite } from './open'
import { askPermission, hasPermission, keepPermissions } from './permissions'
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
  permissions: { has: hasPermission, ask: askPermission, keep: keepPermissions },

  signIn: {
    // Of the build, never in the repository.
    clients: import.meta.env.FIREFOX
      ? {}
      : {
          googleDrive: import.meta.env.WXT_GOOGLE_CLIENT_ID,
          oneDrive: import.meta.env.WXT_MICROSOFT_CLIENT_ID,
        },
    // Without the permission, there is no `chrome.identity`.
    returnAddress: () => chrome.identity?.getRedirectURL() ?? '',
    async visit(url, interactive) {
      try {
        return await chrome.identity.launchWebAuthFlow({
          url,
          interactive,
          ...(!interactive && {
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
    return chrome.extension.getViews({ type: 'popup' }).includes(globalThis as unknown as Window)
      ? handOver
      : null
  },
}
