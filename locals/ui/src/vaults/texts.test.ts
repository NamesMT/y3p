import { expect, it } from 'vitest'
import { backupDoubt, deletingText, isTyped } from './texts'

it.each([
  ['Personal', 'Personal', true],
  [' Personal ', 'Personal', true],
  ['personal', 'Personal', false],
  ['Persona', 'Personal', false],
  ['', 'Personal', false],
  // Typed with letters and marks apart, as some keyboards do.
  ['Ca\u0301 nha\u0302n', 'C\u00E1 nh\u00E2n', true],
  ['Home vault', 'Home  vault ', true],
])('takes "%s" for "%s": %s', (typed, name, isRight) => {
  expect(isTyped(typed, name)).toBe(isRight)
})

it('says what a backup could still bring back', () => {
  const now = new Date(2026, 11, 28).getTime()
  const vault = {
    number: 1,
    name: null,
    removedAt: now,
    changedAt: new Date(2026, 11, 20, 14, 5).getTime(),
    lastBackup: {
      at: new Date(2026, 11, 3).getTime(),
      kit: '7M2K',
      doubt: null,
    },
    inUse: false,
  }
  expect(deletingText(vault, now)).toContain('Last change: 20\u00A0December, 14:05. Last backup: 3\u00A0December. Only that file and kit 7M2K')
  const never = deletingText({ ...vault, changedAt: null, lastBackup: null }, now)
  expect(never).toContain('It was never backed up')
  expect(never).not.toContain('Last')
  expect(never).not.toContain('an old database')
  expect(deletingText({ ...vault, oldKept: true }, now)).toContain('What that has of this vault stays there until Chrome can delete it.')
})

it.each([
  [null, null, 'nobody can open it'],
  [null, 'notSure', 'nobody can open it'],
  ['7M2K', 'empty', 'had no entries'],
  ['7M2K', 'kitNotSaved', 'only with kit 7M2K, and you did not confirm'],
  ['7M2K', 'notSure', 'whether the file is still whole'],
] as const)('says why a backup with kit %s may not help: %s', (kit, doubt, part) => {
  const lastBackup = { at: 1, kit, doubt }
  expect(backupDoubt(lastBackup)?.text).toContain(part)
  const text = deletingText({
    number: 1,
    name: null,
    removedAt: 1,
    changedAt: 1,
    lastBackup,
    inUse: false,
  })
  expect(text).toContain(part)
  expect(text).not.toContain('Only that file')
})
