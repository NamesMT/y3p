import type { Look, LookChoice } from '../model'
import type { Theme } from '../theme'
import { builtInThemes, tintedTheme } from '../theme'

/** The theme of a choice. Another `look` than the chosen one is for its preview. */
export function themeOf({ look: chosen, colours }: LookChoice, look: Look = chosen): Theme {
  if (!colours)
    return builtInThemes[look]
  if (!('format' in colours))
    return tintedTheme(look, colours, colours.strength)
  // A theme file is made for one look.
  return colours.look === look
    ? colours
    : builtInThemes[look]
}
