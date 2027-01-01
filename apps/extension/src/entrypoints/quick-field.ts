import { defineUnlistedScript } from 'wxt/utils/define-unlisted-script'
import { quickField } from '../fill/quick'

export default defineUnlistedScript({
  globalName: false,
  main: quickField,
})
