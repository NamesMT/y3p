import type { CopyInfo } from './copies'
import { describe, expect, it } from 'vitest'
import { keep } from './copies'

const MINUTE = 60_000
const HOUR = 60 * MINUTE
const DAY = 24 * HOUR
const WEEK = 7 * DAY
const START = 1_798_761_600_000

let lastId = 0
function copy(savedAt: number, before: CopyInfo['before'] = null, keptAt = savedAt): CopyInfo {
  return {
    id: String(++lastId).padStart(10, '0'),
    savedAt,
    before,
    keptAt,
  }
}

/** Always the same numbers from 0 to 1. */
function random(seed: number): () => number {
  return () => {
    seed = (seed * 1_103_515_245 + 12_345) % 2 ** 31
    return seed / 2 ** 31
  }
}

function newestOfAge(copies: CopyInfo[], age: number, now: number) {
  return copies.filter(({ savedAt }) => now - savedAt >= age).toSorted((a, b) => b.savedAt - a.savedAt)[0]
}

describe('keep', () => {
  it.each([1, 2, 3])('has the last 2 and one of about an hour, a day and a week, over a year (%i)', (seed) => {
    const next = random(seed)
    const longest = 20 * HOUR
    let now = START
    let kept: CopyInfo[] = []
    const all: CopyInfo[] = []
    while (now < START + 365 * DAY) {
      // Many saves in a few minutes, then a pause
      now += next() < 0.8
        ? next() * 10 * MINUTE
        : next() * longest
      const replaced = copy(now)
      all.push(replaced)
      now += next() * MINUTE
      kept = keep([...kept, replaced], now)

      expect(kept.slice(-2)).toEqual(all.slice(-2))
      expect(kept.length).toBeLessThanOrEqual(8)
      for (const age of [HOUR, DAY, WEEK]) {
        const found = newestOfAge(kept, age, now)
        expect(Boolean(found), `of age ${age}`).toBe(Boolean(newestOfAge(all, age, now)))
        if (found)
          expect(now - found.savedAt).toBeLessThan(2 * age + 2 * longest)
      }
    }
  })

  it('gives them in the order in which they were saved', () => {
    const copies = [
      copy(START - 8 * DAY),
      copy(START - 2 * DAY),
      copy(START - HOUR),
      copy(START - 2),
      copy(START - 1),
    ]
    expect(keep(copies, START)).toEqual(copies)
  })

  it('has the last 2 from before a restore or an import, for 30 days', () => {
    const [first, second, third] = [
      copy(START, 'import'),
      copy(START + 1, 'restore'),
      copy(START + 2, 'import'),
    ]
    const later = [
      copy(START + 20 * DAY),
      copy(START + 21 * DAY),
    ]
    const all = [first, second, third, ...later]
    expect(keep(all, START + 22 * DAY)).toEqual([second, third, ...later])
    expect(keep(all, START + 31 * DAY)).not.toContain(second)
  })

  it.each([0, -7 * 365 * DAY, 365 * DAY])('has the last 2 states that were not taken after damage, whatever comes after them, with a clock that was wrong by %i', (wrong) => {
    const [first, second, third] = [
      copy(START - 200 * DAY, 'damage', START + wrong),
      copy(START - 1, 'damage', START + wrong + 1),
      copy(START - 300 * DAY, 'damage', START + wrong + 2),
    ]
    let kept = [first, second]
    const save = (before: CopyInfo['before'], at: number) => kept = keep([
      ...kept,
      copy(at, before),
    ], at)
    save(null, START + 400 * DAY)
    for (let day = 0; day < 60; day++) {
      for (const before of ['restore', 'import', null] as const)
        save(before, START + day * DAY)
    }
    expect(kept).toEqual(expect.arrayContaining([first, second]))
    // In the order in which they were put aside, and not of their saves
    const next = keep([third, ...kept], START + 60 * DAY)
    expect(next).toEqual(expect.arrayContaining([second, third]))
    expect(next).not.toContain(first)
  })

  it('counts the 30 days from the restore, not from the save before it', () => {
    const old = copy(START - 200 * DAY, 'restore', START)
    const later = [
      copy(START + 1 * DAY),
      copy(START + 10 * DAY),
      copy(START + 20 * DAY),
      copy(START + 20 * DAY),
    ]
    expect(keep([old, ...later], START + 29 * DAY)).toContain(old)
    expect(keep([old, ...later], START + 31 * DAY)).not.toContain(old)
  })

  it.each([-365 * DAY, 365 * DAY])('has the last 2 also when the clock jumps by %i', (jump) => {
    let kept: CopyInfo[] = []
    for (let i = 0; i < 20; i++) {
      kept = keep([
        ...kept,
        copy(START + i * HOUR),
      ], START + i * HOUR)
    }
    const last = [
      copy(START + jump),
      copy(START + jump + MINUTE),
    ]
    for (const next of last)
      kept = keep([...kept, next], next.savedAt)
    expect(kept.slice(-2)).toEqual(last)
    // And the older ones come back into order when saving goes on.
    let now = START + jump
    for (let i = 0; i < 24 * 20; i++) {
      now += HOUR
      kept = keep([
        ...kept,
        copy(now),
      ], now)
    }
    for (const age of [HOUR, DAY, WEEK])
      expect(now - newestOfAge(kept, age, now)!.savedAt).toBeLessThan(2 * age + 2 * HOUR)
  })
})
