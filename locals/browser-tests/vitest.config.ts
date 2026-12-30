import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    globalSetup: './src/chrome.ts',
    setupFiles: './src/check.ts',
    testTimeout: 60_000,
    hookTimeout: 60_000,
  },
})
