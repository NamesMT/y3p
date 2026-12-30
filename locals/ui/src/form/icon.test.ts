import { expect, it } from 'vitest'
import { iconText } from './icon'

it.each([
  ['', null],
  ['  ', null],
  ['G', 'G'],
  ['GHI', 'GH'],
  ['🏦', '🏦'],
  // One character for a reader, but seven for JavaScript
  ['👨‍👩‍👧‍👦x', '👨‍👩‍👧‍👦x'],
  [
    'é́'.normalize('NFD'),
    'é́'.normalize('NFD'),
  ],
])('takes one or two characters from "%s"', (text, icon) => {
  expect(iconText(text)).toBe(icon)
})

it('keeps an icon within the 64 bytes of the format', () => {
  const long = `e${'\u0301'.repeat(100)}`
  expect(iconText(long)).toBeNull()
  expect(iconText(`G${long}`)).toBe('G')
})
