import type { SiteCreate, SiteGet } from '@local/app/site-passkeys/types'
import type { Asked } from './page'
import { expect, it } from 'vitest'
import { callOf, checkedCall, limitOf } from './asked'

// What y3p leaves to the browser is in `test/catching.test.ts`, on real pages. Here is the form of what comes out.

const CREATE = {
  challenge: 'AQID',
  rp: { name: 'Shop' },
  user: { id: 'AQ', name: 'alex', displayName: 'Alex' },
  pubKeyCredParams: [
    { type: 'public-key', alg: -7 },
  ],
}
const ask = (type: Asked['type'], publicKey: object, mediation?: string) => callOf({ type, mediation, publicKey })?.call ?? null

it('leaves large blob reads and writes to the browser', () => {
  for (const largeBlob of [
    { read: true },
    { write: '' },
  ]) {
    expect(ask('get', {
      challenge: 'AQID',
      extensions: { largeBlob },
    })).toBeNull()
  }
})

it('fills in what a website leaves out', () => {
  expect(ask('get', { challenge: 'AQID' })).toEqual({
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
  } satisfies SiteGet)
  expect(ask('create', {
    ...CREATE,
    pubKeyCredParams: [],
    extensions: { prf: {} },
  })).toEqual({
    type: 'create',
    rpId: null,
    rpName: 'Shop',
    challenge: 'AQID',
    user: { id: 'AQ', name: 'alex', displayName: 'Alex' },
    exclude: [],
    verification: 'preferred',
    timeout: null,
    prf: { eval: null },
    wantsCredProps: false,
  } satisfies SiteCreate)
})

it('ignores the address for old security keys, but knows that the website gave it', () => {
  const extensions = { appid: 'https://shop.example/keys', appidExclude: 'https://shop.example/keys' }
  expect(ask('get', { challenge: 'AQID', extensions })).toMatchObject({ wantsAppid: true })
  expect(ask('create', { ...CREATE, extensions })).toEqual(ask('create', CREATE))
})

it('reads prf values for single passkeys', () => {
  const allowCredentials = [
    { type: 'public-key', id: 'AAAA' },
  ]
  const prf = {
    evalByCredential: {
      AAAA: { first: 'AQ', second: 'Ag' },
    },
  }
  expect(ask('get', {
    challenge: 'AQID',
    allowCredentials,
    extensions: { prf },
  })).toMatchObject({
    allow: ['AAAA'],
    prfFor: prf.evalByCredential,
  })
  expect(ask('create', {
    ...CREATE,
    extensions: { prf },
  })).toBeNull()
})

it('checks the form again, without anything more in it', () => {
  const call = ask('create', CREATE)!
  expect(checkedCall({ ...call, origin: 'https://bank.example' })).toEqual(call)
  const user = { id: 'AQ', name: 'alex', displayName: 'Alex' }
  for (const wrong of [
    null,
    'text',
    [],
    {},
    { ...call, type: 'other' },
    { ...call, challenge: '' },
    { ...call, challenge: 'not/base64url' },
    {
      ...call,
      challenge: 'A'.repeat(1400),
    },
    { ...call, rpId: 7 },
    {
      ...call,
      rpId: 'x'.repeat(254),
    },
    { ...call, timeout: Number.NaN },
    { ...call, timeout: '1' },
    { ...call, verification: 'some' },
    {
      ...call,
      exclude: Array.from({ length: 201 }).fill('AQ'),
    },
    {
      ...call,
      exclude: [''],
    },
    {
      ...call,
      user: { ...user, id: '' },
    },
    {
      ...call,
      user: {
        ...user,
        id: 'A'.repeat(88),
      },
    },
    {
      ...call,
      user: { ...user, name: {} },
    },
    {
      ...call,
      prf: { eval: {} },
    },
    { ...call, wantsCredProps: 1 },
  ])
    expect(checkedCall(wrong), JSON.stringify(wrong)).toBeNull()
})

it('waits between 2 and 10 minutes, and for an autofill request as long as the page is there', () => {
  const minutes = (timeout: number | null) => limitOf({
    ...ask('create', CREATE)!,
    timeout,
  }) / 60_000
  expect([null, 0, 180_000, 1e12].map(minutes)).toEqual([5, 2, 3, 10])
  expect(limitOf(ask('get', { challenge: 'AQID', timeout: 1 }, 'conditional')!)).toBeGreaterThan(24 * 3_600_000)
})

it('reports unsupported optional largeBlob and leaves required or unknown modes to the browser', () => {
  const create = (support: string) => ask('create', {
    ...CREATE,
    extensions: {
      largeBlob: { support },
    },
  })
  expect(create('preferred')).toMatchObject({ wantsLargeBlob: true })
  expect(create('required')).toBeNull()
  expect(create('other')).toBeNull()
})
