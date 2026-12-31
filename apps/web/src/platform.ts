import type { Platform } from '@local/app/platform'
import { valuesInMemory } from '@local/app/memory'
import { clearing } from './clipboard'
import { openLicenses, openWebsite } from './open'
import { signIn } from './sign-in'
import { local } from './values'
import { startWorker } from './workers'

const session = valuesInMemory()

export const platform: Platform = {
  isWebsite: true,
  local,
  session,
  startWorker,
  // The storage itself says whether it answers this website.
  permissions: {
    has: async () => true,
    ask: async () => true,
    keep: async () => {},
  },
  signIn,
  canUsePasskeys: true,
  clearClipboardAt: clearing(session),
  openLicenses,
  openWebsite,
  handOver: null,
}
