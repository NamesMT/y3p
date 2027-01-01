import type { Plugin } from 'vite'
import { readFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { publicSuffixRules } from '@local/app/public-suffixes'
import { withoutStops } from '@local/app/stops'
import { checkClasses } from '@local/ui/check-classes'
import { withoutVuePolicy } from '@local/ui/vue-policy'
import UnoCSS from '@unocss/vite'
import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'wxt'
import { chromeTexts } from './scripts/chrome-texts.mjs'
import { collectLicenses } from './scripts/licenses.mjs'

/** What pages may do, in both builds. */
const policy = {
  'default-src': `'none'`,
  'script-src': `'self' 'wasm-unsafe-eval'`,
  'style-src': `'self'`,
  'img-src': `'self'`,
  'font-src': `'self'`,
  // Where the user keeps the vaults: Chrome cannot limit it to one address. Lint says which modules may `fetch`.
  'connect-src': `'self' https: http://localhost:* http://127.0.0.1:*`,
  'form-action': `'none'`,
  'base-uri': `'none'`,
  'frame-ancestors': `'none'`,
  'require-trusted-types-for': `'script'`,
  'trusted-types': 'y3p-workers',
}

/**
 * The worker that reads what others made. Chrome gives a file of this list an origin of its own, and this policy in
 * place of that of the pages. It can still load the files of the extension.
 */
const IMPORT_WORKER = 'assets/import-worker.js'
const importPolicy = {
  'sandbox': 'allow-scripts',
  'default-src': `'none'`,
  'script-src': `'self' 'wasm-unsafe-eval'`,
  'connect-src': `'none'`,
}

function textOf(policy: Record<string, string>): string {
  return Object.entries(policy)
    .map(directive => directive.join(' '))
    .join('; ')
}

/** Only for the development server: styles in the page, and files from its address. WXT adds that to the scripts. */
const developmentPolicy = {
  ...policy,
  'style-src': `'self' 'unsafe-inline'`,
  'img-src': `'self' http://localhost:*`,
  'font-src': `'self' http://localhost:*`,
  'connect-src': `'self' https: http://localhost:* http://127.0.0.1:* ws://localhost:*`,
  'trusted-types': `y3p-workers y3p-development 'allow-duplicates'`,
}

/** The folder of the build, from the script in `package.json`. The development server has none. */
const { OUT = '.output' } = process.env
const firefox = OUT === 'dist-firefox'
const hasClouds = !!(process.env.WXT_GOOGLE_CLIENT_ID || process.env.WXT_MICROSOFT_CLIENT_ID)

/**
 * WXT puts a hash into the name of each script. For chunks that load each other it depends on the folder of the
 * build, and an extension has no use for it.
 */
const withoutHashes: Plugin = {
  name: 'y3p:without-hashes',
  outputOptions: options => ({
    ...options,
    chunkFileNames: 'chunks/[name].js',
    entryFileNames: chunk => typeof options.entryFileNames === 'function'
      ? options.entryFileNames(chunk).replace('-[hash]', '')
      : options.entryFileNames!,
  }),
}

const licenses = collectLicenses()

export default defineConfig({
  srcDir: 'src',
  outDir: OUT,
  outDirTemplate: '',
  imports: false,
  webExt: { disabled: true },
  hooks: {
    // The tests get a page of their own, and nothing else is different in their build.
    'entrypoints:found': (_wxt, entrypoints) => {
      if (OUT === 'dist-test') {
        entrypoints.push({
          type: 'unlisted-page',
          name: 'test',
          inputPath: path.join(import.meta.dirname, 'test/page/index.html'),
        })
      }
    },
    // `fill/match.ts` of `locals/app` reads it, in pages and in the background worker, which cannot import later.
    'build:publicAssets': (_wxt, files) => {
      for (const texts of chromeTexts()) {
        files.push(texts)
        licenses.add(path.join(import.meta.dirname, '../../locals/locales/dist/en.json'), texts.relativeDest)
      }
      const list = path.join(import.meta.dirname, '../../locals/app/src/fill/public-suffixes.txt')
      files.push({
        relativeDest: 'public-suffixes.txt',
        contents: publicSuffixRules(readFileSync(list, 'utf8')),
      })
      licenses.add(list, 'public-suffixes.txt')
      for (const size of [16, 32, 48, 128]) {
        licenses.add(path.join(import.meta.dirname, size > 32
          ? 'icon/large.svg'
          : 'icon/small.svg'), `icons/${size}.png`)
      }
    },
    'build:done': ({ config }) => {
      if (config.command === 'build')
        licenses.write(config.outDir)
    },
  },
  vite: ({ command }) => ({
    resolve: firefox
      ? {
          alias: {
            '@local/app/import/import-worker?worker&url': path.resolve(import.meta.dirname, 'src/firefox/import-worker.ts?worker&url'),
          },
        }
      : {},
    plugins: [
      // Vue makes static parts as HTML, which the policy refuses.
      vue({
        // None of our components, nor of Reka UI, is written in that way.
        features: { optionsAPI: false },
        template: {
          compilerOptions: { hoistStatic: false },
        },
      }),
      UnoCSS(),
      // The development server builds the background worker too.
      command === 'build' && checkClasses(),
      OUT !== 'dist-test' && withoutStops,
      withoutVuePolicy(),
      withoutHashes,
      licenses.plugin(),
    ],
    // The policy refuses `data:` addresses, which small files would become.
    build: { assetsInlineLimit: 0 },
    worker: {
      format: 'es',
      rolldownOptions: {
        output: {
          entryFileNames: ({ name }) => name === 'import-worker'
            ? IMPORT_WORKER
            : 'assets/[name]-[hash].js',
        },
      },
      plugins: () => [
        OUT !== 'dist-test' && withoutStops,
        licenses.plugin(),
      ],
    },
  }),
  manifest: ({ command }) => ({
    // The names in `scripts/chrome-texts.mjs`
    name: '__MSG_name__',
    description: '__MSG_description__',
    default_locale: 'en',
    ...(firefox
      ? {
          // No vault opens in a private window: Firefox refuses the database there.
          incognito: 'not_allowed',
          browser_specific_settings: {
            gecko: {
              id: 'y3p@y3p.app',
              strict_min_version: '153.0',
              data_collection_permissions: {
                // Only sync sends something, and y3p asks before: see `src/permissions.ts`.
                required: ['none'],
                optional: ['authenticationInfo', 'personallyIdentifyingInfo'],
              },
            },
          },
        }
      : {
          // Gives the same id in every folder: jdinbnhdmjdijmhglhphihcplkpapakl. The Chrome Web Store
          // chose it, and only the store has the private half of this key. `pack.mjs` takes it out for the store.
          key: 'MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAuLJfnl76FvD5addq2r7cxWXa54um4izfI7Wn9eaaKNxUuayjgALcsHWYseVrfDZijYOBiYORUIpuK0y692mLzLd9dWv1Tr+JZWZyQUag5nUtC1bc29BJ8RI/TbdslWCCdMFz4QaKIYUwIzOn1C+HOQHs0byO+X54KXGr2RBDar0+8FHxMwkZ4S2AU2bdYnYa5Qy4K6fBObfXYDPTX3s60xSD/tYwk4JLj9ExFOOiIzhZCZ7HQRGqCxqq/Vsx79gZ0L944oECdXB0kbOEGrkhq6ke2Wb6eMoFdF3ZGjVhFJZ0g+aBVHWxt+579gtvulfed2QTxe2HOTVGz7pHcOjzjQIDAQAB',
          // Before 157, a background worker has no clipboard, so nothing clears a copied secret by itself: see
          // `docs/chrome-versions.md`. In 148, the window for passkeys did not open.
          minimum_chrome_version: '150',
        }),
    permissions: [
      'storage',
      'unlimitedStorage',
      'alarms',
      'idle',
      'activeTab',
      'scripting',
      'clipboardWrite',
      // Firefox can't ask for these later, and shows neither to the user.
      ...(firefox
        ? ['contextMenus']
        : []),
      ...(firefox && hasClouds
        ? ['identity']
        : []),
    ],
    ...(!firefox && {
      optional_permissions: [
        'contextMenus',
        // Only a build that can use Google Drive or OneDrive: see `src/platform.ts`.
        ...(hasClouds
          ? ['identity']
          : []),
      ],
    }),
    // Only the host of the user's storage is ever asked for.
    optional_host_permissions: [
      'https://*/*',
      'http://localhost/*',
      'http://127.0.0.1/*',
    ],
    commands: {
      fill: {
        suggested_key: { default: 'Alt+Shift+F' },
        // Chrome shows it in its list of shortcuts.
        description: '__MSG_shortcut__',
      },
    },
    content_security_policy: {
      extension_pages: textOf(command === 'serve'
        ? developmentPolicy
        : policy),
      ...(!firefox && command === 'build' && {
        sandbox: textOf(importPolicy),
      }),
    },
    // The development server starts its workers from scripts of the page.
    ...(!firefox && command === 'build' && {
      sandbox: {
        pages: [IMPORT_WORKER],
      },
    }),
  }),
})
