import type { Report } from '@y3p/core'
import type { Notes } from './notes'
import { expect, it } from 'vitest'
import { dismissed, grouped, notesAfter } from './notes'

const bytes = (hex: string) => Uint8Array.fromHex(hex)
const none: Notes = { notes: [], hidden: [] }
function synced(...reports: Report[]) {
  return {
    type: 'synced' as const,
    isUploaded: true,
    reports,
    unread: [],
    isLost: false,
  }
}
const missing: Report = {
  type: 'missing',
  device: bytes('a1'),
}
const back: Report = {
  type: 'entryCameBack',
  id: bytes('e1'),
}

it('keeps what lasts only while it lasts, and the rest until it is dismissed', () => {
  const first = notesAfter(none, synced(missing, missing, back), 'ff')
  expect(grouped(first.notes)).toEqual([
    {
      type: 'missing',
      ids: ['a1'],
    },
    {
      type: 'back',
      ids: ['e1'],
    },
  ])
  expect(notesAfter(first, synced(missing), 'ff')).toBe(first)
  const later = notesAfter(first, synced(), 'ff')
  expect(grouped(later.notes)).toEqual([
    {
      type: 'back',
      ids: ['e1'],
    },
  ])
  expect(dismissed(later, 'back')).toEqual(none)
})

it('says what was dismissed again only after it was over', () => {
  const read = dismissed(notesAfter(none, synced(missing), 'ff'), 'missing')
  expect(read.notes).toEqual([])
  expect(notesAfter(read, synced(missing), 'ff').notes).toEqual([])
  // Another device is something new.
  expect(notesAfter(read, synced(missing, {
    type: 'missing',
    device: bytes('b2'),
  }), 'ff').notes).toEqual([
    { type: 'missing', id: 'b2' },
  ])
  expect(notesAfter(notesAfter(read, synced(), 'ff'), synced(missing), 'ff').notes).toHaveLength(1)
})

it('keeps what is missing while a file could not be read', () => {
  const first = notesAfter(none, synced(missing), 'ff')
  const partly = {
    ...synced(),
    unread: ['b2'],
  }
  expect(notesAfter(first, partly, 'ff')).toBe(first)
  const read = dismissed(first, 'missing')
  expect(notesAfter(notesAfter(read, partly, 'ff'), synced(missing), 'ff').notes).toEqual([])
})

it('takes nothing back after a sync that stopped or failed', () => {
  const first = notesAfter(none, synced(missing), 'ff')
  expect(notesAfter(first, { type: 'stopped', reports: [] }, 'ff')).toBe(first)
  expect(notesAfter(first, { type: 'failed' }, 'ff')).toBe(first)
})

it('says about the own file only that the storage lost it', () => {
  const own = bytes('ff')
  expect(notesAfter(none, synced({ type: 'storageWentBack' }, { type: 'unreadable', device: own }), 'ff').notes).toEqual([
    { type: 'lost', id: 'ff' },
  ])
  expect(notesAfter(none, synced({ type: 'needsNewerVersion', device: own }), 'ff')).toBe(none)
  expect(notesAfter(none, synced({
    type: 'passwordChanged',
    device: bytes('a1'),
    dateMs: 0n,
  }), 'ff')).toBe(none)
})

it('says nothing is over about a file that could not be downloaded', () => {
  const damaged: Report = {
    type: 'unreadable',
    device: bytes('a1'),
  }
  const first = notesAfter(none, synced(damaged), 'ff')
  expect(notesAfter(first, {
    ...synced(),
    unread: ['a1'],
  }, 'ff')).toBe(first)
  const read = dismissed(first, 'unreadable')
  expect(notesAfter(read, {
    ...synced(),
    unread: ['a1'],
  }, 'ff')).toBe(read)
})

it('takes what was merged before an upload that failed', () => {
  expect(notesAfter(none, {
    type: 'failed',
    reports: [back],
  }, 'ff').notes).toEqual([
    { type: 'back', id: 'e1' },
  ])
})
