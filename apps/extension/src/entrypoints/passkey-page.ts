import { defineUnlistedScript } from 'wxt/utils/define-unlisted-script'
import { page } from '../site-passkeys/page'

export default defineUnlistedScript({
  // Nothing of it stays in the page.
  globalName: false,
  main: page,
})
