import type { Core, NewEntry, Vault } from '@y3p/core'
import type { CodeItem, Importer } from './index'
import { Buffer } from 'node:buffer'
import { createHash, createPublicKey, verify } from 'node:crypto'
import { loadCore, toUtf8 } from '@y3p/core'
import { beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { loadImport, toNewEntry } from './index'
import { draw, file, LINK } from './testing'

// This package together with the core: what it reads goes into a vault, and it reads what the core draws.

let core: Core
let importer: Importer
beforeAll(async () => {
  [core, importer] = await Promise.all([
    loadCore(),
    loadImport(),
  ])
})

let vault: Vault
beforeEach(() => {
  ({ vault } = core.createVault({
    password: toUtf8('horse-battery'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: null,
    clock: { storageMs: null, jumpedMs: 0n },
  }))
})

const ITEM: CodeItem = {
  name: toUtf8('GitHub'),
  account: null,
  notes: null,
  websites: [],
  secret: toUtf8('12345'),
  algorithm: 'sha1',
  digits: 6,
  period: 30,
}

describe('toNewEntry', () => {
  it('gives the edits for all values', () => {
    const notes = toUtf8('Second phone')
    const item: CodeItem = {
      name: toUtf8('\uFEFFTiệm '),
      account: toUtf8('minh'),
      notes,
      websites: [
        toUtf8('banh.example'),
      ],
      secret: toUtf8('12345'),
      algorithm: 'sha512',
      digits: 8,
      period: 60,
    }
    const { entry, leftOut } = toNewEntry(item)
    expect(leftOut).toEqual([])
    expect(entry).toEqual({
      kind: 'code',
      edits: [
        { type: 'name', value: '\uFEFFTiệm ' },
        {
          type: 'otp',
          secret: item.secret,
          algorithm: 'sha512',
          digits: 8,
          period: 60,
        },
        { type: 'account', value: 'minh' },
        { type: 'notes', value: notes },
        { type: 'addWebsite', address: 'https://banh.example', subdomains: false },
      ],
    } satisfies NewEntry)
  })

  it('leaves out what is missing', () => {
    const { entry } = toNewEntry(ITEM)
    expect(entry.edits.map(({ type }) => type)).toEqual(['name', 'otp'])
  })

  it('brings websites into the written form, and names those that have none', () => {
    const websites = [
      'GitHub.com',
      'https://github.com/login',
      'http://shop.example',
      'localhost:3000',
      'bücher.example',
      'two words',
      '',
    ]
    const { entry, leftOut } = toNewEntry({
      ...ITEM,
      websites: websites.map(toUtf8),
    })
    const added = entry.edits.filter(({ type }) => type === 'addWebsite')
    expect(added).toEqual([
      'https://github.com',
      'http://localhost:3000',
      'https://xn--bcher-kva.example',
    ].map(address => ({ type: 'addWebsite', address, subdomains: false })))
    expect(leftOut).toEqual([
      'http://shop.example',
      'two words',
      '',
    ])
    expect(vault.lookFor([entry])).toEqual([
      { type: 'no' },
    ])
  })
})

describe('adding to a vault', () => {
  it('leaves out a website that is only too long as an address', () => {
    const letters = (count: number) => ({
      ...ITEM,
      websites: [
        toUtf8('n'.repeat(count)),
      ],
    })
    // With `https://` in front, these are 2,048 and 2,049 bytes.
    const [most, more] = [
      toNewEntry(letters(2040)),
      toNewEntry(letters(2041)),
    ]
    expect([most.leftOut.length, more.leftOut.length]).toEqual([0, 1])
    vault.addEntries([most.entry, more.entry])
    expect(vault.list().map(({ websites }) => websites.length).sort()).toEqual([0, 1])
  })

  it('takes GitHub::github.com of authenticator.cc', () => {
    const backup = {
      a: {
        account: 'alex',
        hash: 'a',
        index: 0,
        issuer: 'GitHub::github.com',
        secret: 'GEZDGNBV',
        type: 'totp',
      },
    }
    const { entries: [item] } = importer.readFile(toUtf8(JSON.stringify(backup)), null)
    vault.addEntries([
      toNewEntry(item!).entry,
    ])
    expect(vault.list()).toMatchObject([
      {
        kind: 'code',
        name: 'GitHub',
        account: 'alex',
        websites: [
          { address: 'https://github.com', subdomains: false },
        ],
      },
    ])
  })

  it.each([
    ['twofas-schema-4.2fas'],
    ['authenticator-8.0.2.json'],
  ])('takes everything of %s, and knows it the second time', (name) => {
    const { entries: items } = importer.readFile(file(name), null)
    const entries = items.map(item => toNewEntry(item).entry)
    expect(vault.lookFor(entries).map(({ type }) => type)).toEqual(items.map(() => 'no'))
    const ids = vault.addEntries(entries)
    expect(vault.lookFor(entries)).toEqual(ids.map(id => ({ type: 'same', id })))
  })

  it('knows an entry that was typed by hand', () => {
    const id = vault.addEntry('code', [
      { type: 'name', value: 'Something else' },
      {
        type: 'otp',
        secret: core.readSetupKey(toUtf8('gezd gnbv')),
        algorithm: 'sha1',
        digits: 6,
        period: 30,
      },
    ])
    const { entries: [item] } = importer.readText(toUtf8(LINK))
    expect(vault.lookFor([
      toNewEntry(item!).entry,
    ])).toEqual([
      { type: 'same', id },
    ])
  })
})

describe('a list of passwords', () => {
  it('goes into a vault as the vault wrote it, and is known the second time', () => {
    // The two rows of Forum are what `spec/export.md` says about an entry with two websites.
    const csv = [
      'name,url,username,password,note',
      'Forum,https://a.example,alex,"a ""quoted"", one","two\nlines"',
      'Forum,https://b.example,alex,"a ""quoted"", one","two\nlines"',
      'Shop,http://shop.example,alex, x ,',
      '',
    ].join('\r\n')
    const { entries: items, refused } = importer.readFile(toUtf8(csv), null)
    expect(refused).toEqual([])
    const read = items.map(toNewEntry)
    expect(read.map(({ leftOut }) => leftOut)).toEqual([
      [],
      ['http://shop.example'],
    ])
    const entries = read.map(({ entry }) => entry)
    expect(vault.lookFor(entries).map(({ type }) => type)).toEqual(['no', 'no'])
    const ids = vault.addEntries(entries)
    expect(vault.lookFor(entries)).toEqual(ids.map(id => ({ type: 'same', id })))
    expect(vault.list().find(({ name }) => name === 'Forum')).toMatchObject({
      kind: 'password',
      account: 'alex',
      websites: [
        { address: 'https://a.example', subdomains: false },
        { address: 'https://b.example', subdomains: false },
      ],
    })
    const valueOf = (id: Uint8Array, field: 'password' | 'notes') => vault.reveal(id, field).map(({ value }) => value)
    expect(valueOf(ids[0]!, 'password')).toEqual(['a "quoted", one'])
    expect(valueOf(ids[0]!, 'notes')).toEqual(['two\nlines'])
    expect(valueOf(ids[1]!, 'password')).toEqual([' x '])
  })

  it('names the columns that it does not read', () => {
    const read = (csv: string) => importer.readFile(toUtf8(csv), null).unread
    expect(read('name,password,folder\nForum,x,Work\n')).toEqual([
      toUtf8('folder'),
    ])
    expect(read('name,password,folder\nForum,x,\n')).toBeUndefined()
  })
})

it('brings a login of Bitwarden into a vault, with its earlier passwords', () => {
  const { entries: [login] } = importer.readFile(file('bitwarden.json'), null)
  const { entry, leftOut, earlier } = toNewEntry(login!)
  expect(leftOut).toEqual([
    'androidapp://example.northwind.app',
  ])
  expect(earlier).toEqual(['the oldest', 'the one before'].map(value => ({
    type: 'password',
    value: toUtf8(value),
  })))
  expect(entry.edits.some(({ type }) => type === 'iconHue')).toBe(false)
  vault.addEntries([entry])
  expect(vault.list()[0]!.websites.toSorted((a, b) => a.address < b.address
    ? -1
    : 1)).toMatchObject([
    { address: 'https://exact.northwind.example', subdomains: false },
    { address: 'https://host.northwind.example:8443', subdomains: false },
    { address: 'https://mail.northwind.example', subdomains: true },
    { address: 'https://northwind.example', subdomains: false },
  ])
})

it('signs in with a passkey from a password-protected Bitwarden export', () => {
  const { entries: [login] } = importer.readFile(file('bitwarden-passkey-password.json'), toUtf8('invented'))
  const { entry } = toNewEntry(login!)
  const [id] = vault.addEntries([entry])
  expect(vault.lookFor([entry])).toEqual([
    { type: 'same', id },
  ])
  const assertion = vault.signIn(id!, {
    rpId: 'forum.example',
    origin: 'https://forum.example',
    challenge: toUtf8('invented challenge'),
    topOrigin: null,
    prf: null,
  })
  expect(assertion.credentialId.toHex()).toBe('000102030405460788090a0b0c0d0e0f')
  expect(assertion.userHandle.toHex()).toBe('00fffe')
  const data = Buffer.from(assertion.authenticatorData)
  expect(data.readUInt32BE(33)).toBeGreaterThan(5)
  // The public point of the invented credential, as the website would have saved it.
  const key = createPublicKey({
    format: 'jwk',
    key: {
      kty: 'EC',
      crv: 'P-256',
      x: 'UVw9brnjlrkE0_7Kf1T9zQzB6Ze_N13KUVrQpsO0A18',
      y: 'RTa-OlDzGPv5pUdZAqIhUCvvDVfgjFOyzApW8X2fk1Q',
    },
  })
  const hash = createHash('sha256').update(assertion.clientData).digest()
  expect(verify('sha256', Buffer.concat([data, hash]), key, assertion.signature)).toBe(true)
})

it('keeps the spaces around a user name of Bitwarden', () => {
  const csv = 'name,login_uri,login_username,login_password\nForum,, alex ,one\n'
  const { entries: [login] } = importer.readFile(toUtf8(csv), null)
  const { entry } = toNewEntry(login!)
  const [id] = vault.addEntries([entry])
  expect(vault.list()[0]!.account).toBe(' alex ')
  expect(vault.lookFor([entry])).toEqual([
    { type: 'same', id },
  ])
})

it('reads the kits that the core draws', () => {
  const approval = {
    credential: {
      type: 'password',
      password: toUtf8('horse-battery'),
      secretKey: vault.secretKey(),
    },
  } as const
  const { code } = vault.newKit(approval, 'normal')
  // Without the hash of a password for each
  const byKit = {
    credential: {
      type: 'kit',
      code: toUtf8(code),
    },
    old: vault.seal(null).file,
  } as const
  for (let round = 0; round < 100; round++) {
    // Only the password gives a strict one.
    const { code } = round % 10 === 0
      ? vault.newKit(approval, 'strict')
      : vault.newKit(byKit, 'normal')
    const { rgba, width, height } = draw(undefined, undefined, core.drawKit(toUtf8(code)))
    for (const kind of ['page', 'camera'] as const) {
      expect(importer.readPicture(rgba, width, height, kind), code).toEqual([
        toUtf8(code),
      ])
    }
  }
})
