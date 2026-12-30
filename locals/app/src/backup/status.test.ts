import { describe, expect, it } from 'vitest'
import { rowOf } from '../store/testing'
import { backupStatus, copyAt } from './status'

const kit = { id: 'ABCD', kind: 'normal', createdMs: 0n } as const
const strict = { ...kit, kind: 'strict' } as const
const exported = {
  at: 12,
  kitId: kit.id,
  passwordSet: 1,
  entries: 1,
  mark: new Uint8Array(40),
}
const row = rowOf({ kitSaved: kit.id, exported })
const same = { important: [], others: 0 }
const important = [
  new Uint8Array(16),
]
const none = { state: 'none', kitSaved: true }
const fine = { state: 'fine', exportedAt: 12 }

it.each([
  [
    row,
    null,
    same,
    { ...none, kitSaved: false },
  ],
  [
    { ...row, kitSaved: 'OLD' },
    kit,
    same,
    { ...none, kitSaved: false },
  ],
  [
    { ...row, exported: null },
    kit,
    null,
    none,
  ],
  [
    {
      ...row,
      exported: { ...exported, entries: 0 },
    },
    kit,
    same,
    none,
  ],
  [
    {
      ...row,
      exported: { ...exported, kitId: 'OLD' },
    },
    kit,
    same,
    none,
  ],
  [
    { ...row, passwordSet: 2 },
    strict,
    same,
    none,
  ],
  [
    { ...row, passwordSet: 2 },
    kit,
    same,
    fine,
  ],
  [
    row,
    strict,
    null,
    { state: 'unknown', exportedAt: 12 },
  ],
  [
    row,
    strict,
    { ...same, others: 19 },
    fine,
  ],
  [
    row,
    kit,
    { ...same, others: 20 },
    {
      state: 'behind',
      exportedAt: 12,
      entries: 0,
      others: 20,
    },
  ],
  [
    row,
    kit,
    {
      important,
      others: 2,
    },
    {
      state: 'behind',
      exportedAt: 12,
      entries: 1,
      others: 2,
    },
  ],
] as const)('counts only a backup that opens now, case %#', (saved, current, changed, expected) => {
  expect(backupStatus(saved, current, changed)).toEqual(expected)
})

describe('with a synced copy', () => {
  const copy = {
    file: 'f1',
    kitId: kit.id,
    passwordSet: 1,
    at: 20,
    mark: new Uint8Array(40),
  }
  const synced = (more: Partial<Omit<typeof copy, 'kitId'> & { kitId: string }> = {}) => rowOf({
    kitSaved: kit.id,
    exported: null,
    sync: {
      id: '1',
      type: 'server',
      address: 'https://y3p.example.org',
      place: new Uint8Array(40),
      known: {},
      copy: {
        ...copy,
        ...more,
      },
    },
  })
  const there = { isRead: true, isAll: true, changed: same }

  it('counts it only for the kit that the user has saved', () => {
    expect(backupStatus(synced(), kit, null, there)).toEqual({ state: 'synced', at: 20 })
    expect(backupStatus({
      ...synced(),
      kitSaved: null,
    }, kit, null, there)).toEqual({ state: 'none', kitSaved: false })
    expect(backupStatus(synced({ kitId: 'OLD' }), kit, null, there)).toEqual(none)
    expect(backupStatus(synced(), null, null, there)).toEqual({ state: 'none', kitSaved: false })
    expect(backupStatus(synced({ passwordSet: 0 }), strict, null, there)).toEqual(none)
    expect(backupStatus(synced(), kit, null, null)).toEqual(none)
  })

  it('says what it lacks', () => {
    const lacks = {
      isRead: true,
      isAll: false,
      changed: { important, others: 0 },
    }
    expect(backupStatus(synced(), kit, null, lacks)).toEqual({
      state: 'behind',
      entries: 1,
      others: 0,
      exportedAt: 20,
    })
    expect(backupStatus(synced(), kit, null, { isRead: true, isAll: false, changed: null })).toEqual({ state: 'unknown', exportedAt: 20 })
  })

  it('is read back only once the last upload was', () => {
    expect(copyAt(synced(), kit, there)).toBe(20)
    expect(copyAt(synced(), kit, { ...there, isRead: false })).toBe(null)
    expect(copyAt(synced({ kitId: 'OLD' }), kit, there)).toBe(null)
    expect(copyAt(synced(), null, there)).toBe(null)
  })

  it('prefers a file of the user', () => {
    const both = {
      ...synced(),
      exported,
    }
    expect(backupStatus(both, kit, same, there)).toEqual(fine)
    expect(backupStatus(both, kit, { important, others: 0 }, there)).toEqual({ state: 'synced', at: 20 })
    expect(backupStatus(both, kit, { important, others: 0 }, { isRead: true, isAll: false, changed: same })).toMatchObject({ state: 'behind', exportedAt: 12 })
  })
})
