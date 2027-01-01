import type { Theme } from 'vitepress'
import DefaultTheme from 'vitepress/theme-without-fonts'
import { defineAsyncComponent } from 'vue'
import Landing from './Landing.vue'
import './style.css'

export default {
  extends: DefaultTheme,
  enhanceApp({ app }) {
    app.component('Landing', Landing)
    // Only their own pages load them.
    app.component('TestQr', defineAsyncComponent(() => import('./tests/TestQr.vue')))
    app.component('TestCode', defineAsyncComponent(() => import('./tests/TestCode.vue')))
    app.component('TestPassword', defineAsyncComponent(() => import('./tests/TestPassword.vue')))
    app.component('TestPasskey', defineAsyncComponent(() => import('./tests/TestPasskey.vue')))
  },
} satisfies Theme
