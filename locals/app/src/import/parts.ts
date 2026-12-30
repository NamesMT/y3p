import type { CodeItem, Found, Item, Part, Refused } from '@y3p/import'
import { isSame } from '../bytes'

/** An export of Google Authenticator has only codes. */
const isCode = (item: Item): item is CodeItem => 'secret' in item

/** The codes of one Google Authenticator export that were read so far, in their order. Starts empty. */
export type Parts = readonly (Found & { part: Part })[]

/**
 * Adds one code of an export, however it was read. Shown again it is `repeated`, and nothing changes. A code
 * of `otherExport` is not added either. The secrets of both are wiped.
 */
export function joinParts(parts: Parts, found: Found): Parts | 'repeated' | 'otherExport' {
  const { part } = found
  if (!part)
    throw new TypeError('not a part of an export')
  const [first] = parts
  const same = parts.find(({ part: { index } }) => index === part.index)
  const isOther = first && (first.part.export !== part.export || first.part.count !== part.count)
  if (!isOther && !same) {
    return [
      ...parts,
      { ...found, part },
    ].sort((a, b) => a.part.index - b.part.index)
  }

  // The id is a random number, so two exports can have the same. Then nothing may be called repeated.
  const isRepeated = !isOther && hasSameEntries(same!, found)
  found.entries.filter(isCode).forEach(({ secret }) => secret.fill(0))
  return isRepeated
    ? 'repeated'
    : 'otherExport'
}

function hasSameEntries({ entries }: Found, { entries: others }: Found): boolean {
  const isSameCode = (a: Item, b?: Item) => b && isCode(a) && isCode(b) && isSame(a.secret, b.secret) && isSame(a.name, b.name)
  return entries.length === others.length && entries.every((entry, at) => isSameCode(entry, others[at]))
}

/** What to show of them, counted from 1. The count comes from the code: never loop over it. */
export function partsOf(parts: Parts): { scanned: number[], count: number } | null {
  const [first] = parts
  return first
    ? {
        scanned: parts.map(({ part }) => part.index + 1),
        count: first.part.count,
      }
    : null
}

/** Everything in them as one, also if some are missing. The entries are the same objects, not copies. */
export function foundIn(parts: readonly Pick<Found, 'entries' | 'refused'>[]): Found {
  const entries: Found['entries'] = []
  const refused: Found['refused'] = []
  for (const part of parts) {
    const before = entries.length + refused.length
    entries.push(...part.entries)
    refused.push(...part.refused.map(one => ({ ...one, position: before + one.position })))
  }
  return { entries, refused, part: null }
}

/** In the order of the file. The place of an entry is its `ImportRow.index`, so it does not depend on what opened. */
export function placesOf({ entries, refused }: Found): (Item | Refused)[] {
  const refusedAt = new Map(refused.map(one => [one.position - 1, one]))
  const others = entries.values()
  return Array.from({ length: entries.length + refused.length }, (_, at) => refusedAt.get(at) ?? others.next().value!)
}
