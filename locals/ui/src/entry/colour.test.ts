import { expect, it } from 'vitest'
import { contrast } from '../theme/colours'
import { hueName, hueOf, hues, tileColours } from './colour'

/** How far two colours are apart, at most, in any of red, green and blue. */
function distance(one: string, other: string): number {
  return Math.max(...[1, 3, 5].map(at =>
    Math.abs(Number.parseInt(one.slice(at, at + 2), 16) - Number.parseInt(other.slice(at, at + 2), 16))))
}

it('has the colours of the drawings', () => {
  const drawn = [
    '#2f6fde',
    '#0b7f75',
    '#35803a',
    '#f0bd2d',
    '#c24d12',
    '#c92f4f',
    '#8a45c4',
  ]
  expect(hues.map(({ hue }, i) => distance(tileColours(hue).background, drawn[i]!)).every(far => far <= 6)).toBe(true)
  expect(tileColours(null)).toEqual({ background: '#5b6472', color: '#ffffff' })
})

it('can be read in every hue, without a jump between two', () => {
  for (let hue = 0; hue < 360; hue++) {
    const { background, color } = tileColours(hue)
    expect(contrast(background, color), String(hue)).toBeGreaterThanOrEqual(4.5)
    expect(distance(background, tileColours((hue + 1) % 360).background), String(hue)).toBeLessThan(16)
  }
})

it('gives a new entry one of the seven, always the same for a name', () => {
  const names = Array.from({ length: 700 }, (_, i) => `Entry ${i}`)
  const counts = hues.map(({ hue }) => names.filter(name => hueOf(name) === hue).length)
  expect(counts.reduce((a, b) => a + b)).toBe(700)
  expect(Math.min(...counts)).toBeGreaterThan(60)
  expect(hueOf('GitHub ')).toBe(hueOf('github'))
})

it.each([
  [null, 'Grey'],
  [261, 'Blue'],
  [30, 'Close to orange'],
  [210, 'Close to teal'],
  // Around the end of the circle
  [359, 'Close to red'],
  [0, 'Close to red'],
])('calls %s "%s"', (hue, name) => {
  expect(hueName(hue)).toBe(name)
})
