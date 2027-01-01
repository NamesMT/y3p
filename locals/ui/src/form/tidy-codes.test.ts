import { expect, it } from 'vitest'
import { fits, tidyCodes } from './tidy-codes'

it.each([
  ['1. abcd-efgh\n2. ijkl-mnop', 'abcd-efgh\nijkl-mnop'],
  ['• abcd\n• efgh', 'abcd\nefgh'],
  ['- abcd\n* efgh', 'abcd\nefgh'],
  ['abcd\tefgh\nijkl\tmnop', 'abcd\nefgh\nijkl\nmnop'],
  ['1. 1234 5678   6. 2345 6789', '1234 5678\n2345 6789'],
  ['1. 1234 5678 2. 2345 6789', '1234 5678\n2345 6789'],
  ['1.\tabcd\n2.\tefgh', 'abcd\nefgh'],
  ['☐ abcd ☐ efgh', 'abcd\nefgh'],
])('turns a copied list into one code per line: %j', (text, codes) => {
  expect(tidyCodes(text)).toBe(codes)
  expect(tidyCodes(codes)).toBe(null)
})

it.each([
  '',
  '1234 5678\n2345 6789',
  ' abcd-efgh \n\nijkl',
  '-abcd\n*efgh',
  '12.34\n1)2',
  '1.',
])('leaves what may belong to a code: %j', (text) => {
  expect(tidyCodes(text)).toBe(null)
})

it('knows what the vault takes', () => {
  expect(fits(Array.from({ length: 100 }, (_, i) => i).join('\n'))).toBe(true)
  expect(fits(Array.from({ length: 101 }, (_, i) => i).join('\n'))).toBe(false)
  expect(fits('é'.repeat(128))).toBe(true)
  expect(fits('é'.repeat(129))).toBe(false)
})
