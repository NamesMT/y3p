import path from 'node:path'
import UnoCSS from '@unocss/vite'
import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'
import { checkClasses } from './scripts/check-classes.mjs'
import { withoutVuePolicy } from './scripts/vue-policy.mjs'

/** The pages for developing: `pnpm dev`. The browser tests build them into an extension. */
export default defineConfig(({ command }) => ({
  root: path.join(import.meta.dirname, 'dev'),
  plugins: [
    // As in the extension, whose policy refuses the HTML that Vue makes of static parts.
    vue({
      // None of our components, nor of Reka UI, is written in that way.
      features: { optionsAPI: false },
      template: {
        compilerOptions: { hoistStatic: false },
      },
    }),
    UnoCSS({
      configFile: path.join(import.meta.dirname, 'uno.config.ts'),
    }),
    command === 'build' && checkClasses(),
    withoutVuePolicy(),
  ],
  build: {
    outDir: path.join(import.meta.dirname, 'dist-test'),
    emptyOutDir: true,
    assetsInlineLimit: 0,
    rolldownOptions: {
      input: [
        'index.html',
        'popup.html',
        'looks.html',
        'page.html',
        'setup.html',
        'vaults.html',
        'sync.html',
        'daily.html',
        'locked.html',
        'site-passkeys.html',
        'import.html',
        'web.html',
      ].map(file => path.join(import.meta.dirname, 'dev', file)),
    },
  },
}))
