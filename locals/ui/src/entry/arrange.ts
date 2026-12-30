import type { EntryType } from '@y3p/core'
import type { EntryView } from '../model'

/** As people sort in the language of the browser: `Item 9` before `Item 10`, and without regard to capitals. */
const { compare } = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' })

/** One tab of the list: first the entries of the website that is open, then by name, then by account. */
export function arrange(entries: readonly EntryView[], kind: EntryType, matching: ReadonlySet<string>): EntryView[] {
  return entries
    .filter(entry => entry.kind === kind && entry.inTrashSince === null)
    .sort((a, b) =>
      Number(matching.has(b.id)) - Number(matching.has(a.id))
      || compare(a.name, b.name)
      || compare(a.account ?? '', b.account ?? ''))
}

/** The ids of those that share their name with another one, so that only the account tells them apart. */
export function sameNames(entries: readonly EntryView[]): Set<string> {
  const byName = Map.groupBy(entries, ({ name }) => name.trim().toLowerCase())
  return new Set([
    ...byName.values(),
  ].filter(same => same.length > 1).flat().map(({ id }) => id))
}

/** Without capitals and accents, so that `da nang` finds `Đà Nẵng`. */
function plain(text: string): string {
  return text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replaceAll('đ', 'd')
}

const texts = new WeakMap<EntryView, string>()

/** What a search looks at. Kept, because every key asks for all of them. */
function searched(entry: EntryView): string {
  let text = texts.get(entry)
  if (text === undefined) {
    const websites = entry.websites.map(({ address }) => address.replace(/^https?:\/\//, ''))
    text = plain([entry.name, entry.account, ...websites].join('\n'))
    texts.set(entry, text)
  }
  return text
}

/** Those that have every word of the search in their name, account or websites. */
export function find(entries: readonly EntryView[], query: string): readonly EntryView[] {
  const words = plain(query).split(/\s+/).filter(Boolean)
  return words.length
    ? entries.filter(entry => words.every(word => searched(entry).includes(word)))
    : entries
}
