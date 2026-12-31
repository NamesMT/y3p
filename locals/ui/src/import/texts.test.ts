import type { ImportRow } from '../model'
import { describe, expect, it } from 'vitest'
import { missingParts, statusText, withoutText } from './texts'

const row: ImportRow = {
  index: 0,
  name: 'GitHub',
  account: null,
  already: 'no',
  withEntry: null,
  chosen: true,
  reason: null,
  websites: [],
  differs: [],
  leftOut: [],
}

describe('the missing parts of an export', () => {
  it.each([
    [
      [1, 2, 3],
      3,
      '',
    ],
    [
      [1, 3],
      3,
      'Part 2 of 3 is missing',
    ],
    [
      [4, 2],
      4,
      'Parts 1 and 3 of 4 are missing',
    ],
    [[], 4, 'Parts 1, 2, 3 and 4 of 4 are missing'],
    // Of a hostile code
    [
      [7],
      2_147_483_647,
      'Parts 1, 2, 3, 4, 5, 6 and more of 2147483647 are missing',
    ],
  ])('of %j of %i', (scanned, count, text) => {
    expect(missingParts({ scanned, count })).toBe(text)
  })
})

describe('what is said about an entry', () => {
  it.each<[Partial<ImportRow>, string]>([
    [{}, 'New'],
    [
      { already: 'same', withEntry: 'GitHub' },
      'Already there',
    ],
    [
      { already: 'same', withEntry: 'Work' },
      'Already there as “\u2068Work\u2069”',
    ],
    [
      { already: 'same', withEntry: 'GitHub', inTrash: true },
      'Already there, in the trash',
    ],
    [
      { already: 'sameName', withEntry: 'GitHub' },
      'Same name, different key',
    ],
    [
      { already: 'repeated', withEntry: 'GitHub' },
      'Twice in this import',
    ],
    [
      {
        already: 'repeated',
        withEntry: 'Work',
        differs: ['account'],
      },
      'Twice in this import as “\u2068Work\u2069”, with other details: account',
    ],
    [
      {
        already: 'same',
        withEntry: 'GitHub',
        inTrash: true,
        differs: ['account', 'notes', 'websites'],
      },
      'Already there, in the trash, with other details: account, notes, websites',
    ],
    [
      { already: 'invalid', reason: 'tooLong' },
      'Too long for a vault',
    ],
    [
      { archived: true },
      'Archived in the other app',
    ],
    [
      { archived: true, already: 'same', withEntry: 'GitHub' },
      'Already there',
    ],
  ])('%j', (change, text) => {
    expect(statusText({
      ...row,
      ...change,
    })).toBe(text)
  })

  it('names all that stays behind of an entry', () => {
    expect(withoutText({
      ...row,
      leftOut: ['http://a.example'],
      lostVersions: 2,
      lacks: ['passkeys', 'fields'],
    }, false).split(' · ')).toEqual([
      'Without the website \u2068http://a.example\u2069: y3p takes only https',
      'Without 2 earlier versions: a vault keeps 10',
      'Without its passkey: y3p can’t hold it yet',
      'Without its custom fields: y3p can’t hold them',
    ])
    expect(withoutText(row, false)).toBe('')
  })

  it('names the way out for a hexadecimal key in the text file of authenticator.cc', () => {
    const textFor = (reason: ImportRow['reason']) => statusText({ ...row, already: 'invalid', reason })
    expect(textFor('secret')).not.toContain('JSON')
    expect(textFor('secretInText')).toContain('its JSON download can')
  })
})
