import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    projects: [
      {
        test: {
          name: 'unit',
          dir: 'src',
          setupFiles: '@local/locales/english',
          // Hashing a password takes long while everything is tested at once.
          testTimeout: 20_000,
        },
      },
      {
        // Against real services: see `tools/sync-lab`.
        test: {
          name: 'services',
          dir: 'services',
          testTimeout: 60_000,
          hookTimeout: 180_000,
        },
      },
    ],
  },
})
