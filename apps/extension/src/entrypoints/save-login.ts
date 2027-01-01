import { defineUnlistedScript } from 'wxt/utils/define-unlisted-script'
import { saveLogins } from '../fill/save'

export default defineUnlistedScript({
  globalName: false,
  main: saveLogins,
})
