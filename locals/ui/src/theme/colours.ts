import type { Look } from '../model'

/** Each as `#rrggbb`. Of a theme, for light or for dark. */
export interface Colours {
  background: string
  /** Of what stands on the background, such as cards and fields */
  surface: string
  text: string
  /** Of less important text, and of the edges of fields */
  quiet: string
  /** Only of lines that separate */
  line: string
  /** Of the main button. Never of a text */
  accent: string
  onAccent: string
}

/** Not part of a theme, so that nobody can hide a warning. A theme in which it cannot be read is refused. */
export const WARNINGS: Record<Look, { light: string, dark: string }> = {
  calm: { light: '#b3261e', dark: '#f2b62b' },
  compact: { light: '#a14a00', dark: '#ffb35c' },
  large: { light: '#8a3a00', dark: '#ffc46b' },
}

function luminance(colour: string): number {
  const [red, green, blue] = [1, 3, 5].map((at) => {
    const part = Number.parseInt(colour.slice(at, at + 2), 16) / 255
    return part <= 0.04045
      ? part / 12.92
      : ((part + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * red! + 0.7152 * green! + 0.0722 * blue!
}

/** From 1 to 21, as WCAG counts it. */
export function contrast(one: string, other: string): number {
  const [low, high] = [
    luminance(one),
    luminance(other),
  ].sort((a, b) => a - b)
  return (high! + 0.05) / (low! + 0.05)
}
