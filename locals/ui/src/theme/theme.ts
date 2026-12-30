import type { Look } from '../model'
import type { Colours } from './colours'
import { WARNINGS } from './colours'

/** What a theme file holds, and nothing else: no CSS and no addresses. */
export interface Theme {
  format: 1
  /** 1 to 60 characters */
  name: string
  look: Look
  light: Colours
  dark: Colours
  /** In px, 0 to 20, instead of the corners of the look */
  corners?: number
  /** 0.75 to 1.5 times the height of a row in the look */
  rowSpacing?: number
}

export const builtInThemes: Record<Look, Theme> = {
  calm: {
    format: 1,
    name: 'Calm',
    look: 'calm',
    light: {
      background: '#fbf1ea',
      surface: '#ffffff',
      text: '#3a231a',
      quiet: '#755648',
      line: '#ecd6c9',
      accent: '#e9a27e',
      onAccent: '#3a1d10',
    },
    dark: {
      background: '#17233a',
      surface: '#22324f',
      text: '#e8effa',
      quiet: '#a8b7d1',
      line: '#3a4c6e',
      accent: '#f2b62b',
      onAccent: '#17233a',
    },
  },
  compact: {
    format: 1,
    name: 'Compact',
    look: 'compact',
    light: {
      background: '#ffffff',
      surface: '#f0f0f6',
      text: '#16161d',
      quiet: '#565666',
      line: '#cfcfdb',
      accent: '#b3123f',
      onAccent: '#ffffff',
    },
    dark: {
      background: '#1c1c24',
      surface: '#292934',
      text: '#ececf2',
      quiet: '#ababbb',
      line: '#444454',
      accent: '#ff7a9c',
      onAccent: '#1c1c24',
    },
  },
  large: {
    format: 1,
    name: 'Large',
    look: 'large',
    light: {
      background: '#e2f3ec',
      surface: '#cbe6db',
      text: '#08302f',
      quiet: '#2b5a54',
      line: '#94c3b3',
      accent: '#a3264b',
      onAccent: '#ffffff',
    },
    dark: {
      background: '#0c3b3a',
      surface: '#15504d',
      text: '#f0fbf6',
      quiet: '#b3d9cf',
      line: '#34726c',
      accent: '#ffb3c1',
      onAccent: '#0c3b3a',
    },
  },
}

/** The names that shadcn gives the colours, and with them UnoCSS. */
const variables: Record<keyof Colours, string> = {
  background: '--background',
  surface: '--card',
  text: '--foreground',
  quiet: '--muted-foreground',
  line: '--border',
  accent: '--primary',
  onAccent: '--primary-foreground',
}

/**
 * Draws a theme on `<html>`, or on an element that previews it. The `look-*:` classes work on what is inside
 * the element, not on itself. Call it before the page is drawn: without it, there are no colours or sizes.
 */
export function applyTheme(root: HTMLElement, theme: Theme, mode: 'light' | 'dark' | 'system'): void {
  // The numbers of the look are in `looks.css`.
  root.dataset.look = theme.look
  // Also for what Chrome draws itself. `light-dark()` follows it.
  root.style.colorScheme = mode === 'system'
    ? 'light dark'
    : mode
  const set = (name: string, light: string, dark: string) => root.style.setProperty(name, `light-dark(${light}, ${dark})`)
  for (const [colour, name] of Object.entries(variables) as [keyof Colours, string][])
    set(name, theme.light[colour], theme.dark[colour])
  const { light, dark } = WARNINGS[theme.look]
  set('--warning', light, dark)

  // An empty text gives back the number of the look.
  root.style.setProperty('--radius', theme.corners === undefined
    ? ''
    : `${theme.corners}px`)
  root.style.setProperty('--row-spacing', String(theme.rowSpacing ?? ''))
}
