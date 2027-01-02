#!/usr/bin/env node
/**
 * Gives the app its words in all languages, from the sheets of `locals/locales`: `assets/texts` for Dart, and resources
 * for Android in the folder that is given. Only what the code uses. `build.gradle.kts` runs it before each build.
 *
 * In Dart, each key is written as a whole, as in `t('trash.title')`. Kotlin and XML have `trash_title`.
 */
import { globSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { languages } from '../../../locals/locales/src/languages.ts'
import { parse } from '../../../locals/locales/src/message.ts'

const app = path.resolve(import.meta.dirname, '..')
const sheets = path.resolve(app, '../../locals/locales/dist')
const read = language => JSON.parse(readFileSync(path.join(sheets, `${language}.json`), 'utf8'))
const english = read('en')
const problems = []

function codeOf(pattern) {
  return globSync(pattern, { cwd: app }).filter(name => !name.includes('/rust/')).map(name => [
    name,
    readFileSync(path.join(app, name), 'utf8'),
  ])
}

/** The names of the values that a text needs. */
function valuesIn(parts) {
  return new Set(parts.flatMap(part => typeof part === 'string'
    ? []
    : [
        ...part.type === 'tag'
          ? valuesIn(part.parts)
          : [part.name],
        ...Object.values(part.forms ?? {}).flatMap(form => [
          ...valuesIn(form),
        ]),
      ]))
}

/** The names in `{'number': 3, …}` after a key. `null` if some come from elsewhere: `{...values}`. */
function given(code, start) {
  const open = /^\s*,\s*\{/.exec(code.slice(start))
  if (!open)
    return new Set()
  if (code.startsWith('...', start + open[0].length))
    return null
  const names = new Set()
  let depth = 1
  for (let at = start + open[0].length; depth; at++) {
    const name = depth === 1 && /^'(\w+)':/.exec(code.slice(at))
    if (name) {
      names.add(name[1])
      at += name[0].length - 1
    }
    else if ('{[('.includes(code[at])) {
      depth++
    }
    else if (')]}'.includes(code[at])) {
      depth--
    }
  }
  return names
}

const inDart = new Set()
for (const [name, code] of codeOf('lib/**/*.dart')) {
  // Also those that are not in a call, such as the title of a page.
  for (const [, key] of code.matchAll(/'([a-z]+\.[a-z]\w*)'/gi)) {
    if (!(key in english))
      continue
    inDart.add(key)
    if (valuesIn(parse(english[key])).has('browser'))
      problems.push(`${name}: ${key} speaks of a browser`)
  }
  for (const call of code.matchAll(/\b(?:t|Rich)\(\s*'([a-z]+\.[a-z]\w*)'/gi)) {
    const [whole, key] = call
    if (!(key in english)) {
      problems.push(`${name}: no text ${key}`)
      continue
    }
    const needed = [
      ...valuesIn(parse(english[key])),
    ].sort().join()
    const names = given(code, call.index + whole.length)
    const has = names && [...names].sort().join()
    if (names && needed !== has)
      problems.push(`${name}: ${key} needs {${needed}} and gets {${has}}`)
  }
}

const inAndroid = new Map()
const known = new Map(Object.keys(english).map(key => [
  key.replace('.', '_'),
  key,
]))
for (const [name, code] of codeOf('android/app/src/main/**/*.{kt,xml}')) {
  for (const [, id] of code.matchAll(/(?:R\.string\.|@string\/)(\w+)/g)) {
    if (known.has(id))
      inAndroid.set(id, known.get(id))
    else
      problems.push(`${name}: no text ${id}`)
  }
}

if (problems.length) {
  console.error(problems.join('\n'))
  process.exit(1)
}

/** With `%1$s` for its first value. Nothing else of our texts is for Android. */
function resource(key, text) {
  const names = []
  const plain = parse(text).map((part) => {
    if (typeof part === 'string')
      return part.replaceAll('%', '%%')
    if (part.type !== 'value')
      throw new Error(`${key} is too much for Android`)
    if (!names.includes(part.name))
      names.push(part.name)
    return `%${names.indexOf(part.name) + 1}$s`
  }).join('')
  const escaped = (names.length
    ? plain
    : plain.replaceAll('%%', '%')).replace(/["'\\]/g, String.raw`\$&`)
  return escaped.replaceAll('&', '&amp;').replaceAll('<', '&lt;')
}

function write(name, text) {
  let old
  try {
    old = readFileSync(name, 'utf8')
  }
  catch {}
  // An unchanged file keeps its time, so that nothing is built again for it.
  if (old !== text) {
    mkdirSync(path.dirname(name), { recursive: true })
    writeFileSync(name, text)
  }
}

const resources = process.argv[2]
for (const language of Object.keys(languages)) {
  const texts = read(language)
  write(path.join(app, `assets/texts/${language}.json`), JSON.stringify(Object.fromEntries([...inDart].sort().map(key => [key, texts[key]]))))
  if (!resources)
    continue
  const folder = language === 'en'
    ? 'values'
    : `values-${language.replace('-', '-r')}`
  const lines = [...inAndroid].sort().map(([id, key]) => `    <string name="${id}">${resource(key, texts[key])}</string>`)
  write(path.join(resources, folder, 'texts.xml'), `<?xml version="1.0" encoding="utf-8"?>\n<resources>\n${lines.join('\n')}\n</resources>\n`)
}
