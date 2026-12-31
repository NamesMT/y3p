import { defineUnlistedScript } from 'wxt/utils/define-unlisted-script'
import { bridge } from '../site-passkeys/bridge'

export default defineUnlistedScript({
  globalName: false,
  main: bridge,
})
