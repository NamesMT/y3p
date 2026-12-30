import { readFileSync } from 'node:fs'
import path from 'node:path'
import { publicSuffixRules } from '@local/app/public-suffixes'
import { withoutStops } from '@local/app/stops'
import { checkClasses } from '@local/ui/check-classes'
import { withoutVuePolicy } from '@local/ui/vue-policy'
import UnoCSS from '@unocss/vite'
import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vite'
import { collectLicenses } from '../extension/scripts/licenses.mjs'
import { finish } from './scripts/build.mjs'

const licenses = collectLicenses()
const list = path.resolve('../../locals/app/src/fill/public-suffixes.txt')

export default defineConfig({
  plugins: [
    vue({
      features: { optionsAPI: false },
      template: {
        compilerOptions: { hoistStatic: false },
      },
    }),
    UnoCSS(),
    checkClasses(),
    withoutVuePolicy(),
    withoutStops,
    licenses.plugin(),
    {
      name: 'y3p:web',
      apply: 'build',
      // `fill/match.ts` of `locals/app` reads it.
      generateBundle() {
        this.emitFile({
          type: 'asset',
          fileName: 'public-suffixes.txt',
          source: publicSuffixRules(readFileSync(list, 'utf8')),
        })
      },
      closeBundle() {
        for (const file of [
          '180.png',
          '192.png',
          '512.png',
          'maskable.png',
        ])
          licenses.add(path.resolve('../extension/icon/large.svg'), file)
        for (const file of [
          'index.html',
          'app.webmanifest',
          'signed-in.html',
          'signed-in.js',
        ])
          licenses.add(path.resolve('index.html'), file)
        licenses.add(list, 'public-suffixes.txt')
        licenses.write('dist')
        finish()
      },
    },
  ],
  build: { assetsInlineLimit: 0, target: 'esnext' },
  worker: {
    format: 'es',
    plugins: () => [
      withoutStops,
      licenses.plugin(),
    ],
    rolldownOptions: {
      output: {
        // The folder has the narrow policy of `headers.mjs`.
        entryFileNames: ({ name }) => name === 'import-worker'
          ? 'reader/[name]-[hash].js'
          : 'assets/[name]-[hash].js',
      },
    },
  },
})
