import type { Mark, Verdict } from './compare'
import type { Row } from './second'
import { describe, expect, it } from 'vitest'
import { compareSaves, markOf } from './compare'
import { rowOf } from './testing'

/** `3a` is the third save, with the id `a`. */
function save(text: string): Row['save'] {
  return {
    count: Number.parseInt(text),
    id: text.replace(/\d+/, ''),
  }
}

function row(text: string | null, removedAt: number | null = null): Row | null {
  return text === null
    ? null
    : rowOf({
        save: save(text),
        removedAt,
      })
}

function mark(text: string | null): Mark | null {
  return text === null
    ? null
    : {
        ...save(text),
        exported: null,
      }
}

describe('compareSaves', () => {
  it.each<[row: string | null, copy: string | null, mark: string | null, verdict: Verdict]>([
    // Nothing is wrong.
    [null, null, null, 'fine'],
    ['1a', '1a', null, 'fine'],
    ['3a', '3a', '3a', 'fine'],
    ['8a', '8a', '3b', 'fine'],
    // The second copy is behind, or not there.
    ['3a', '2b', '3a', 'copyBehind'],
    ['3a', '2b', '2b', 'copyBehind'],
    ['3a', '2b', null, 'copyBehind'],
    ['3a', null, '3a', 'copyBehind'],
    ['3a', null, null, 'copyBehind'],
    ['8a', '1b', '3c', 'copyBehind'],
    // The database went back, and the copy has what is missing.
    ['1a', '3b', '3b', 'copyNewer'],
    ['1a', '3b', '2c', 'copyNewer'],
    ['1a', '3b', '1a', 'copyNewer'],
    ['1a', '3b', null, 'copyNewer'],
    // It went back, and somebody saved there.
    ['3a', '3b', '3b', 'copyDifferent'],
    ['3a', '3b', '3a', 'copyDifferent'],
    ['3a', '3b', '2c', 'copyDifferent'],
    ['3a', '3b', null, 'copyDifferent'],
    // It went back, and the copy lacks the last save too.
    ['2a', '2a', '3b', 'olderThanMark'],
    ['2a', '1b', '3c', 'olderThanMark'],
    ['2a', null, '3b', 'olderThanMark'],
    ['3a', '3a', '3b', 'olderThanMark'],
    ['3a', '2b', '3c', 'olderThanMark'],
    ['3a', null, '3b', 'olderThanMark'],
    ['1a', '2b', '3c', 'olderThanMark'],
    ['1a', '3b', '3c', 'olderThanMark'],
    ['3a', '3b', '4c', 'olderThanMark'],
    // The database has nothing.
    [null, '3a', '3a', 'missing'],
    [null, '3a', null, 'missing'],
    [null, null, '3a', 'missing'],
    [null, '2a', '3b', 'missing'],
  ])('database %s, copy %s, mark %s: %s', (inDatabase, copy, inMark, verdict) => {
    expect(compareSaves(row(inDatabase), row(copy), mark(inMark))).toBe(verdict)
  })

  it('finds no problem in a mark that is five saves behind', () => {
    expect(compareSaves(row('8a'), row('8a'), mark('3b'))).toBe('fine')
    expect(compareSaves(row('8a'), row('7c'), mark('3b'))).toBe('copyBehind')
  })

  it('needs no second copy of a removed vault', () => {
    expect(compareSaves(row('3a', 1), null, null)).toBe('fine')
    expect(compareSaves(row('3a', 1), null, mark('4b'))).toBe('olderThanMark')
    expect(compareSaves(row('3a', 1), row('2b'), null)).toBe('copyBehind')
  })

  // What happened in the experiment: the database went back to save 1, the two files had 2 and 3, and the
  // third save after that destroyed the last good one.
  it.each(['3c', '2b', '1a', null])('refuses four saves after a step back, with the mark %s', (inMark) => {
    let inDatabase = row('1a')!
    const files = [
      row('2b')!,
      row('3c')!,
    ]
    for (const id of ['w', 'x', 'y', 'z']) {
      const copy = files.toSorted((a, b) => b.save.count - a.save.count)[0]!
      const verdict = compareSaves(inDatabase, copy, mark(inMark))
      if (verdict === 'fine' || verdict === 'copyBehind') {
        inDatabase = row(`${inDatabase.save.count + 1}${id}`)!
        files[files.indexOf(copy)
          ? 0
          : 1] = inDatabase
      }
      expect(verdict).toBe('copyNewer')
    }
    expect(files[1]!.save).toEqual(save('3c'))
  })
})

it('makes a mark of what is saved', () => {
  const exported = {
    at: 5,
    kitId: 'k1',
    passwordSet: 1,
    entries: 3,
    mark: new Uint8Array(4),
  }
  expect(markOf(rowOf({
    save: save('3a'),
    exported,
  }))).toEqual({
    count: 3,
    id: 'a',
    exported: { at: 5, kitId: 'k1' },
  })
  expect(markOf(rowOf({
    save: save('3a'),
  }))).toEqual({ count: 3, id: 'a', exported: null })
})
