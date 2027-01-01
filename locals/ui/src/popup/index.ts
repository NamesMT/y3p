import { defineAsyncComponent } from 'vue'
import PopupBox from './PopupBox.vue'

export { default as ChooseToFill } from './ChooseToFill.vue'
export { default as EmptyVault } from './EmptyVault.vue'
export { default as NoVault } from './NoVault.vue'
export { default as OtherVault } from './OtherVault.vue'
export { default as PopupFrame } from './PopupFrame.vue'
export { default as Problems } from './Problems.vue'
export { default as RememberSite } from './RememberSite.vue'
export { default as SaveLogin } from './SaveLogin.vue'
export { type ProblemText, problemText } from './texts'
export { PopupBox }

/** Loaded when it is shown. Until then, the popup keeps its size. */
export const ScannedCode = defineAsyncComponent({
  loader: () => import('./ScannedCode.vue'),
  loadingComponent: PopupBox,
  delay: 0,
})
