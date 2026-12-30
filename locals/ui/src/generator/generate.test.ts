import { describe, expect, it } from 'vitest'
import { generate, kinds } from './generate'
import { randomBelow } from './random'
import { words } from './words'

const all = {
  lower: true,
  upper: true,
  digits: true,
  symbols: true,
}
const none = {
  lower: false,
  upper: false,
  digits: false,
  symbols: false,
}

/** The same numbers in every run, spread evenly enough for these tests. */
function fixed(seed = 1): (limit: number) => number {
  return (limit) => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
    return Math.floor(seed / 2 ** 32 * limit)
  }
}
const has = (text: string, characters: string) => Array.from(text).some(character => characters.includes(character))

describe('characters', () => {
  it('have every length, and every chosen kind', () => {
    const random = fixed()
    for (let length = 8; length <= 64; length++) {
      for (let i = 0; i < 50; i++) {
        const text = generate({ kind: 'characters', length, ...all }, random)
        expect(text).toHaveLength(length)
        for (const characters of Object.values(kinds))
          expect(has(text, characters), text).toBe(true)
      }
    }
  })

  it.each(['lower', 'upper', 'digits', 'symbols'] as const)('are only of the chosen kind: %s', (kind) => {
    const text = generate({
      kind: 'characters',
      length: 64,
      ...none,
      [kind]: true,
    }, fixed())
    expect(Array.from(text).every(character => kinds[kind].includes(character))).toBe(true)
  })

  it.each([
    [
      'the lowest',
      () => 0,
    ],
    [
      'the highest',
      (limit: number) => limit - 1,
    ],
  ])('come to an end also with only %s numbers', (_, random) => {
    const text = generate({ kind: 'characters', length: 8, ...all }, random)
    expect(text).toHaveLength(8)
    expect(Object.values(kinds).every(characters => has(text, characters))).toBe(true)
  })

  it('cannot be made of nothing', () => {
    expect(() => generate({ kind: 'characters', length: 20, ...none }, fixed())).toThrow(RangeError)
  })

  it('leave out what looks alike, and repeat nothing', () => {
    const joined = Object.values(kinds).join('')
    expect(joined).not.toMatch(/[lIO01|]/)
    expect(new Set(joined).size).toBe(joined.length)
  })

  it('are spread evenly over their kind, and the kinds over all places', () => {
    const random = fixed(7)
    const counts = new Map<string, number>()
    const digitsAt = Array.from<number>({ length: 10 }).fill(0)
    for (let i = 0; i < 100_000; i++) {
      const text = generate({ kind: 'characters', length: 10, ...all }, random)
      for (const [place, character] of Array.from(text).entries()) {
        counts.set(character, (counts.get(character) ?? 0) + 1)
        if (kinds.digits.includes(character))
          digitsAt[place]!++
      }
    }
    const inKinds = Object.values(kinds).map(kind => Array.from(kind, character => counts.get(character)!))
    for (const group of [...inKinds, digitsAt]) {
      const mean = group.reduce((sum, count) => sum + count) / group.length
      for (const count of group)
        expect(Math.abs(count - mean)).toBeLessThan(5 * Math.sqrt(mean))
    }
  })
})

describe('words', () => {
  it('are the 7,776 of the list', () => {
    expect(words).toHaveLength(7776)
    expect(new Set(words).size).toBe(7776)
    expect(words[0]).toBe('abacus')
    expect(words.at(-1)).toBe('zoom')
    expect(words.every(word => /^[a-z-]{3,9}$/.test(word))).toBe(true)
  })

  it('are joined with a hyphen, as many as asked for', () => {
    expect(generate({ kind: 'words', count: 4 }, () => 0)).toBe('abacus-abacus-abacus-abacus')
    let next = 0
    expect(generate({ kind: 'words', count: 10 }, () => next++)).toBe(words.slice(0, 10).join('-'))
  })

  it('are spread evenly', () => {
    const random = fixed(3)
    const counts = new Map<string, number>()
    for (let i = 0; i < 100_000; i++) {
      const word = generate({ kind: 'words', count: 1 }, random)
      counts.set(word, (counts.get(word) ?? 0) + 1)
    }
    const mean = 100_000 / 7776
    expect(counts.size).toBeGreaterThan(7770)
    expect(Math.max(...counts.values())).toBeLessThan(mean + 8 * Math.sqrt(mean))
  })
})

it('draws random numbers below a limit, each equally likely', () => {
  const counts = Array.from<number>({ length: 6 }).fill(0)
  for (let i = 0; i < 60_000; i++)
    counts[randomBelow(6)]!++
  for (const count of counts)
    expect(Math.abs(count - 10_000)).toBeLessThan(600)
  expect(randomBelow(1)).toBe(0)
})
