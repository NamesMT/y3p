import { expect, it } from 'vitest'
import { rowOf } from '../store/testing'
import { lastBackupOf } from './removed'

const exported = {
  at: 12,
  kitId: 'KIT1',
  passwordSet: 1,
  entries: 2,
  mark: new Uint8Array(1),
}

it.each([
  ['a file and its kit', {}, {}, null],
  [
    'no kit',
    { kitId: null },
    { kitId: null, kitSaved: null },
    null,
  ],
  [
    'a kit that was never confirmed',
    {},
    { kitSaved: null },
    'kitNotSaved',
  ],
  [
    'a new kit that was not confirmed, after one that was',
    {},
    { kitSaved: 'KIT0' },
    'kitNotSaved',
  ],
  [
    'a kit that was replaced since',
    {},
    { kitId: 'KIT2', kitSaved: 'KIT2' },
    null,
  ],
  [
    'a file that a failed export may have emptied',
    { mark: null },
    {},
    'notSure',
  ],
  [
    'an empty vault',
    { entries: 0 },
    {},
    'empty',
  ],
] as const)('tells what the last backup is good for: %s', (_, changes, row, doubt) => {
  const last = {
    ...exported,
    ...changes,
  }
  expect(lastBackupOf(rowOf({
    kitId: 'KIT1',
    kitSaved: 'KIT1',
    ...row,
    exported: last,
  }))).toEqual({
    at: 12,
    kit: last.kitId,
    doubt,
  })
})

it('knows of no backup', () => {
  expect(lastBackupOf(rowOf())).toBe(null)
})
