import type { ThemeError } from '../theme'
import { t } from '@local/locales'
import { isolated } from '../lib/texts'

/** Why a theme file was refused. */
export function themeErrorText(error: ThemeError): string {
  switch (error.rule) {
    case 'size':
      return t('look.tooLarge')
    case 'json':
      return t('look.damaged')
    case 'format':
      return t('look.foreign')
    case 'key':
      return t('look.unknownKey', {
        key: isolated(error.key),
      })
    case 'colour':
      return t('look.noColour', {
        key: isolated(error.key),
      })
    case 'limit':
      return t(({
        name: 'look.wrongName',
        look: 'look.wrongLook',
        corners: 'look.wrongCorners',
        rowSpacing: 'look.wrongSpacing',
      } as const)[error.key])
    case 'contrast':
      return t('look.contrast', { mode: error.mode, ink: error.colour, ground: error.ground })
  }
}
