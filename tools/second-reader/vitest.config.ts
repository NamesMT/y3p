import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    maxWorkers: 4,
    // Argon2id in JavaScript takes about a second for each new input.
    testTimeout: 120_000,
  },
})
