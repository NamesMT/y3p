import { expect, it } from 'vitest'
import { changesOf } from './change'

it('gives only what was changed', () => {
  const before = { showCodes: false, clearAfter: 30 as number | null }
  expect(changesOf(before, { ...before })).toEqual({})
  expect(changesOf(before, { ...before, clearAfter: null })).toEqual({ clearAfter: null })
})
