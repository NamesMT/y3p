import { t } from '@local/locales'
import { contrast } from '../theme/colours'
import { hex } from '../theme/tinted'

/** The seven colours to choose from, those of the drawings. An entry stores only its hue, or none for grey. */
export const hues = [
  {
    name: 'blue',
    hue: 261,
    lightness: 0.563,
    chroma: 0.182,
  },
  {
    name: 'teal',
    hue: 185,
    lightness: 0.537,
    chroma: 0.0925,
  },
  {
    name: 'green',
    hue: 145,
    lightness: 0.5355,
    chroma: 0.128,
  },
  {
    name: 'yellow',
    hue: 87,
    lightness: 0.822,
    chroma: 0.157,
  },
  {
    name: 'orange',
    hue: 42,
    lightness: 0.569,
    chroma: 0.163,
  },
  {
    name: 'red',
    hue: 15,
    lightness: 0.5555,
    chroma: 0.189,
  },
  {
    name: 'purple',
    hue: 306,
    lightness: 0.5375,
    chroma: 0.192,
  },
] as const

const GREY = '#5b6472'

const byHue = [...hues].sort((a, b) => a.hue - b.hue)
const circle = [
  {
    ...byHue.at(-1)!,
    hue: byHue.at(-1)!.hue - 360,
  },
  ...byHue,
  { ...byHue[0]!, hue: byHue[0]!.hue + 360 },
]

/** The colours of an entry's icon, for `:style`. A hue between two of the seven gets a colour between them. */
export function tileColours(hue: number | null): { background: string, color: string } {
  let background = GREY
  if (hue !== null) {
    const next = circle.findIndex(colour => colour.hue > hue)
    const [from, to] = [circle[next - 1]!, circle[next]!]
    const part = (hue - from.hue) / (to.hue - from.hue)
    const between = (a: number, b: number) => a + (b - a) * part
    background = hex(between(from.lightness, to.lightness), between(from.chroma, to.chroma), hue)
  }
  // One of the two always has at least 4.5:1.
  return {
    background,
    color: contrast(background, '#ffffff') >= 4.5
      ? '#ffffff'
      : '#000000',
  }
}

/** What the user calls it. Between two of the seven, the name of the nearer one. */
export function hueName(hue: number | null): string {
  if (hue === null)
    return t('symbols.grey')
  const far = (colour: { hue: number }) => Math.abs(colour.hue - hue)
  const nearest = circle.reduce((one, other) => far(other) < far(one)
    ? other
    : one)
  return far(nearest)
    ? t('symbols.close', { colour: nearest.name })
    : t(`symbols.${nearest.name}`)
}

/** The colour that a new entry gets from its name. */
export function hueOf(name: string): number {
  let sum = 0
  for (const character of name.trim().toLowerCase())
    sum = (sum * 31 + character.codePointAt(0)!) % 1_000_003
  return hues[sum % hues.length]!.hue
}
