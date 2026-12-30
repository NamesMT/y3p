import type { Theme } from './index'
import { describe, expect, expectTypeOf, it } from 'vitest'
import { contrast, WARNINGS } from './colours'
import { builtInThemes, originalHues, readTheme, tintedTheme, writeTheme } from './index'
import { hex, oklch } from './tinted'

const looks = ['calm', 'compact', 'large'] as const
const modes = ['light', 'dark'] as const

/** Each text on each ground that it can stand on. Text on the ground is also the focus ring. */
function contrasts({ look, ...theme }: Theme): number[] {
  return modes.flatMap((mode) => {
    const { background, surface, text, quiet, accent, onAccent } = theme[mode]
    return [
      ...[background, surface].flatMap(ground => [text, quiet, WARNINGS[look][mode]].map(colour => contrast(colour, ground))),
      contrast(onAccent, accent),
    ]
  })
}

it('measures contrast as WCAG does', () => {
  expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 10)
  expect(contrast('#ffffff', '#767676')).toBeCloseTo(4.54, 2)
  expect(contrast('#777777', '#FFFFFF')).toBeCloseTo(4.48, 2)
})

describe.each(looks)('the theme %s', (look) => {
  const theme = builtInThemes[look]

  it('can be read', () => {
    expect(theme.look).toBe(look)
    expect(Math.min(...contrasts(theme))).toBeGreaterThanOrEqual(4.5)
  })

  it('can be saved and opened again', () => {
    expect(readTheme(writeTheme(theme))).toEqual({ theme })
    const changed: Theme = {
      ...theme,
      name: 'Bản của tôi 🌊',
      corners: 0,
      rowSpacing: 1.5,
    }
    expect(readTheme(writeTheme(changed))).toEqual({ theme: changed })
  })
})

