import type { Row } from './second'

/** Kept by the page in `platform.local`. `exported` is only shown if the vault is missing. */
export interface Mark {
  count: number
  id: string
  exported: { at: number, kitId: string | null } | null
}

export type Verdict
  /** Also if there is nothing at all, as for a new vault. */
  = | 'fine'
    | 'copyBehind'
    | Problem

/** Nothing is saved until the user has chosen. */
export type Problem
  /** The database went back, and the second copy has all that the mark knows. */
  = | 'copyNewer'
  /** The same, but something else was saved in the database since. */
    | 'copyDifferent'
  /** The database went back, and the copy lacks the last save too. It can still be newer than the database. */
    | 'olderThanMark'
  /** The database has nothing, but there is a mark or a copy. */
    | 'missing'

type Save = Row['save']

/** Whether `a` knows of a save that `b` does not have. */
export function isAhead(a: Save, b: Save): boolean {
  return a.count > b.count || (a.count === b.count && a.id !== b.id)
}

/**
 * Compares what the database, the second copy and the mark have of one vault. The mark must have been read
 * first and the database last, so that a save in another page only makes the first ones look older.
 */
export function compareSaves(row: Row | null, copy: Row | null, mark: Mark | null): Verdict {
  if (!row) {
    return copy || mark
      ? 'missing'
      : 'fine'
  }
  if (mark && isAhead(mark, row.save) && !(copy && !isAhead(mark, copy.save)))
    return 'olderThanMark'
  // `Store.erase` deletes the copy first.
  if (!copy) {
    return row.removedAt === null
      ? 'copyBehind'
      : 'fine'
  }
  if (!isAhead(copy.save, row.save)) {
    return copy.save.id === row.save.id
      ? 'fine'
      : 'copyBehind'
  }
  return copy.save.count > row.save.count
    ? 'copyNewer'
    : 'copyDifferent'
}

export function markOf({ save, exported }: Row): Mark {
  return {
    ...save,
    exported: exported && { at: exported.at, kitId: exported.kitId },
  }
}
