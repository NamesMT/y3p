import { expect, it } from 'vitest'
import { kitOf, openProblem } from './texts'

it('tells a newer kit from a newer file', () => {
  expect(openProblem('NeedsNewerVersion', false)).toBe('newerFile')
  expect(openProblem('NeedsNewerVersion', true)).toBe('newerKit')
})

it('never says that a file is damaged when it could not be looked at', () => {
  expect(openProblem('Damaged', false)).toBe('damaged')
  expect(openProblem('Busy', false)).toBe('failed')
  expect(openProblem('Unknown', true)).toBe('failed')
})

it('finds the kit in the name of a file, and nothing in others', () => {
  expect(kitOf('y3p-2026-12-28-0915-7K2M.y3p')).toBe('7K2M')
  expect(kitOf('y3p-2026-12-28-0915-7K2M (1).y3p')).toBe('7K2M')
  expect(kitOf('y3p-2026-12-28-0915-no-kit.y3p')).toBeNull()
  expect(kitOf('holiday.y3p')).toBeNull()
})
