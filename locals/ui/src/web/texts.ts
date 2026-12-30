import { t } from '@local/locales'

/**
 * Whether the web app is installed, and otherwise how to do that. `prompt`: the browser asks the user. `home` and `dock`:
 * only the user can, in the menu of Safari. Until then, Safari deletes what a website has kept after 7 days without a visit.
 */
export type Installation = 'installed' | 'prompt' | 'home' | 'dock' | 'none'

/** Where that is in the menu of Safari. `null` in other browsers. */
export function safariSteps(installation?: Installation): string | null {
  switch (installation) {
    case 'home':
      return t('web.home')
    case 'dock':
      return t('web.dock')
    default:
      return null
  }
}
