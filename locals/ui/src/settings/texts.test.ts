import { expect, it } from 'vitest'
import { builtInThemes, readTheme } from '../theme'
import { themeErrorText } from './texts'

const { calm } = builtInThemes

it.each([
  [
    'x'.repeat(17_000),
    'It is larger than 16 KB, so it is no theme.',
  ],
  ['{', 'It is no theme, or it is damaged.'],
  [
    { ...calm, format: 2 },
    'It is no theme of y3p, or it was made for a newer version.',
  ],
  [
    { ...calm, css: 'x' },
    'It has “\u2068css\u2069”, which no theme can have.',
  ],
  [
    {
      ...calm,
      light: { ...calm.light, line: 'red' },
    },
    '“\u2068light.line\u2069” is missing, or is no colour such as #1a2a4a.',
  ],
  [
    { ...calm, name: '' },
    'Its name must have 1 to 60 characters.',
  ],
  [
    { ...calm, look: 'wide' },
    'Its look must be calm, compact or large.',
  ],
  [
    { ...calm, corners: 21 },
    'Its corners must be a number from 0 to 20.',
  ],
  [
    { ...calm, rowSpacing: 2 },
    'Its row spacing must be a number from 0.75 to 1.5.',
  ],
  [
    {
      ...calm,
      dark: { ...calm.dark, quiet: calm.dark.surface },
    },
    'In its dark version, the quiet text on the background is hard to read: the contrast is below 4.5 to 1.',
  ],
  [
    {
      ...calm,
      light: { ...calm.light, onAccent: '#ffffff' },
    },
    'In its light version, the text on the main button is hard to read: the contrast is below 4.5 to 1.',
  ],
])('says why %j is refused', (file, text) => {
  const read = readTheme(typeof file === 'string'
    ? file
    : JSON.stringify(file))
  expect('error' in read && themeErrorText(read.error)).toBe(text)
})
