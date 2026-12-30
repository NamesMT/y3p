import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    // Hashing a password takes a while, and searching all memory of the core too.
    testTimeout: 180_000,
    hookTimeout: 60_000,
  },
})
