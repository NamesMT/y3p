import type { WebNotices } from '@local/app/page/web'
import { keepForms } from '@local/app/drafts'
import Page from '@local/app/page/Page.vue'
import { start } from '@local/app/start'
import { useBrowser } from '@local/locales'
import { browserName } from './browser'
import { installation } from './install'
import { openHome } from './open'
import { platform } from './platform'
import { versions } from './versions'

// `check.js` writes there what this browser lacks.
if (!document.getElementById('app')!.textContent) {
  const { state, install } = installation()
  useBrowser(browserName(navigator.userAgent))
  void start(platform, Page, {
    web: {
      installation: state,
      install,
      openHome,
      ...versions(keepForms),
      persist: () => navigator.storage.persist(),
    } satisfies WebNotices,
  })
}
