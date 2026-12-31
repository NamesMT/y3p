import type { EntryView } from '../model'
import { expect, it } from 'vitest'
import { isSealed, unreadableText } from './texts'

it('knows by the secret in use whether an entry needs the key', () => {
  const isIt = (kind: EntryView['kind'], sealed: EntryView['sealed']) => isSealed({ kind, sealed })
  expect(isIt('code', ['otp'])).toBe(true)
  // Only the notes
  expect(isIt('password', ['notes'])).toBe(false)
  expect(isIt(null, ['otp'])).toBe(false)
})

it('names the secret and the entry that do not open', () => {
  expect(unreadableText('password', 'GitHub').title).toBe('The password of \u2068GitHub\u2069 can’t be opened')
  expect(unreadableText('notes', '').title).toBe('The notes of \u2068No name\u2069 can’t be opened')
})
