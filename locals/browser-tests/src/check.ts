import { afterEach, expect } from 'vitest'
import { takeViolations } from './index'

// Vitest loads this before each test file, as one of its `setupFiles`. It runs after the hooks of the
// test file itself, so also for browsers that these closed.
afterEach(async () => {
  expect(await takeViolations(), 'violations in pages of the extension').toEqual([])
})
