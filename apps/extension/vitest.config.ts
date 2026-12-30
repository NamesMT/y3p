import process from 'node:process'
import { defineConfig } from 'vitest/config'

const browser = {
  dir: 'test',
  globalSetup: '@local/browser-tests/chrome',
  setupFiles: '@local/browser-tests/check',
  // GitHub's computers are slow at times. What only passes in a second try is still named in the log.
  retry: process.env.CI ? 2 : 0,
  testTimeout: 60_000,
  hookTimeout: 60_000,
}

/** These start both versions of Chrome themselves. */
const inBoth = [
  'backup-screens',
  'copying',
  'daily',
  'entries-screens',
  'fill',
  'fill-start',
  'frame',
  'keys-screens',
  'whole',
]

const LONG = 'long/**'

export default defineConfig({
  test: {
    projects: [
      {
        test: {
          name: 'unit',
          dir: 'src',
          setupFiles: '@local/locales/english',
        },
      },
      {
        test: {
          ...browser,
          name: 'browser',
          exclude: [LONG],
        },
      },
      // All others once more, in the oldest version that the extension supports.
      {
        test: {
          ...browser,
          name: 'browser 157',
          exclude: [
            LONG,
            ...inBoth.map(name => `**/${name}.test.ts`),
          ],
          env: { Y3P_CHROME: '157' },
        },
      },
      {
        // A random user, for as long as asked: see `scripts/test-long.mjs`.
        test: {
          name: 'long',
          dir: 'test/long',
          globalSetup: '@local/browser-tests/chrome',
        },
      },
    ],
  },
})
