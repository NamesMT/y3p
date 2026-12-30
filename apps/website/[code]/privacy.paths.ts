import { existsSync } from 'node:fs'
import path from 'node:path'
import { languages } from '@local/locales/languages'

/** Privacy and server exist only in English. Each other language has them at its own address, inside its own menus. */
export default {
  paths: () => Object.keys(languages)
    .filter(code => existsSync(path.join(import.meta.dirname, '..', code)))
    .map(code => ({
      params: { code },
    })),
}
