import type { Look } from '../model'
import type { Colours } from './colours'
import type { Theme } from './theme'
import { builtInThemes } from './theme'

/** Where the colour controls stand while a look has its own colours. */
export const originalHues: Record<Look, { ground: number, accent: number, strength: number }> = {
  calm: { ground: 50, accent: 47, strength: 1 },
  compact: { ground: 285, accent: 12, strength: 0.4 },
  large: { ground: 180, accent: 12, strength: 1.1 },
}

/** Dark Calm has other hues than light Calm. A control that was not moved leaves both as they are. */
const darkHues: Partial<Record<Look, { ground: number, accent: number }>> = {
  calm: { ground: 260, accent: 85 },
}

/**
 * The colour controls: two hues in degrees, and how strong the colours are, from 0 to 1.5. Each colour keeps the
 * lightness that it has in the look, so that everything can be read with every choice, and the look stays itself:
 * with its original hues and strength, it has its original colours.
 */
export function tintedTheme(look: Look, hues: { ground: number, accent: number }, strength: number): Theme {
  const original = originalHues[look]
  const mix = (colours: Colours, own: { ground: number, accent: number } = original) => Object.fromEntries(Object.entries(colours).map(([name, colour]) => {
    const [lightness, chroma, hue] = oklch(colour)
    const which = name === 'accent'
      ? 'accent'
      : 'ground'
    return [
      name,
      hex(lightness, chroma * strength / original.strength, hues[which] === original[which]
        ? hue
        : hue + hues[which] - own[which]),
    ]
  })) as unknown as Colours
  const { light, dark } = builtInThemes[look]
  return {
    format: 1,
    name: 'My colours',
    look,
    light: mix(light),
    dark: mix(dark, darkHues[look]),
  }
}

/** The lightness, chroma and hue of `#rrggbb` */
export function oklch(colour: string): [lightness: number, chroma: number, hue: number] {
  const [red, green, blue] = [1, 3, 5].map((at) => {
    const part = Number.parseInt(colour.slice(at, at + 2), 16) / 255
    return part <= 0.04045
      ? part / 12.92
      : ((part + 0.055) / 1.055) ** 2.4
  }) as [number, number, number]
  const l = Math.cbrt(0.4122214708 * red + 0.5363325363 * green + 0.0514459929 * blue)
  const m = Math.cbrt(0.2119034982 * red + 0.6806995451 * green + 0.1073969566 * blue)
  const s = Math.cbrt(0.0883024619 * red + 0.2817188376 * green + 0.6299787005 * blue)
  const a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s
  const b = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    Math.hypot(a, b),
    Math.atan2(b, a) / Math.PI * 180,
  ]
}

/** The colour `oklch(lightness chroma hue)`, or with the strongest chroma that a screen can show. */
export function hex(lightness: number, chroma: number, hue: number): string {
  let rgb = linearRgb(lightness, chroma, hue)
  if (!canShow(rgb)) {
    let [low, high] = [0, chroma]
    while (high - low > 0.0001) {
      const middle = (low + high) / 2
      if (canShow(linearRgb(lightness, middle, hue)))
        low = middle
      else
        high = middle
    }
    rgb = linearRgb(lightness, low, hue)
  }
  return `#${rgb.map((part) => {
    const value = part <= 0.0031308
      ? part * 12.92
      : 1.055 * part ** (1 / 2.4) - 0.055
    return Math.round(Math.min(1, Math.max(0, value)) * 255).toString(16).padStart(2, '0')
  }).join('')}`
}

function canShow(rgb: number[]): boolean {
  return rgb.every(part => part > -0.0001 && part < 1.0001)
}

/** With the numbers of https://bottosson.github.io/posts/oklab/ */
function linearRgb(lightness: number, chroma: number, hue: number): number[] {
  const a = chroma * Math.cos(hue / 180 * Math.PI)
  const b = chroma * Math.sin(hue / 180 * Math.PI)
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ]
}
