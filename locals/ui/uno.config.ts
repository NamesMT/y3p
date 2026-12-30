import type { UserConfig } from '@unocss/core'
import type { Theme } from '@unocss/preset-wind4'
import path from 'node:path'
import { presetWind4 } from '@unocss/preset-wind4'
import transformerVariantGroup from '@unocss/transformer-variant-group'

/** The colours, as `applyTheme` sets them. */
const colours = [
  'background',
  'foreground',
  'card',
  'muted-foreground',
  'border',
  'input',
  'primary',
  'primary-foreground',
  'warning',
]

/** What differs between the looks, or in a theme. The numbers are in `looks.css`. */
const numbers = {
  spacing: {
    ctl: 'var(--ctl)',
    edge: 'var(--edge)',
    row: 'var(--row)',
    rowgap: 'var(--row-gap)',
    tile: 'var(--tile)',
  },
  radius: { ctl: 'var(--radius)', item: 'calc(var(--radius) * 0.7)' },
  text: {
    small: { fontSize: 'var(--text-small)' },
    title: { fontSize: 'calc(var(--text) + 0.5rem)' },
  },
}

/** UnoCSS makes variables of them on `:root`. A look inside another one needs its own. */
function onEveryLook(): string {
  const variables = (values: object, name: string): string[] => Object.entries(values).flatMap(([key, value]) =>
    typeof value === 'string'
      ? `${name}-${key}: ${value};`
      : variables(value, `${name}-${key}`))
  return `[data-look] { ${variables(numbers, '-').join(' ')} }`
}

const own = ['src', 'dev'].map(folder => path.join(import.meta.dirname, folder))

/** The settings of UnoCSS. An app gives the folders, as absolute paths, in which it has classes itself. */
export function unoConfig(...folders: string[]): UserConfig<Theme> {
  return {
    outputToCssLayers: true,
    // Without this, the development server of an app does not notice a change here.
    configDeps: [import.meta.filename],
    theme: {
      colors: Object.fromEntries(colours.map(name => [name, `var(--${name})`])),
      ...numbers,
      spacing: { DEFAULT: '4px', ...numbers.spacing },
    },
    preflights: [
      { layer: 'theme', getCSS: onEveryLook },
    ],
    variants: [
      {
        // `look-large:flex-col`: only inside of that look. It asks the nearest one, as looks can be nested.
        name: 'look',
        match(matcher) {
          const [prefix, look] = /^look-(calm|compact|large):/.exec(matcher) ?? []
          if (!prefix)
            return matcher
          return {
            matcher: matcher.slice(prefix.length),
            handle: (input, next) => next({
              ...input,
              parent: `${input.parent
                ? `${input.parent} $$ `
                : ''}@container style(--look: ${look})`,
            }),
          }
        },
        multiPass: true,
      },
    ],
    rules: [
      // One-time codes
      [
        'text-code',
        {
          'font-size': 'var(--code-size)',
          'font-weight': 'var(--code-weight)',
          'letter-spacing': 'var(--code-tracking)',
        },
      ],
      // `show` and `hide` are in `main.css`.
      [
        'animate-show',
        { animation: 'show 0.15s ease-out' },
      ],
      [
        'animate-hide',
        { animation: 'hide 0.1s ease-in forwards' },
      ],
      [
        'shadow-float',
        { 'box-shadow': '0 8px 24px rgb(0 0 0 / 0.27)' },
      ],
    ],
    presets: [
      presetWind4({
        preflights: { reset: false },
      }),
    ],
    transformers: [
      transformerVariantGroup({
        separators: [':'],
      }),
    ],
    content: {
      pipeline: {
        // Also `.ts` files: by itself, UnoCSS leaves them out without a word.
        include: [
          ...own,
          ...folders,
        ].map(folder => `${folder}/**/*.{vue,ts}`),
      },
    },
  }
}

export default unoConfig()
