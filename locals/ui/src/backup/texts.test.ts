import { expect, it } from 'vitest'
import { backupText, contents } from './texts'

const then = Date.UTC(2026, 11, 25, 12)

it.each([
  [
    { state: 'none', kitSaved: false },
    'Not backed up',
  ],
  [
    { state: 'none', kitSaved: true },
    'Not backed up',
  ],
  [
    {
      state: 'behind',
      entries: 1,
      others: 0,
      exportedAt: then,
    },
    '1 entry is not in your backup',
  ],
  [
    {
      state: 'behind',
      entries: 3,
      others: 40,
      exportedAt: then,
    },
    '3 entries are not in your backup',
  ],
  [
    {
      state: 'behind',
      entries: 0,
      others: 20,
      exportedAt: then,
    },
    '20 changes are not in your backup',
  ],
  [
    { state: 'fine', exportedAt: then },
    'Last backup 25\u00A0December',
  ],
  [
    { state: 'unknown', exportedAt: then },
    'y3p doesn’t know what your backup lacks. Export a new one.',
  ],
] as const)('says of %j: %s', (backup, text) => {
  expect(backupText(backup, then)).toBe(text)
})

it.each([
  [
    { code: 11, password: 3, token: 2 },
    '11 codes, 3 passwords and 2 tokens',
  ],
  [
    { code: 1, password: 0, token: 1 },
    '1 code and 1 token',
  ],
  [
    { code: 0, password: 0, token: 0 },
    null,
  ],
])('counts %j', (counts, text) => {
  expect(contents(counts)).toBe(text)
})
