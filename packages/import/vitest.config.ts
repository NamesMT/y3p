import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    // Each test loads the module again.
    testTimeout: 60_000,
    hookTimeout: 60_000,
  },
})