describe('the colour controls', () => {
  it.each(looks)('give %s colours that can be read, over their whole range', (look) => {
    const range = (end: number, step: number) => Array.from({ length: Math.floor(end / step) + 1 }, (_, i) => i * step)
    let lowest = 21
    for (const strength of range(1.5, 0.1)) {
      // The accent stands only under its text, which has the hue of the ground.
      const accents = modes.map(() => [] as string[])
      const texts = modes.map(() => [] as string[])
      for (const hue of range(360, 2)) {
        const theme = tintedTheme(look, { ground: hue, accent: hue }, strength)
        lowest = Math.min(lowest, ...contrasts(theme))
        modes.forEach((mode, i) => {
          accents[i]!.push(theme[mode].accent)
          texts[i]!.push(theme[mode].onAccent)
        })
      }
      modes.forEach((_, i) => {
        for (const text of new Set(texts[i]))
          lowest = Math.min(lowest, ...Array.from(new Set(accents[i]), accent => contrast(text, accent)))
      })
    }
    expect(lowest).toBeGreaterThanOrEqual(4.5)
  // Much to calculate, and other checks can use all cores at the same time.
  }, 30_000)

  it.each(looks)('start with the colours of %s', (look) => {
    const { ground, accent, strength } = originalHues[look]
    const tinted = tintedTheme(look, { ground, accent }, strength)
    expect([tinted.light, tinted.dark]).toEqual([builtInThemes[look].light, builtInThemes[look].dark])
    expect(readTheme(writeTheme(tinted))).toEqual({ theme: tinted })
  })

  it('change the hues, and never the lightness', () => {
    const { light } = tintedTheme('large', { ground: 60, accent: 300 }, 1.1)
    // The panels stay darker than the page, in the new colour, and the button stays dark.
    for (const [colour, original] of [
      [light.surface, builtInThemes.large.light.surface],
      [light.accent, builtInThemes.large.light.accent],
    ] as const) {
      expect(colour).not.toBe(original)
      expect(oklch(colour)[0]).toBeCloseTo(oklch(original)[0], 1)
    }
    // Light and dark Calm have different hues, until the user chooses one for both.
    const green = tintedTheme('calm', { ground: 150, accent: 47 }, 1)
    expect([green.light, green.dark].map(({ background }) => Math.round(oklch(background)[2] / 20))).toEqual([8, 8])
    expect(green.dark.accent).toBe(builtInThemes.calm.dark.accent)
    // Without colour, both hues are the same grey.
    expect(tintedTheme('calm', { ground: 20, accent: 90 }, 0)).toEqual(tintedTheme('calm', { ground: 200, accent: 300 }, 0))
    expect(tintedTheme('calm', { ground: 20, accent: 90 }, 0).light.background).toMatch(/^#(..)\1\1$/)
  })

  it('reads the colours that Chrome draws', () => {
    // `oklch(0.955 0.022 260)`
    expect(hex(0.955, 0.022, 260)).toBe('#e8f1ff')
    const [lightness, chroma, hue] = oklch('#e8f1ff')
    expect(hex(lightness, chroma, hue)).toBe('#e8f1ff')
  })
})

describe('a theme file', () => {
  const calm = JSON.parse(writeTheme(builtInThemes.calm))
  const file = (changes: object) => JSON.stringify({
    ...calm,
    ...changes,
  })
  const light = (changes: object) => file({
    light: {
      ...calm.light,
      ...changes,
    },
  })

  it.each<[string, string, object]>([
    [
      'nothing',
      '',
      { rule: 'json' },
    ],
    [
      'half a file',
      file({}).slice(0, -1),
      { rule: 'json' },
    ],
    [
      'a script',
      'alert(1)',
      { rule: 'json' },
    ],
    [
      'null',
      'null',
      { rule: 'json' },
    ],
    [
      'a list',
      '[]',
      { rule: 'json' },
    ],
    [
      'a text',
      '"calm"',
      { rule: 'json' },
    ],
    [
      'a deep nest',
      '['.repeat(16_000),
      { rule: 'json' },
    ],
    [
      'more than 16 KB',
      file({}) + ' '.repeat(16_384),
      { rule: 'size' },
    ],
    [
      'more than 16 KB in few characters',
      file({
        name: 'ế'.repeat(5500),
      }),
      { rule: 'size' },
    ],
    [
      'a later format, whatever else it has',
      file({ format: 2, font: 'Comic' }),
      { rule: 'format' },
    ],
    [
      'a format that is a text',
      file({ format: '1' }),
      { rule: 'format' },
    ],
    [
      'no format',
      '{}',
      { rule: 'format' },
    ],
    [
      'CSS',
      file({ css: '* { display: none }' }),
      { rule: 'key', key: 'css' },
    ],
    [
      'a font',
      file({ font: 'Arial' }),
      { rule: 'key', key: 'font' },
    ],
    [
      'a warning colour',
      light({ warning: '#ffffff' }),
      { rule: 'key', key: 'light.warning' },
    ],
    [
      'a prototype',
      file({}).replace('{', '{"__proto__":{"look":"calm"},'),
      { rule: 'key', key: '__proto__' },
    ],
    [
      'a long key',
      file({ ['x'.repeat(9000)]: 1 }),
      {
        rule: 'key',
        key: 'x'.repeat(60),
      },
    ],
    [
      'an unknown look',
      file({ look: 'tiny' }),
      { rule: 'limit', key: 'look' },
    ],
    [
      'a look of every object',
      file({ look: 'constructor' }),
      { rule: 'limit', key: 'look' },
    ],
    [
      'an empty name',
      file({ name: '' }),
      { rule: 'limit', key: 'name' },
    ],
    [
      'a name of spaces',
      file({ name: ' \u3000' }),
      { rule: 'limit', key: 'name' },
    ],
    [
      'a name of two lines',
      file({ name: 'Calm\nIs safe' }),
      { rule: 'limit', key: 'name' },
    ],
    [
      'a name of 61 characters',
      file({
        name: '🌊'.repeat(61),
      }),
      { rule: 'limit', key: 'name' },
    ],
    [
      'a name that is a list',
      file({
        name: ['Calm'],
      }),
      { rule: 'limit', key: 'name' },
    ],
    [
      'corners below 0',
      file({ corners: -1 }),
      { rule: 'limit', key: 'corners' },
    ],
    [
      'corners over 20',
      file({ corners: 20.5 }),
      { rule: 'limit', key: 'corners' },
    ],
    [
      'corners with a unit',
      file({ corners: '4px' }),
      { rule: 'limit', key: 'corners' },
    ],
    [
      'corners without a value',
      file({ corners: null }),
      { rule: 'limit', key: 'corners' },
    ],
    [
      'endless corners',
      file({ corners: 5 }).replace('"corners":5', '"corners":1e999'),
      { rule: 'limit', key: 'corners' },
    ],
    [
      'rows too near',
      file({ rowSpacing: 0.7 }),
      { rule: 'limit', key: 'rowSpacing' },
    ],
    [
      'rows too far apart',
      file({ rowSpacing: 1.6 }),
      { rule: 'limit', key: 'rowSpacing' },
    ],
    [
      'no dark colours',
      file({ dark: undefined }),
      { rule: 'colour', key: 'dark.background' },
    ],
    [
      'a text for the light colours',
      file({ light: '#ffffff' }),
      { rule: 'colour', key: 'light.background' },
    ],
    [
      'a named colour',
      light({ line: 'red' }),
      { rule: 'colour', key: 'light.line' },
    ],
    [
      'a colour that can be seen through',
      light({ text: '#1a2a4a00' }),
      { rule: 'colour', key: 'light.text' },
    ],
    [
      'an address',
      light({ accent: 'url(https://example.com)' }),
      { rule: 'colour', key: 'light.accent' },
    ],
    [
      'a colour with more behind it',
      light({ accent: '#f2b62b\n' }),
      { rule: 'colour', key: 'light.accent' },
    ],
    [
      'hidden text',
      light({ text: '#e9f0f8' }),
      {
        rule: 'contrast',
        mode: 'light',
        colour: 'text',
        ground: 'background',
      },
    ],
    [
      'faint text and field edges',
      light({ quiet: '#8a93a3' }),
      {
        rule: 'contrast',
        mode: 'light',
        colour: 'quiet',
        ground: 'background',
      },
    ],
    [
      'a faint text on a button',
      light({ onAccent: '#ffffff' }),
      {
        rule: 'contrast',
        mode: 'light',
        colour: 'onAccent',
        ground: 'accent',
      },
    ],
    [
      'a ground that hides warnings',
      file({
        dark: {
          ...calm.dark,
          surface: '#8a5a00',
          text: '#ffffff',
          quiet: '#ffffff',
        },
      }),
      {
        rule: 'contrast',
        mode: 'dark',
        colour: 'warning',
        ground: 'surface',
      },
    ],
  ])('is refused with %s', (_, text, error) => {
    expect(readTheme(text)).toEqual({ error })
  })

  it('may have everything at its limit, and capitals', () => {
    const theme = {
      ...calm,
      name: '🌊'.repeat(60),
      corners: 20,
      rowSpacing: 0.75,
      light: { ...calm.light, surface: '#FFFFFF' },
    }
    expect(readTheme(JSON.stringify(theme))).toEqual({ theme })
    expect(readTheme(file({}).padEnd(16_384))).toEqual({ theme: calm })
  })

  it('has the types that the settings need', () => {
    expectTypeOf(readTheme).returns.toExtend<{ theme: Theme } | { error: { rule: string } }>()
  })
})
