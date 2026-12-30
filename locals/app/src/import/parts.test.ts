import type { CodeItem, Found } from '@y3p/import'
import type { Parts } from './parts'
import { describe, expect, it } from 'vitest'
import { foundIn, joinParts, partsOf } from './parts'

const bytes = (text: string) => new TextEncoder().encode(text)

function item(name: string, secret = `key of ${name}`): CodeItem {
  return {
    name: bytes(name),
    account: null,
    notes: null,
    websites: [],
    secret: bytes(secret),
    algorithm: 'sha1',
    digits: 6,
    period: 30,
  }
}

/** One code of an export with three. */
function part(index: number, names: string[], more: Partial<Found['part']> = {}): Found {
  return {
    entries: names.map(name => item(name)),
    refused: [],
    part: {
      export: 7,
      index,
      count: 3,
      ...more,
    },
  }
}

/** Joins what must fit. */
function join(...found: Found[]): Parts {
  let parts: Parts = []
  for (const one of found) {
    const joined = joinParts(parts, one)
    if (typeof joined === 'string')
      throw new TypeError(joined)
    parts = joined
  }
  return parts
}

const namesIn = (parts: Parts) => foundIn(parts).entries.map(({ name }) => new TextDecoder().decode(name))
const isWiped = ({ entries }: Found) => (entries as CodeItem[]).every(({ secret }) => secret.every(byte => byte === 0))

describe('the parts of an export', () => {
  it('come in any order', () => {
    const two = join(part(2, ['d']), part(0, ['a', 'b']))
    expect(partsOf(two)).toEqual({
      scanned: [1, 3],
      count: 3,
    })
    expect(namesIn(two)).toEqual(['a', 'b', 'd'])

    const all = join(part(2, ['d']), part(0, ['a', 'b']), part(1, ['c']))
    expect(namesIn(all)).toEqual(['a', 'b', 'c', 'd'])
    // The one before is unchanged: a page can still show it.
    expect(partsOf(two)?.scanned).toEqual([1, 3])
  })

  it('count once', () => {
    const parts = join(part(1, ['a']))
    const again = part(1, ['a'])
    expect(joinParts(parts, again)).toBe('repeated')
    expect(isWiped(again)).toBe(true)
    expect(isWiped(foundIn(parts))).toBe(false)
  })

  it.each<[string, Found]>([
    [
      'has another id',
      part(1, ['b'], { export: 8 }),
    ],
    [
      'has another count',
      part(1, ['b'], { count: 4 }),
    ],
    [
      'has the same number and other entries',
      part(0, ['b']),
    ],
    [
      'has the same number and name, and another key',
      {
        ...part(0, []),
        entries: [
          item('a', 'another key'),
        ],
      },
    ],
    [
      'has the same number and one entry more',
      part(0, ['a', 'b']),
    ],
  ])('are of another export if one %s', (_what, other) => {
    const parts = join(part(0, ['a']))
    expect(joinParts(parts, other)).toBe('otherExport')
    expect(isWiped(other)).toBe(true)
    expect(namesIn(parts)).toEqual(['a'])
  })

  it('are as many as the code says, without counting to that', () => {
    const count = 2 ** 31 - 1
    const parts = join(part(count - 1, ['z'], { count }), part(0, ['a'], { count }))
    expect(partsOf(parts)).toEqual({
      scanned: [1, count],
      count,
    })
    expect(namesIn(parts)).toEqual(['a', 'z'])
  })

  it('number what was refused in the whole export', () => {
    const first = part(0, ['a', 'b'])
    const second = part(1, ['c'])
    first.refused.push({ position: 2, name: null, reason: 'counter' })
    second.refused.push({ position: 1, name: null, reason: 'steam' })
    const { refused, part: joined } = foundIn(join(second, first))
    expect(refused).toEqual([
      { position: 2, name: null, reason: 'counter' },
      { position: 4, name: null, reason: 'steam' },
    ])
    expect(joined).toBe(null)
  })

  it('are not anything else', () => {
    expect(partsOf([])).toBe(null)
    expect(() => joinParts([], { entries: [], refused: [], part: null })).toThrow(TypeError)
  })
})
