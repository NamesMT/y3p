import type { LookChoice } from '../model'
import { expect, it } from 'vitest'
import { builtInThemes, readTheme, tintedTheme, writeTheme } from '../theme'
import { themeOf } from './look'

const choice = (colours: LookChoice['colours']): LookChoice => ({ look: 'calm', mode: 'dark', colours })

it('has the colours of the look, of the controls, or of a file', () => {
  expect(themeOf(choice(null))).toBe(builtInThemes.calm)
  expect(themeOf(choice(null), 'large')).toBe(builtInThemes.large)

  const hues = { ground: 10, accent: 200, strength: 0.5 }
  expect(themeOf(choice(hues))).toEqual(tintedTheme('calm', hues, 0.5))
  expect(themeOf(choice(hues), 'compact')).toEqual(tintedTheme('compact', hues, 0.5))

  const own = { ...builtInThemes.calm, name: 'Forest', corners: 0 }
  expect(themeOf(choice(own))).toBe(own)
  expect(themeOf(choice(own), 'large')).toBe(builtInThemes.large)
})

it('can be saved and opened again', () => {
  const theme = themeOf(choice({ ground: 10, accent: 200, strength: 1.5 }))
  expect(readTheme(writeTheme(theme))).toEqual({ theme })
})
