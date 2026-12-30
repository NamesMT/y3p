import type { Bytes } from '@y3p/core'

/** An earlier state of a vault. Its id sorts by the order of the saves. */
export interface EarlierCopy {
  id: string
  /** When this file was saved. */
  savedAt: number
  /** If it is from before something large. `damage`: the state that was not taken when two of them were found. */
  before: 'restore' | 'import' | 'damage' | null
  /** `null` if Chrome cannot read it any more. It stays until it is deleted, or too old. */
  file: Bytes | null
}

export interface CopyInfo extends Omit<EarlierCopy, 'file'> {
  /** When it was replaced, and became an earlier copy. With `damage`, always later than the others with that. */
  keptAt: number
}

const HOUR = 3_600_000
const DAY = 24 * HOUR
const AGES = [HOUR, DAY, 7 * DAY]

const LAST = 2
const BEFORE_FOR = 30 * DAY

/**
 * Chooses which earlier copies stay: the last 2, for each age the newest that is at least so old, and the
 * last 2 from before a restore or a large import, for 30 days. For each age, the oldest that is still younger
 * stays too, because otherwise none would ever become a week old. The last 2 states that were not taken after damage
 * stay whatever comes after them: they can be the only place of what they have. `copies` are in the order of the
 * saves. The last 2, and those after damage, stay whatever the clock says.
 */
export function keep<T extends CopyInfo>(copies: T[], now: number): T[] {
  const byAge = copies
    .map(copy => ({ copy, age: now - copy.savedAt }))
    // Not from the future: the clock went back.
    .filter(({ age }) => age >= 0)
    .sort((a, b) => a.age - b.age)
  const damaged = copies.filter(({ before }) => before === 'damage').sort((a, b) => a.keptAt - b.keptAt)
  const large = copies.filter(({ before, keptAt }) => before && before !== 'damage' && now - keptAt <= BEFORE_FOR)
  const kept = new Set<T | undefined>([
    ...copies.slice(-LAST),
    ...damaged.slice(-LAST),
    ...large.slice(-LAST),
    ...AGES.flatMap(limit => [
      byAge.find(({ age }) => age >= limit)?.copy,
      byAge.findLast(({ age }) => age < limit)?.copy,
    ]),
  ])
  return copies.filter(copy => kept.has(copy))
}
