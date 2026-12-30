import type { EntryView } from '@local/ui'
import { expect, it } from 'vitest'
import { dueOf, isPutOff } from './trash'

const DAY = 86_400_000
const NOW = 1_800_000_000_000

it('puts the reminder off for 30 days, and not longer because of a wrong clock', () => {
  expect(isPutOff(null, NOW)).toBe(false)
  expect(isPutOff(NOW, NOW)).toBe(true)
  expect(isPutOff(NOW - 30 * DAY + 1, NOW)).toBe(true)
  expect(isPutOff(NOW - 30 * DAY, NOW)).toBe(false)
  expect(isPutOff(NOW + 1, NOW)).toBe(false)
})

it('names those that were counted: the oldest in the trash', () => {
  const entries = ([
    ['new', 9],
    ['live', null],
    ['oldest', 1],
    ['old', 5],
  ] as const).map(([id, inTrashSince]) => ({ id, inTrashSince }) as EntryView)
  expect(dueOf(entries, 2)).toEqual(['oldest', 'old'])
  // While the clock looks wrong, nothing is counted.
  expect(dueOf(entries, 0)).toEqual([])
})
