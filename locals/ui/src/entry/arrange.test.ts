import type { EntryView } from '../model'
import { describe, expect, it } from 'vitest'
import { arrange, find, sameNames } from './arrange'

let last = 0
function entry(name: string, account: string | null = null, more: Partial<EntryView> = {}): EntryView {
  return {
    id: String(++last),
    kind: 'code',
    name,
    account,
    icon: null,
    hue: null,
    websites: [],
    expiresOn: null,
    inTrashSince: null,
    conflicts: [],
    canEdit: true,
    locked: false,
    partlyLocked: false,
    sealed: [],
    period: 30,
    changed: null,
    ...more,
  }
}
function names(entries: readonly EntryView[]) {
  return entries.map(({ name, account }) => account
    ? `${name} ${account}`
    : name)
}

describe('the order', () => {
  it('is by name, then by account, as people sort', () => {
    const entries = [
      entry('zoo'),
      entry('Item 10'),
      entry('Item 9'),
      entry('Éclair'),
      entry('eclipse'),
      entry('apple', 'b'),
      entry('Apple', 'a'),
      entry('Apple'),
    ]
    expect(names(arrange(entries, 'code', new Set()))).toEqual([
      'Apple',
      'Apple a',
      'apple b',
      'Éclair',
      'eclipse',
      'Item 9',
      'Item 10',
      'zoo',
    ])
  })

  it('begins with those of the website', () => {
    const [bank, first, second] = [
      entry('Bank'),
      entry('Shop'),
      entry('Post'),
    ]
    expect(arrange([bank, first, second], 'code', new Set([first.id, second.id]))).toEqual([second, first, bank])
  })

  it('has one kind, and nothing from the trash', () => {
    const entries = [
      entry('code'),
      entry('password', null, { kind: 'password' }),
      entry('later', null, { kind: null }),
      entry('gone', null, { inTrashSince: 1 }),
    ]
    expect(names(arrange(entries, 'code', new Set()))).toEqual(['code'])
    expect(names(arrange(entries, 'password', new Set()))).toEqual(['password'])
  })
})

describe('searching', () => {
  const entries = [
    entry('GitHub', 'alex@example.com', {
      websites: [
        { address: 'https://github.com', subdomains: false },
      ],
    }),
    entry('Work', 'root', {
      websites: [
        { address: 'https://signin.aws.example', subdomains: true },
      ],
    }),
    entry('Đà Nẵng Café', 'Ánh'),
    entry('بنك'),
    entry('<b>Shop</b>'),
  ]
  it.each([
    ['git', 'GitHub alex@example.com'],
    ['ALEX', 'GitHub alex@example.com'],
    ['aws', 'Work root'],
    ['da nang', 'Đà Nẵng Café Ánh'],
    ['Đà Nẵng', 'Đà Nẵng Café Ánh'],
    // As some keyboards type it, in several characters
    [
      'Đà Nẵng'.normalize('NFD'),
      'Đà Nẵng Café Ánh',
    ],
    ['anh cafe', 'Đà Nẵng Café Ánh'],
    ['بنك', 'بنك'],
    ['<b', '<b>Shop</b>'],
    [' github  example ', 'GitHub alex@example.com'],
  ])('finds "%s"', (query, name) => {
    expect(names(find(entries, query))).toEqual([name])
  })

  it('finds nothing for other words, and everything for none', () => {
    expect(find(entries, 'github root')).toEqual([])
    // Every address has it.
    expect(find(entries, 'https')).toEqual([])
    expect(find(entries, '  ')).toEqual(entries)
  })
})

it('knows which entries share a name', () => {
  const [work, home, other] = [
    entry('GitHub', 'work'),
    entry(' github ', 'home'),
    entry('GitLab'),
  ]
  expect(sameNames([work!, other!, home!])).toEqual(new Set([work!.id, home!.id]))
})
