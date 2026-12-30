import type { Colours } from './colours'
import type { Theme } from './theme'
import { contrast, WARNINGS } from './colours'
import { builtInThemes } from './theme'

type Ink = 'text' | 'quiet' | 'warning' | 'onAccent'

/** Why a theme file was refused. A `key` such as `light.text` says where, and can be any text of the file. */
export type ThemeError
  /** Over 16 KB */
  = | { rule: 'size' }
    | { rule: 'json' }
  /** Not a theme, or one for a later version */
    | { rule: 'format' }
  /** A key that no theme has */
    | { rule: 'key', key: string }
    | { rule: 'colour', key: string }
    | { rule: 'limit', key: 'name' | 'look' | 'corners' | 'rowSpacing' }
  /** Below 4.5:1 */
    | { rule: 'contrast', mode: 'light' | 'dark', colour: Ink, ground: 'background' | 'surface' | 'accent' }

const MAX_BYTES = 16 * 1024

const KEYS = [
  'format',
  'name',
  'look',
  'light',
  'dark',
  'corners',
  'rowSpacing',
]
const COLOURS = Object.keys(builtInThemes.calm.light) as (keyof Colours)[]

/** What stands on what. It covers the edges of fields too, which are `quiet` and need only 3:1. */
const PAIRS: [Ink, 'background' | 'surface' | 'accent'][] = [
  ['text', 'background'],
  ['text', 'surface'],
  ['quiet', 'background'],
  ['quiet', 'surface'],
  ['warning', 'background'],
  ['warning', 'surface'],
  ['onAccent', 'accent'],
]

/** Reads a theme file, which anybody can have made. Never throws. */
export function readTheme(text: string): { theme: Theme } | { error: ThemeError } {
  if (new TextEncoder().encode(text).length > MAX_BYTES) {
    return {
      error: { rule: 'size' },
    }
  }
  let file: unknown
  try {
    file = JSON.parse(text)
  }
  catch {}
  if (!isObject(file)) {
    return {
      error: { rule: 'json' },
    }
  }
  const error = mistake(file)
  return error
    ? { error }
    : { theme: file as unknown as Theme }
}

export function writeTheme(theme: Theme): string {
  return `${JSON.stringify(theme, null, 2)}\n`
}

function isObject(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function mistake(file: Record<string, unknown>): ThemeError | undefined {
  // First, because a later format may have other keys.
  if (file.format !== 1)
    return { rule: 'format' }
  const unknown = unknownKey(file, KEYS)
  if (unknown !== undefined)
    return { rule: 'key', key: unknown }

  const { name, look, corners, rowSpacing } = file as Partial<Theme>
  if (typeof name !== 'string' || !/^\P{Cc}{1,60}$/u.test(name) || !name.trim())
    return { rule: 'limit', key: 'name' }
  if (typeof look !== 'string' || !Object.hasOwn(builtInThemes, look))
    return { rule: 'limit', key: 'look' }
  if (!isWithin(corners, 0, 20))
    return { rule: 'limit', key: 'corners' }
  if (!isWithin(rowSpacing, 0.75, 1.5))
    return { rule: 'limit', key: 'rowSpacing' }

  for (const mode of ['light', 'dark'] as const) {
    const colours = isObject(file[mode])
      ? file[mode]
      : {}
    const unknown = unknownKey(colours, COLOURS)
    if (unknown !== undefined)
      return { rule: 'key', key: `${mode}.${unknown}` }
    const wrong = COLOURS.find(key => !isColour(colours[key]))
    if (wrong)
      return { rule: 'colour', key: `${mode}.${wrong}` }
    const all = { ...colours as unknown as Colours, warning: WARNINGS[look][mode] }
    for (const [colour, ground] of PAIRS) {
      if (contrast(all[colour], all[ground]) < 4.5) {
        return {
          rule: 'contrast',
          mode,
          colour,
          ground,
        }
      }
    }
  }
}

function unknownKey(value: object, known: string[]): string | undefined {
  // It is shown to the user, so not all 16 KB of it.
  return Object.keys(value).find(key => !known.includes(key))?.slice(0, 60)
}

function isWithin(value: unknown, min: number, max: number): boolean {
  return value === undefined || (typeof value === 'number' && value >= min && value <= max)
}

function isColour(value: unknown): boolean {
  return typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value)
}
