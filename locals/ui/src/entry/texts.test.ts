import type { EntryView } from '../model'
import { describe, expect, it } from 'vitest'
import { address, codeText, expiry, outcomeText, spokenName } from './texts'

const DAY = 24 * 60 * 60 * 1000

it('writes a code in two parts', () => {
  expect(['123456', '1234567', '12345678'].map(codeText)).toEqual(['123 456', '123 4567', '1234 5678'])
})

it('shows an address without https, and with everything else', () => {
  expect([
    'https://github.com',
    'https://login.example.org:8443',
    'http://localhost:3000',
    'https://xn--bcher-kva.example',
  ].map(address)).toEqual([
    'github.com',
    'login.example.org:8443',
    'http://localhost:3000',
    'xn--bcher-kva.example',
  ])
})

it('names an entry for a screen reader', () => {
  const entry = { kind: 'code', name: 'GitHub', account: 'alex@example.com' } as EntryView
  expect(spokenName('copy', entry)).toBe('Copy code for GitHub, alex@example.com')
  expect(spokenName('show', { ...entry, kind: 'password', account: null })).toBe('Show password for GitHub')
  expect(spokenName('hide', { ...entry, kind: 'token', name: '' })).toBe('Hide token for No name, alex@example.com')
})

it('says when a token expires', () => {
  const now = Date.UTC(2026, 11, 27, 12)
  const today = Math.floor(now / DAY)
  expect(expiry(today + 64, now)).toBe('Expires 1 Mar 2027')
  expect(expiry(today, now)).toBe('Expires 27 Dec')
  expect(expiry(today - 1, now)).toBe('Expired 26 Dec')
  expect(expiry(2 ** 53, now)).toBe('Expires 31 Dec 9999')
})

describe('what happened', () => {
  it.each([
    [14_000, 'Code copied. It changes in 14 seconds.'],
    [13_001, 'Code copied. It changes in 14 seconds.'],
    [1000, 'Code copied. It changes in 1 second.'],
    [0, 'Code copied. It has changed since, so copy it again.'],
  ])('is said of a code that is valid for %i ms', (left, text) => {
    expect(outcomeText({ id: '', type: 'copied', until: 1_000_000 + left }, 'code', 1_000_000)).toBe(text)
  })

  it('is said of everything else', () => {
    expect(outcomeText({ id: '', type: 'copied', until: null }, 'password', 0)).toBe('Password copied.')
    expect(outcomeText({ id: '', type: 'copyFailed' }, 'token', 0)).toBe('Couldn’t copy the token.')
    expect(outcomeText({ id: '', type: 'filled', address: 'https://github.com' }, 'code', 0)).toBe('Filled on github.com.')
    expect(outcomeText({ id: '', type: 'saved', vault: 'Personal' }, 'code', 0)).toBe('Saved in Personal. Click to copy the code.')
  })
})
