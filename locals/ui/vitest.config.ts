import type { Look } from './src/index'
import { availableParallelism } from 'node:os'
import process from 'node:process'
import { languages } from '@local/locales/languages'
import { defineConfig } from 'vitest/config'

declare module 'vitest' {
  interface ProvidedContext {
    look: Look
    mode: 'light' | 'dark'
    language: string
  }
}

const browser = {
  dir: 'test',
  globalSetup: './test/build.ts',
  setupFiles: '@local/browser-tests/check',
  // The computer may have much else to do.
  expect: {
    poll: { timeout: 10_000 },
  },
  // GitHub's computers are slow at times. What only passes in a second try is still named in the log.
  retry: process.env.CI ? 2 : 0,
  testTimeout: 60_000,
  hookTimeout: 60_000,
}
const looks = '**/looks.test.ts'
/** All else works the same in every look, so these two are enough for it. */
const allIn = ['calm light', 'large dark']
/** What depends on sizes and colours */
const inEveryLook = ['**/access.test.ts', '**/display.test.ts', '**/setup.test.ts']

export default defineConfig({
  test: {
    // Each has a Chrome of its own.
    maxWorkers: Math.min(8, availableParallelism()),
    projects: [
      {
        test: { name: 'unit', dir: 'src', setupFiles: '@local/locales/english' },
      },
      {
        test: {
          ...browser,
          name: 'browser looks',
          include: [looks],
        },
      },
      ...(['calm', 'compact', 'large'] as const).flatMap(look =>
        (['light', 'dark'] as const).map(mode => ({
          test: {
            ...browser,
            name: `browser ${look} ${mode}`,
            include: allIn.includes(`${look} ${mode}`)
              ? ['**/*.test.ts']
              : inEveryLook,
            exclude: [looks],
            provide: { look, mode, language: 'en' },
          },
        }))),
      // Every screen, in the look with the least room
      ...Object.keys(languages).filter(language => language !== 'en').map(language => ({
        test: {
          ...browser,
          name: `browser ${language}`,
          include: ['**/access.test.ts'],
          provide: { look: 'large' as const, mode: 'light' as const, language },
        },
      })),
    ],
  },
})
