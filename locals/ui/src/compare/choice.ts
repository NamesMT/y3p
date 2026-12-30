import type { DifferenceView } from '../model'

/** What the user wants back. */
export interface Choice {
  /** By the id of the entry, the keys of its fields */
  values: Record<string, string[]>
  /** The ids of entries that are in the trash, erased or missing here */
  entries: string[]
}

/** `keys` is `null` for a whole entry that is not here. It is empty for one that only leaves the trash. */
export interface Pick {
  id: string
  keys: string[] | null
}

/** The arrays are copies: those of a reactive choice cannot be sent to a worker. */
export function picksOf(differences: DifferenceView[], { values, entries }: Choice): Pick[] {
  return differences.flatMap(({ id, here }) => {
    const keys = [
      ...values[id] ?? [],
    ]
    if (here === 'live') {
      return keys.length
        ? [
            { id, keys },
          ]
        : []
    }
    if (!entries.includes(id))
      return []
    return [
      {
        id,
        keys: here === 'inTrash'
          ? keys
          : null,
      },
    ]
  })
}

/** How many changes the user sees in it: each value, and each entry that comes back. */
export function changeCount(differences: DifferenceView[], choice: Choice): number {
  const live = new Set(differences.filter(({ here }) => here === 'live').map(({ id }) => id))
  return picksOf(differences, choice).reduce((sum, { id, keys }) => sum + (keys?.length ?? 0) + (live.has(id)
    ? 0
    : 1), 0)
}

/** More at once would push the version in use out of the history, so the core refuses it. */
const MOST_VERSIONS = 10

/** The entries of which perhaps too many versions of one secret are chosen. */
export function crowded(differences: DifferenceView[], { values }: Choice): DifferenceView[] {
  return differences.filter(({ id, fields }) => {
    const chosen = fields.filter(({ key }) => values[id]?.includes(key))
    // The core sometimes writes one of them once more.
    return Object.values(Object.groupBy(chosen, ({ field }) => field)).some(({ length }) => length >= MOST_VERSIONS)
  })
}
