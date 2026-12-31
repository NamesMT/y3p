import type { EntryView } from '@local/ui'
import type { Fields } from './page'
import { VaultError } from '@local/app/vault/protocol'
import { expect, it } from 'vitest'
import { fillable, valuesOf } from './entry'
import { siteToRemember } from './remember'

const FIELDS: Fields = {
  login: true,
  password: true,
  code: false,
  foreign: [],
}

function entryOf(more: Partial<EntryView> = {}): EntryView {
  return {
    id: '01',
    kind: 'password',
    name: 'Shop',
    account: 'ada@mail.example',
    icon: null,
    hue: null,
    websites: [
      { address: 'https://shop.example', subdomains: false },
    ],
    expiresOn: null,
    inTrashSince: null,
    conflicts: [],
    canEdit: true,
    period: null,
    changed: null,
    locked: false,
    partlyLocked: false,
    sealed: [],
    ...more,
  }
}

function none(): never {
  throw new VaultError('NotFound')
}

it('fills codes and passwords that are not in the trash', async () => {
  const [password, code] = [
    entryOf(),
    entryOf({ kind: 'code' }),
  ]
  expect(await fillable([
    password,
    code,
    entryOf({ kind: null }),
    entryOf({ inTrashSince: 1 }),
    entryOf({ websites: [] }),
  ], 'https://shop.example')).toEqual([password, code])
})

it('fills the account alone if there is no password, and says it if there is nothing', async () => {
  const read = { code: none, password: none }
  expect(await valuesOf(entryOf(), FIELDS, read)).toEqual({ account: 'ada@mail.example', password: null })
  await expect(valuesOf(entryOf({ account: null }), FIELDS, read)).rejects.toThrow('NotFound')
  await expect(valuesOf(entryOf({ account: null }), { ...FIELDS, password: false }, read)).rejects.toThrow('NotFound')
  await expect(valuesOf(entryOf({ kind: 'code' }), FIELDS, read)).rejects.toThrow('NotFound')
})

it('does not take another failure for a missing password', async () => {
  await expect(valuesOf(entryOf(), FIELDS, {
    code: none,
    password: (): never => {
      throw new VaultError('NotOpen')
    },
  })).rejects.toThrow('NotOpen')
})

it.each<[string, Partial<EntryView>, string | undefined, boolean, string | null]>([
  [
    'another website',
    {},
    'https://other.example:8443/login?next=1',
    true,
    'https://other.example:8443',
  ],
  [
    'no website yet',
    { websites: [] },
    'https://shop.example/',
    true,
    'https://shop.example',
  ],
  [
    'the website of the entry',
    {},
    'https://shop.example/login',
    true,
    null,
  ],
  [
    'a user who does not want it',
    {},
    'https://other.example/',
    false,
    null,
  ],
  [
    'a page without https',
    {},
    'http://other.example/',
    true,
    null,
  ],
  [
    'a page of Chrome',
    {},
    'chrome://newtab/',
    true,
    null,
  ],
  [
    'a page that Chrome does not tell',
    {},
    undefined,
    true,
    null,
  ],
  [
    'a vault that can only be read',
    { canEdit: false },
    'https://other.example/',
    true,
    null,
  ],
  [
    'a password',
    { kind: 'password' },
    'https://other.example/',
    true,
    null,
  ],
])('asks to remember a website, with %s', async (_what, more, url, isWanted, address) => {
  expect(await siteToRemember(entryOf({ kind: 'code', ...more }), url, isWanted)).toBe(address)
})
