// Makes from the sheets what `src/index.ts` reads: a file of texts for each language, and the types of the keys and
// their values. A text without a translation is in English there.
import { mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { scanConvert } from 'spreadsheet-i18n'
import { languages } from '../src/languages.ts'
import { parse } from '../src/message.ts'

const folder = path.resolve(import.meta.dirname, '..')
const dist = path.join(folder, 'dist')
// Several of these can run at once, and nobody may read half a file.
const work = path.join(dist, `.${process.pid}`)
mkdirSync(work, { recursive: true })

/** What `t` has to get for this text, as a type. */
function typeOf(key, text) {
  const values = new Map()
  const see = (parts) => {
    for (const part of parts) {
      if (typeof part === 'string')
        continue
      if (part.type === 'tag') {
        see(part.parts)
        continue
      }
      // `t` knows it.
      if (part.name === 'browser')
        continue
      const type = {
        value: 'string | number',
        plural: 'number',
        select: Object.keys(part.forms ?? {}).map(form => form === 'other'
          ? '(string & {})'
          : `'${form}'`).join(' | '),
      }[part.type]
      if (part.type !== 'value' || !values.has(part.name))
        values.set(part.name, type)
      Object.values(part.forms ?? {}).forEach(see)
    }
  }
  try {
    see(parse(text))
  }
  catch (error) {
    throw new Error(`${key}: ${error.message}`)
  }
  return values.size
    ? `{ ${[...values].map(([name, type]) => `${name}: ${type}`).join(', ')} }`
    : 'null'
}

try {
  await scanConvert({
    outDir: work,
    include: '**/*.csv',
    preserveStructure: false,
    failOnError: true,
  }, path.join(folder, 'src/sheets'))

  const read = language => JSON.parse(readFileSync(path.join(work, `${language}.json`), 'utf8'))
  const all = read('en')
  const isOfSite = key => key.startsWith('site.')
  const english = Object.fromEntries(Object.entries(all).filter(([key]) => !isOfSite(key)))
  const ofSite = Object.fromEntries(Object.entries(all).filter(([key]) => isOfSite(key)))
  mkdirSync(path.join(dist, 'site'), { recursive: true })
  mkdirSync(path.join(work, 'site'))
  const write = (name, text) => {
    writeFileSync(path.join(work, name), text)
    renameSync(path.join(work, name), path.join(dist, name))
  }
  for (const language of Object.keys(languages)) {
    let texts = {}
    try {
      texts = read(language)
    }
    catch (error) {
      if (error.code !== 'ENOENT')
        throw error
    }
    const filled = english => JSON.stringify(Object.fromEntries(Object.entries(english).map(([key, text]) => [key, texts[key] || text])))
    write(`${language}.json`, filled(english))
    // Only the website has these. They are plain texts, without values.
    write(`site/${language}.json`, filled(ofSite))
  }
  write('messages.d.ts', `export interface Messages {\n${Object.entries(english).map(([key, text]) => `  '${key}': ${typeOf(key, text)}`).join('\n')}\n}\n`)
}
finally {
  rmSync(work, { recursive: true, force: true })
}
