// The few texts that Chrome shows itself: it takes them from `_locales`, in its own language.
import { globSync, readFileSync } from 'node:fs'
import path from 'node:path'

const folder = path.resolve(import.meta.dirname, '../../../locals/locales/dist')

/** What the manifest and `chrome.i18n` call them. The limits are those of the store. */
const texts = {
  name: ['chrome.name', 75],
  description: ['chrome.description', 132],
  fill: ['chrome.fill', Infinity],
  shortcut: ['chrome.shortcut', Infinity],
  // For the bar in a page: see `src/fill/save.ts`.
  saveLogin: ['chrome.saveLogin', Infinity],
  save: ['common.save', Infinity],
  notNow: ['common.notNow', Infinity],
}

export function chromeTexts() {
  return globSync('*.json', { cwd: folder }).sort().map((file) => {
    const language = JSON.parse(readFileSync(path.join(folder, file), 'utf8'))
    const messages = Object.fromEntries(Object.entries(texts).map(([name, [key, limit]]) => {
      const message = language[key]
      if (!message || message.length > limit)
        throw new Error(`${file}: "${key}" has ${message?.length ?? 0} characters, and may have 1 to ${limit}.`)
      return [
        name,
        { message },
      ]
    }))
    return {
      relativeDest: `_locales/${path.parse(file).name.replace('-', '_')}/messages.json`,
      contents: `${JSON.stringify(messages, null, 2)}\n`,
    }
  })
}
