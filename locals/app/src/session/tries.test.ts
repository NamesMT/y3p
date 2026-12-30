import { expect, it } from 'vitest'
import { waitAfter } from './tries'

it('lets the sixth try wait, and each one after it longer, up to 30 seconds', () => {
  expect(Array.from({ length: 12 }, (_, wrong) => waitAfter(wrong) / 1000)).toEqual([
    ...[0, 0, 0, 0, 0],
    ...[2, 4, 8, 16, 30, 30, 30],
  ])
})
