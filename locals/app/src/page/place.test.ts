import { expect, it } from 'vitest'
import { readPlace, readWish, writePlace } from './place'

const entry = '0123456789abcdef'.repeat(2)

it('reads what it wrote', () => {
  for (const place of [
    { vault: 1, entry: null },
    { vault: 12, entry },
  ])
    expect(readPlace(writePlace(place))).toEqual(place)
})

it.each([
  '',
  '#',
  '#0x1',
  '#-1',
  '#1/',
  '#1/2',
  `#1/${entry}/trash`,
  `#1/${entry.toUpperCase()}`,
  '#9999999999',
  '#recover=1',
  '#backup=1',
  '#sync=1',
  '#camera=1',
  '#picture=1',
  '#1\n',
])('takes no other address: %j', (hash) => {
  expect(readPlace(hash)).toBe(null)
})

it('knows the ways that a popup leads to', () => {
  expect(readWish('#recover=2')).toEqual({ what: 'recover', vault: 2 })
  expect(readWish('#backup=12')).toEqual({ what: 'backup', vault: 12 })
  expect(readWish('#sync=3')).toEqual({ what: 'sync', vault: 3 })
  expect(readWish('#camera=3')).toEqual({ what: 'camera', vault: 3 })
  for (const hash of [
    '#recover=2&vault=3',
    '#remove=2',
    '#backup=',
    '#2',
  ])
    expect(readWish(hash)).toBe(null)
})
