import { expect, it } from 'vitest'
import { groupsOf, isWhole, symbolsOf } from './code'

const code = '2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW'

it('cuts a code into its groups', () => {
  expect(groupsOf(code)).toEqual([
    '2G008',
    '20C20',
    'A1G71',
    '04GM2',
    'RC1M7',
    '0ZRRW',
  ])
})

// As in spec/codes.md, section 2
it.each([
  [code],
  ['2g008 20c20 a1g71 04gm2 rc1m7 0zrrw'],
  ['2GOO8-2OC2O-AIG7L-O4GM2\tRCiM7\r\n-ozrrw '],
])('reads %j', (typed) => {
  expect(symbolsOf(typed)).toBe(code.replaceAll('-', ''))
  expect(isWhole(typed)).toBe(true)
})

it.each([
  [''],
  [
    code.slice(1),
  ],
  [`${code}0`],
  // No kit has a U.
  [
    code.replace('Z', 'U'),
  ],
  // Upper case of ı is I, and of ß is SS: neither is a symbol.
  [
    code.replace('1', 'ı'),
  ],
  [
    code.replace('ZR', 'ß'),
  ],
])('finds a mistake in %j', (typed) => {
  expect(isWhole(typed)).toBe(false)
})
