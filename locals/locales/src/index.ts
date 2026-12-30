// `scripts/build.mjs` makes it from the sheets.
// eslint-disable-next-line antfu/no-import-dist
import type { Messages } from '../dist/messages'
import type { Language } from './languages'
import type { Part } from './message'
import { shallowRef } from 'vue'
import { parse } from './message'

export { isLanguage, languageFor, languages } from './languages'
export type { Language } from './languages'

export type Key = keyof Messages
export type Values<K extends Key> = Messages[K]
/** A text without values takes only its key. */
export type Rest<K extends Key> = { [One in K]: null extends Messages[One] ? [] : [values: Messages[One]] }[K]

/** Each is a file of its own: only the one that is used is loaded. */
const files: Record<Language, () => Promise<{ default: Record<string, string> }>> = {
  'en': () => import('../dist/en.json'),
  'de': () => import('../dist/de.json'),
  'es': () => import('../dist/es.json'),
  'fr': () => import('../dist/fr.json'),
  'ja': () => import('../dist/ja.json'),
  'ko': () => import('../dist/ko.json'),
  'pt-BR': () => import('../dist/pt-BR.json'),
  'ru': () => import('../dist/ru.json'),
  'vi': () => import('../dist/vi.json'),
  'zh-CN': () => import('../dist/zh-CN.json'),
}

interface Loaded {
  language: Language
  texts: Record<string, string>
  parsed: Map<string, Part[]>
  plural: Intl.PluralRules
  number: Intl.NumberFormat
}
const loaded = shallowRef<Loaded>()

let last: Language | undefined
/** From then on, `t` gives this language, and what was drawn with it is drawn again. The last call counts. */
export async function useLanguage(language: Language): Promise<void> {
  last = language
  const { default: texts } = await files[language]()
  if (last !== language)
    return
  loaded.value = {
    language,
    texts,
    parsed: new Map(),
    plural: new Intl.PluralRules(language),
    number: new Intl.NumberFormat(localeOf(language)),
  }
}

function now(): Loaded {
  if (!loaded.value)
    throw new Error('No language yet: await useLanguage() first')
  return loaded.value
}

/** English has the dates of Britain, as its words are. */
function localeOf(language: Language): string {
  return language === 'en'
    ? 'en-GB'
    : language
}

export const language = (): Language => now().language
/** For `Intl` */
export const locale = (): string => localeOf(now().language)

type Given = Record<string, string | number> | undefined

/** In every text as `{browser}`, without being given. The extension is for Chrome alone. */
let browser = 'Chrome'
export function useBrowser(name: string): void {
  browser = name
}

function partsOf(key: string): Part[] {
  const { texts, parsed } = now()
  let parts = parsed.get(key)
  if (!parts) {
    const text = texts[key]
    if (text === undefined)
      throw new Error(`No text ${key}`)
    parts = parse(text)
    parsed.set(key, parts)
  }
  return parts
}

/** Only texts and tags are left. */
export type Piece = string | { tag: string, pieces: Piece[] }

function fill(parts: Part[], given: Given): Piece[] {
  const { plural, number } = now()
  return parts.flatMap((part): Piece[] => {
    if (typeof part === 'string')
      return [part]
    if (part.type === 'tag') {
      return [
        {
          tag: part.name,
          pieces: fill(part.parts, given),
        },
      ]
    }
    const value = part.name === 'browser'
      ? browser
      : given?.[part.name] ?? ''
    if (part.type === 'value') {
      return [
        typeof value === 'number'
          ? number.format(value)
          : value,
      ]
    }
    const { forms } = part
    const form = part.type === 'plural'
      ? forms[`=${value}`] ?? forms[plural.select(Number(value))]
      : forms[value]
    return fill(form ?? forms.other!, given)
  })
}

function textOf(pieces: Piece[]): string {
  return pieces.map(piece => typeof piece === 'string'
    ? piece
    : textOf(piece.pieces)).join('')
}

/** The text in the language of the user. Never at the top level of a module: there is no language yet. */
export function t<K extends Key>(key: K, ...[values]: Rest<K>): string {
  return textOf(fill(partsOf(key), values as Given))
}

/** For the component `T`, which draws the tags. */
export function piecesOf(key: Key, values?: object): Piece[] {
  return fill(partsOf(key), values as Given)
}
