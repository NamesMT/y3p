import type { EntryView, SitePasskeyView } from '@local/ui'
import type { SiteCreate, SiteGet } from './types'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { companions, excluded, fitting, rpIdOf } from './fitting'

const GET: SiteGet = {
  type: 'get',
  isConditional: false,
  rpId: null,
  challenge: 'AQID',
  allow: [],
  verification: 'preferred',
  timeout: null,
  prf: null,
  prfFor: {},
  wantsAppid: false,
}

beforeEach(() => {
  vi.stubGlobal('fetch', async () => new Response([
    'com',
    'uk',
    'co.uk',
    'app',
    'onrender.app',
    'io',
    'github.io',
  ].join('\n')))
})
afterEach(() => {
  vi.unstubAllGlobals()
})

function entry(id: string, more: Partial<EntryView> = {}, passkey?: Partial<SitePasskeyView>): EntryView {
  return {
    id,
    kind: 'password',
    account: null,
    websites: [],
    inTrashSince: null,
    sitePasskey: passkey
      ? {
          credentialId: id,
          userHandle: 'AQ',
          rpId: 'shop.com',
          userName: '',
          displayName: '',
          createdAt: 1,
          ...passkey,
        }
      : null,
    ...more,
  } as EntryView
}
const ids = (entries: EntryView[]) => entries.map(({ id }) => id)

it.each([
  ['https://shop.com', null, 'shop.com'],
  ['https://shop.com:8443', 'shop.com', 'shop.com'],
  ['https://login.shop.com', null, 'login.shop.com'],
  ['https://login.shop.com', 'shop.com', 'shop.com'],
  ['https://a.b.shop.co.uk', 'shop.co.uk', 'shop.co.uk'],
  ['http://localhost:3000', null, 'localhost'],
  // The browser says what is wrong with these.
  ['https://shop.com', 'login.shop.com', null],
  ['https://a.shop.com', 'b.shop.com', null],
  ['https://examp1e.com', 'example.com', null],
  ['https://notshop.com', 'shop.com', null],
  ['https://shop.com', 'com', null],
  ['https://shop.co.uk', 'co.uk', null],
  ['https://alex.github.io', 'github.io', null],
  ['https://a.x.onrender.app', 'onrender.app', null],
  ['https://login.shop.com', 'SHOP.com', null],
  ['https://login.shop.com', 'shop.com/', null],
  ['https://login.shop.com', '', null],
  ['http://shop.com', null, null],
  ['http://127.0.0.1:3000', null, null],
  ['https://192.168.0.1', null, null],
  ['https://[::1]', null, null],
  ['null', null, null],
])('for %s and %s, takes %s', async (origin, rpId, found) => {
  expect(await rpIdOf({ ...GET, rpId }, origin)).toBe(found)
})

it('finds passkeys by the website, and by id if there are some, the newest first', () => {
  const entries = [
    entry('old', {}, {}),
    entry('new', {}, { createdAt: 5 }),
    entry('trash', { inTrashSince: 1 }, {}),
    entry('other', {}, { rpId: 'login.shop.com' }),
    entry('later', {}, { isUnknown: true }),
    entry('byId', {}, { userHandle: '' }),
    entry('login'),
  ]
  expect(ids(fitting(entries, GET, 'shop.com'))).toEqual(['new', 'old'])
  expect(ids(fitting(entries, {
    ...GET,
    allow: [
      'old',
      'byId',
      'trash',
      'other',
      'gone',
    ],
  }, 'shop.com'))).toEqual(['old', 'byId'])
  const create = {
    exclude: ['other', 'trash', 'old'],
  } as SiteCreate
  expect(excluded(entries, create, 'shop.com')?.id).toBe('old')
  expect(excluded(entries, {
    ...create,
    exclude: ['trash', 'other'],
  }, 'shop.com')).toBeNull()
})

it('finds the password of a passkey and the reverse', async () => {
  const website = { address: 'https://shop.com', subdomains: false }
  const login = entry('login', {
    account: 'Alex@Mail.example ',
    websites: [website],
  })
  const passkey = entry('passkey', { account: 'alex@mail.example' }, {})
  const entries = [
    login,
    passkey,
    entry('second passkey', { account: 'alex@mail.example' }, {}),
    entry('another account', {
      account: 'kim',
      websites: [website],
    }),
    entry('another website', {
      account: 'alex@mail.example',
      websites: [
        { ...website, address: 'https://other.com' },
      ],
    }),
    entry('in the trash', {
      account: 'alex@mail.example',
      websites: [website],
      inTrashSince: 1,
    }),
  ]
  expect(ids(await companions(entries, passkey))).toEqual(['login'])
  expect(ids(await companions(entries, login))).toEqual(['passkey', 'second passkey'])
  expect(await companions(entries, entry('nobody', {}, {}))).toEqual([])
})

it('links a login imported with a passkey to other passkeys of the same account', async () => {
  const login = entry('both', {
    account: 'alex',
    hasPassword: true,
    websites: [
      { address: 'https://shop.com', subdomains: false },
    ],
  }, {})
  const key = entry('key', { account: 'alex', hasPassword: false }, {})
  const entries = [login, key]
  expect(ids(await companions(entries, key))).toEqual(['both'])
  expect(ids(await companions(entries, login))).toEqual(['key'])
})

it('uses a related website approval only for the exact origin and RP that were checked', async () => {
  const origin = 'https://shop.example.org'
  const rpId = 'example.com'
  const call = { ...GET, rpId }
  const related = { origin, rpId }
  expect(await rpIdOf(call, origin)).toBeNull()
  expect(await rpIdOf(call, origin, related)).toBe(rpId)
  expect(await rpIdOf(call, `${origin}:444`, related)).toBeNull()
  expect(await rpIdOf({ ...call, rpId: 'other.com' }, origin, related)).toBeNull()
})
