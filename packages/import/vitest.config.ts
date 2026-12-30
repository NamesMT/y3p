import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    // Each test loads the module again.
    testTimeout: 180_000,
    hookTimeout: 60_000,
  },
})
