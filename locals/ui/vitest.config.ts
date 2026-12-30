import type { Look } from './src/index'
import { availableParallelism } from 'node:os'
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
  testTimeout: 60_000,
  hookTimeout: 60_000,
}
const looks = '**/looks.test.ts'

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
      // All others, in every look
      ...(['calm', 'compact', 'large'] as const).flatMap(look =>
        (['light', 'dark'] as const).map(mode => ({
          test: {
            ...browser,
            name: `browser ${look} ${mode}`,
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
