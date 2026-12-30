import type { CodeItem, Found, Refused } from '@y3p/import'
import { describe, expect, it } from 'vitest'
import { changesOf, codesProblem, joinPasswords, toBase32 } from './join'

const bytes = (text: string) => new TextEncoder().encode(text)

function item(name: string, more: Partial<CodeItem> = {}): CodeItem {
  return {
    name: bytes(name),
    account: null,
    notes: null,
    websites: [],
    secret: bytes(`key of ${name}`),
    algorithm: 'sha1',
    digits: 6,
    period: 30,
    ...more,
  }
}
const closed = (position: number): Refused => ({ position, name: null, reason: 'unreadable' })

describe('joinPasswords', () => {
  it('keeps each entry in its place, and what was opened first', () => {
    const [a, b, c, again] = ['a', 'b', 'c', 'a'].map(name => item(name)) as [CodeItem, CodeItem, CodeItem, CodeItem]
    const first: Found = {
      entries: [a],
      refused: [
        closed(1),
        closed(3),
        closed(4),
      ],
      part: null,
    }
    const second: Found = {
      entries: [b, again, c],
      refused: [
        closed(4),
      ],
      part: null,
    }
    const joined = joinPasswords(first, second)!
    expect(joined.entries).toEqual([b, a, c])
    expect(joined.entries[1]).toBe(a)
    expect(joined.refused).toEqual([
      closed(4),
    ])
    expect(again.secret.every(byte => byte === 0)).toBe(true)
    expect([a, b, c].every(({ secret }) => secret.some(byte => byte))).toBe(true)
  })

  it('takes the reason from the password that opens an entry', () => {
    const counter: Refused = {
      position: 1,
      name: bytes('Bank'),
      reason: 'counter',
    }
    const join = (first: Refused, second: Refused) => joinPasswords(
      {
        entries: [],
        refused: [first],
        part: null,
      },
      {
        entries: [],
        refused: [second],
        part: null,
      },
    )!.refused
    expect(join(closed(1), counter)).toEqual([counter])
    expect(join(counter, closed(1))).toEqual([counter])
  })

  it('does not mix two files', () => {
    const other = item('b')
    expect(joinPasswords({
      entries: [
        item('a'),
      ],
      refused: [],
      part: null,
    }, {
      entries: [
        other,
        item('c'),
      ],
      refused: [],
      part: null,
    })).toBe(null)
    expect(other.secret.every(byte => byte === 0)).toBe(true)
  })
})

it.each([
  ['', ''],
  ['f', 'MY'],
  ['fo', 'MZXQ'],
  ['foo', 'MZXW6'],
  ['foob', 'MZXW6YQ'],
  ['fooba', 'MZXW6YTB'],
  ['foobar', 'MZXW6YTBOI'],
])('writes %j in base32, as RFC 4648 without padding', (text, wanted) => {
  expect(toBase32(bytes(text))).toBe(wanted)
})

describe('changesOf', () => {
  it('has all that a form can show', () => {
    expect(changesOf(item('GitHub', {
      account: bytes('alex'),
      websites: [
        bytes('GitHub.com'),
      ],
      secret: bytes('foobar'),
      algorithm: 'sha256',
      digits: 8,
      period: 60,
    }))).toEqual({
      name: 'GitHub',
      account: 'alex',
      websites: [
        { address: 'https://github.com', subdomains: false },
      ],
      secret: 'MZXW6YTBOI',
      algorithm: 'sha256',
      digits: 8,
      period: 60,
    })
  })

  it('is nothing for what the form would leave out', () => {
    expect(changesOf(item('a', {
      notes: bytes('Second phone'),
    }))).toBe(null)
    expect(changesOf(item('a', {
      websites: [
        bytes('two words'),
      ],
    }))).toBe(null)
  })
})

it('names a kit before anything else', () => {
  expect(codesProblem([])).toBe('nothing')
  expect(codesProblem([
    { problem: 'NotRecognised' },
  ])).toBe('notSetup')
  expect(codesProblem([
    { problem: 'NotRecognised' },
    { problem: 'RecoveryKit' },
  ])).toBe('kit')
})
