import type { PlainFormat } from '@local/ui'
import type { Core, EntrySummary, Vault } from '@y3p/core'
import type { CodeItem } from '@y3p/import'
import type { Vaults } from '../vault/client'
import type { Saving } from '../vault/operations'
import { Buffer } from 'node:buffer'
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { loadCore, toUtf8 } from '@y3p/core'
import { loadImport, toNewEntry } from '@y3p/import'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { forge } from '../../../../packages/core/src/testing'
import { addEntries } from '../import/add'
import { ownerOf } from '../store/testing'
import { giveKeys, Keys } from '../vault/locks'
import { VaultError } from '../vault/protocol'
import { CLOCK } from '../vault/unlock'
import { exportPlain, partsOf, passkeysOf, plainFile } from './plain'
import { withUnknown } from './testing'

// What `spec/export.md` says.

type EntryEdit = Parameters<Vault['addEntry']>[1][number]

const SECRET = toUtf8('12345678901234567890')
const BASE32 = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ'
function otp(more = {}): EntryEdit {
  return {
    type: 'otp',
    secret: SECRET,
    algorithm: 'sha1',
    digits: 6,
    period: 30,
    ...more,
  }
}
const name = (value: string): EntryEdit => ({ type: 'name', value })
function passkey(more = {}): EntryEdit {
  return {
    type: 'sitePasskey',
    credentialId: Uint8Array.of(0, 255, 254),
    algorithm: 1,
    privateKey: Uint8Array.from({ length: 32 }, (_, at) => at + 1),
    prfSecret: new Uint8Array(32).fill(7),
    countsByTime: false,
    rpId: 'forum.example',
    userHandle: Uint8Array.of(0, 255, 254),
    userName: 'alex',
    displayName: 'Alex “ü”',
    createdMs: 1_709_251_198_123n,
    ...more,
  }
}

let core: Core
let vault: Vault
beforeEach(async () => {
  core = await loadCore()
  vault = await newVault()
})
/** As after the password for an export as JSON */
function openAll(): void {
  const keys = new Keys()
  keys.holdAll(vault.openLock(ownerOf(vault)), passkeysOf(vault, ownerOf(vault)))
  giveKeys(vault, keys)
}
async function newVault(): Promise<Vault> {
  return core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: null,
    clock: { storageMs: null, jumpedMs: 0n },
  }).vault
}

const text = (format: PlainFormat) => new TextDecoder().decode(plainFile(vault, format))
const json = () => JSON.parse(text('json'))
/** As if a later version had written this into the entry. */
function changeInList(id: Uint8Array, change: Partial<EntrySummary>): void {
  const list = vault.list.bind(vault)
  vault.list = () => list().map(entry => entry.id.toHex() === id.toHex()
    ? {
        ...entry,
        ...change,
      }
    : entry)
}

const codeId = (number: number) => new Uint8Array(16).fill(number)
function recoveryCodes(...texts: string[]) {
  return {
    type: 'siteRecoveryCodes' as const,
    codes: texts.map((text, i) => ({
      id: codeId(i),
      text: toUtf8(text),
      used: false,
    })),
  }
}

it('writes everything of an entry, with earlier versions and the trash', () => {
  const id = vault.addEntry('password', [
    name('Forum “ü” \n 🔑'),
    { type: 'account', value: 'alex' },
    {
      type: 'password',
      value: toUtf8('first'),
    },
    {
      type: 'notes',
      value: toUtf8('two\nlines'),
    },
    { type: 'addWebsite', address: 'https://forum.example', subdomains: true },
    recoveryCodes('a1', 'b2'),
  ])
  vault.edit(id, [
    {
      type: 'siteRecoveryCodeUsed',
      id: codeId(1),
    },
  ])
  vault.edit(id, [
    recoveryCodes('c3', 'd4'),
    {
      type: 'password',
      value: toUtf8('second'),
    },
  ])
  vault.trash(id)
  const { exportedAt, entries, ...rest } = json()
  expect(rest).toEqual({
    format: 'y3p-export',
    version: 1,
    vault: 'Home',
    complete: true,
  })
  expect(Date.parse(exportedAt)).toBeGreaterThan(Date.now() - 60_000)
  expect(entries).toEqual([
    {
      type: 'password',
      complete: true,
      name: 'Forum “ü” \n 🔑',
      account: 'alex',
      websites: [
        { address: 'https://forum.example', subdomains: true },
      ],
      password: 'second',
      passkey: null,
      token: null,
      expiresOn: null,
      code: null,
      notes: 'two\nlines',
      icon: null,
      iconHue: null,
      changedAt: expect.stringMatching(/^\d{4}-\d\d-\d\dT[\d:.]+Z$/),
      inTrash: true,
      inTrashSince: expect.stringMatching(/^\d{4}-\d\d-\d\dT[\d:.]+Z$/),
      recoveryCodes: [
        { code: 'c3', used: false },
        { code: 'd4', used: true },
      ],
      earlierRecoveryCodes: [
        {
          codes: [
            { code: 'a1', used: false },
            { code: 'b2', used: true },
          ],
          changedAt: expect.stringMatching(/^\d{4}-/),
          conflicting: false,
        },
      ],
      earlier: [
        {
          field: 'password',
          value: 'first',
          changedAt: expect.stringMatching(/^\d{4}-/),
          conflicting: false,
        },
      ],
    },
  ])
})

it('writes tokens with their end, and codes with their link', () => {
  vault.addEntry('token', [
    name('Registry'),
    {
      type: 'token',
      value: toUtf8('invented-token'),
    },
    { type: 'tokenExpiry', value: 20_820n } as EntryEdit,
  ])
  const code = vault.addEntry('code', [
    name('GitHub'),
    otp({ algorithm: 'sha256', digits: 8, period: 60 }),
  ])
  vault.edit(code, [
    otp(),
  ])
  const entries = json().entries as { type: string, earlier: unknown[], code: unknown }[]
  expect(entries.find(({ type }) => type === 'token')).toMatchObject({ token: 'invented-token', expiresOn: '2027-01-02', code: null })
  expect(entries.find(({ type }) => type === 'code')).toMatchObject({
    code: {
      secret: BASE32,
      algorithm: 'SHA1',
      digits: 6,
      period: 30,
      link: `otpauth://totp/GitHub?secret=${BASE32}&algorithm=SHA1&digits=6&period=30&issuer=GitHub`,
    },
    earlier: [
      {
        field: 'code',
        value: {
          secret: BASE32,
          algorithm: 'SHA256',
          digits: 8,
          period: 60,
        },
        conflicting: false,
      },
    ],
  })
})

it('writes links that our own reader takes, with the same names and settings', async () => {
  const all = [
    ['GitHub', 'alex@mail.example', {}],
    [
      'A & B: 100% “ü” ?#/+',
      'alex + co',
      { algorithm: 'sha512', digits: 8, period: 60 },
    ],
    [
      'Only a name',
      null,
      { algorithm: 'sha256', digits: 7 },
    ],
  ] as const
  for (const [title, account, settings] of all) {
    vault.addEntry('code', [
      name(title),
      otp(settings),
      ...account
        ? [
            { type: 'account' as const, value: account },
          ]
        : [],
    ])
  }
  vault.addEntry('password', [
    name('No code'),
    {
      type: 'password',
      value: toUtf8('invented'),
    },
  ])
  vault.addEntry('code', [
    name('Empty'),
  ])
  vault.trash(vault.addEntry('code', [
    name('In the trash'),
    otp(),
  ]))
  expect(partsOf(vault, 'json')).toEqual({
    entries: 5,
    trash: 1,
    codes: 3,
    passwords: 1,
    omittedPasskeys: 0,
    omittedRecoveryCodes: 0,
    unreadablePasskeys: [],
    leftOut: [],
    hasUnknown: false,
    locked: 0,
    unreadable: [],
  })

  const lines = text('links')
  expect(lines.split('\n')).toHaveLength(4)
  const importer = await loadImport()
  const { entries: items, refused } = importer.readText(toUtf8(lines))
  expect(refused).toEqual([])
  const read = (items as CodeItem[]).map(item => [
    new TextDecoder().decode(item.name),
    item.account && new TextDecoder().decode(item.account),
    item.algorithm,
    item.digits,
    item.period,
    item.secret.toHex(),
  ])
  expect(read.sort()).toEqual(all.map(([title, account, settings]) => {
    const { algorithm, digits, period } = {
      algorithm: 'sha1',
      digits: 6,
      period: 30,
      ...settings,
    }
    return [
      title,
      // Alone in the label, the name is an account for every reader.
      account ?? title,
      algorithm,
      digits,
      period,
      SECRET.toHex(),
    ]
  }).sort())
})

it('writes passwords as Chrome does, with a row for each website', () => {
  const add = (title: string, password: string, ...more: EntryEdit[]) => vault.addEntry('password', [
    name(title),
    {
      type: 'password',
      value: toUtf8(password),
    },
    ...more,
  ])
  add('Forum, “ü”', ' a "quoted", one ', { type: 'account', value: 'alex' }, {
    type: 'notes',
    value: toUtf8('two\nlines'),
  }, { type: 'addWebsite', address: 'https://a.example', subdomains: false }, { type: 'addWebsite', address: 'https://b.example', subdomains: true })
  add('Alone', '=1+1')
  vault.trash(add('In the trash', 'gone'))
  vault.addEntry('code', [
    name('A code'),
    otp(),
  ])
  vault.addEntry('password', [
    name('Empty'),
  ])
  const row = (address: string) => `"Forum, “ü”",${address},alex," a ""quoted"", one ","two\nlines"\r\n`
  const file = text('csv')
  const [header, ...rows] = file.split(/(?<=\r\n)/)
  expect(header).toBe('name,url,username,password,note\r\n')
  expect(rows.sort()).toEqual([
    row('https://a.example'),
    row('https://b.example'),
    'Alone,,,=1+1,\r\n',
  ].sort())
  expect(partsOf(vault, 'json')).toMatchObject({ entries: 4, passwords: 2, codes: 1 })
})

it('says what only a later version understands', () => {
  const unknown = vault.addEntry('password', [
    name('Passkey'),
    {
      type: 'password',
      value: toUtf8('invented'),
    },
  ])
  const partly = vault.addEntry('password', [
    name('Forum'),
    {
      type: 'password',
      value: toUtf8('known'),
    },
  ])
  changeInList(unknown, { kind: null })
  changeInList(partly, { hasUnknownFields: true })
  expect(partsOf(vault, 'json')).toMatchObject({
    entries: 1,
    leftOut: expect.arrayContaining(['Passkey', 'Forum']),
  })
  const { complete, entries } = json()
  expect(complete).toBe(false)
  expect(entries).toHaveLength(2)
  expect(entries).toContainEqual(expect.objectContaining({
    type: 'unknown',
    name: 'Passkey',
    complete: false,
    password: null,
    earlier: [],
  }))
  expect(entries).toContainEqual(expect.objectContaining({
    type: 'password',
    name: 'Forum',
    complete: false,
    password: 'known',
  }))
})

/** The same vault from its file, after somebody with the key changed that. */
async function reopen(minReader?: number, change?: (plain: Uint8Array) => void): Promise<Vault> {
  const { file } = vault.seal(null)
  const reader = minReader ?? new DataView(file.buffer, file.byteOffset).getUint16(39)
  return (await loadCore()).restoreBackup({
    file: forge(file, vault.sessionKey(), reader, change),
    credential: {
      type: 'sessionKey',
      key: vault.sessionKey(),
    },
    deviceName: 'Phone',
    clock: CLOCK,
  }).vault
}

it('writes the secrets that an entry has from another type, after a merge of the two', async () => {
  const id = vault.addEntry('password', [
    name('Shop'),
    {
      type: 'password',
      value: toUtf8('of the password'),
    },
  ])
  vault = await reopen(undefined, (plain) => {
    // After the id: the start of the map, the key 1, and the type.
    const at = Buffer.from(plain).indexOf(id) + id.length
    expect([
      ...plain.subarray(at + 1, at + 3),
    ]).toEqual([1, 2])
    plain[at + 2] = 3
  })
  expect(json()).toMatchObject({
    complete: true,
    entries: [
      { type: 'token', password: 'of the password' },
    ],
  })
})

it('writes a code beside a password', async () => {
  const id = vault.addEntry('code', [
    name('Shop'),
    otp(),
  ])
  vault = await reopen(undefined, plain => plain[Buffer.from(plain).indexOf(id) + id.length + 2] = 2)
  expect(json()).toMatchObject({
    entries: [
      {
        type: 'password',
        code: { secret: BASE32 },
      },
    ],
  })
  expect(partsOf(vault, 'links').codes).toBe(1)
  expect(text('links')).toContain(`secret=${BASE32}`)
})

it('is never complete for a vault that needs a later version', async () => {
  vault.addEntry('code', [
    name('Shop'),
    otp(),
  ])
  vault = await reopen(2)
  expect(json()).toMatchObject({
    complete: false,
    entries: [
      { complete: true },
    ],
  })
  expect(partsOf(vault, 'json')).toMatchObject({ codes: 1, hasUnknown: true })
})

it('is not complete if something belongs to no entry', async () => {
  vault.addEntry('code', [
    name('Shop'),
    otp(),
  ])
  const key = vault.sessionKey()
  vault = (await loadCore()).restoreBackup({
    file: withUnknown(vault.seal(null).file, key),
    credential: { type: 'sessionKey', key },
    deviceName: '',
    clock: CLOCK,
  }).vault
  expect(vault.isReadOnly()).toBe(false)
  expect(json()).toMatchObject({
    complete: false,
    entries: [
      { complete: true },
    ],
  })
  expect(partsOf(vault, 'json')).toMatchObject({ leftOut: [], hasUnknown: true })
})

it('writes both sides of a conflict', async () => {
  const id = vault.addEntry('password', [
    name('Shop'),
    {
      type: 'password',
      value: toUtf8('left'),
    },
  ])
  const reveal = vault.reveal.bind(vault)
  vault.reveal = (entry, field) => reveal(entry, field).flatMap(version => [
    { ...version, conflicting: true },
    {
      ...version,
      value: 'right',
      current: false,
      conflicting: true,
    },
  ])
  expect(id).toHaveLength(16)
  expect(json().entries[0]).toMatchObject({
    password: 'left',
    earlier: [
      { field: 'password', value: 'right', conflicting: true },
    ],
  })
})

it('writes dates at the edges', () => {
  const id = vault.addEntry('token', [
    name('Old'),
    {
      type: 'token',
      value: toUtf8('invented'),
    },
  ])
  const read = (change: Partial<EntrySummary>) => {
    const { list } = vault
    changeInList(id, change)
    const [entry] = json().entries
    vault.list = list
    return entry
  }
  expect(read({ tokenExpiry: 0n }).expiresOn).toBe('1970-01-01')
  expect(read({ tokenExpiry: 3_000_000n }).expiresOn).toMatch(/^\+010183-\d\d-\d\d$/)
  expect(read({ inTrash: 2n ** 60n })).toMatchObject({ inTrash: true, inTrashSince: null })
})

describe('entries with the extra lock', () => {
  function addLocked(): Uint8Array {
    const id = vault.addEntry('password', [
      name('Forum'),
      {
        type: 'password',
        value: toUtf8('first'),
      },
      {
        type: 'notes',
        value: toUtf8('some notes'),
      },
    ])
    vault.edit(id, [
      {
        type: 'password',
        value: toUtf8('second'),
      },
    ])
    const lock = vault.openLock(ownerOf(vault))
    vault.lockEntry(lock.entry(id))
    lock.wipe()
    return id
  }

  it('are counted without the key, and written like all others with it', () => {
    addLocked()
    vault.addEntry('code', [
      name('GitHub'),
      otp(),
    ])
    expect(() => partsOf(vault, 'json')).toThrow('Locked')
    expect(() => text('json')).toThrow('Locked')
    expect(() => text('csv')).toThrow('Locked')
    // No code has the lock.
    expect(text('links')).toContain('GitHub')
    openAll()
    for (const format of ['json', 'csv', 'links'] as const) {
      expect(partsOf(vault, format)).toMatchObject({
        entries: 2,
        passwords: 1,
        codes: 1,
        locked: format === 'links'
          ? 0
          : 1,
        unreadable: [],
      })
    }
    expect(json()).toMatchObject({ complete: true })
    expect(json().entries.find(({ name }: any) => name === 'Forum')).toMatchObject({
      complete: true,
      password: 'second',
      notes: 'some notes',
      earlier: [
        { field: 'password', value: 'first' },
      ],
    })
    expect(text('csv')).toContain('Forum,,,second,some notes')
  })

  it.each([
    [
      'the notes',
      0,
      { notes: null, password: 'second' },
      1,
    ],
    [
      'the password in use',
      1,
      { notes: 'some notes', password: null },
      1,
    ],
    [
      'an earlier password',
      2,
      { notes: 'some notes', password: 'second' },
      0,
    ],
  ])('are not complete if %s does not open', (_, at, values, earlier) => {
    const id = addLocked()
    // The sealed values are byte strings of 104 bytes, and the one in use is not always written first.
    const key = vault.sessionKey()
    const { file } = vault.seal(null)
    const lock = vault.openLock(ownerOf(vault))
    const broken = [0, 1, 2].map(nth => core.restoreBackup({
      file: forge(file, key, 1, (plain) => {
        const sealed = [
          ...plain.keys(),
        ].filter(at => plain[at] === 0x58 && plain[at + 1] === 104)
        plain[sealed[nth]! + 50]! ^= 1
      }),
      credential: { type: 'sessionKey', key },
      deviceName: '',
      clock: CLOCK,
    }).vault)
    const isBroken = (vault: Vault, field: 'notes' | 'password', nth: number) => vault.revealLocked(lock.entry(id), field)[nth]!.unreadable
    vault = broken.find(vault => at === 0
      ? isBroken(vault, 'notes', 0)
      : isBroken(vault, 'password', at - 1))!
    vault.addEntry('password', [
      name('Shop'),
      {
        type: 'password',
        value: toUtf8('invented-password'),
      },
    ])
    openAll()
    expect(partsOf(vault, 'json')).toMatchObject({
      locked: 1,
      unreadable: ['Forum'],
      leftOut: [],
      passwords: 2,
    })
    expect(partsOf(vault, 'csv')).toMatchObject(at === 2
      ? { locked: 1, unreadable: [], passwords: 2 }
      : {
          locked: 0,
          unreadable: ['Forum'],
          passwords: 1,
        })
    expect(partsOf(vault, 'links')).toMatchObject({ locked: 0, unreadable: [], codes: 0 })
    const all = json()
    expect(all.complete).toBe(false)
    const [forum, shop] = ['Forum', 'Shop'].map(wanted => all.entries.find(({ name }: any) => name === wanted))
    expect(forum).toMatchObject({ complete: false, ...values })
    expect(forum.earlier).toHaveLength(earlier)
    expect(shop.complete).toBe(true)
    expect(text('csv').split('\r\n')).toHaveLength(at === 2
      ? 4
      : 3)
  })
})

describe('the file', () => {
  const DATA = toUtf8('invented contents')
  afterEach(() => void vi.unstubAllGlobals())

  function make({ picked = 'export.json', fails, reads = DATA }: { picked?: string | null, fails?: 'plainParts' | 'plainFile', reads?: Uint8Array } = {}) {
    const steps: string[] = []
    vi.stubGlobal('window', {
      showSaveFilePicker: async () => {
        steps.push('pick')
        if (picked === null)
          throw new DOMException('Cancelled', 'AbortError')
        return {
          name: picked,
          createWritable: async () => ({
            write: async () => void steps.push('write'),
            close: async () => {},
          }),
          getFile: async () => new Blob([
            new Uint8Array(reads),
          ]),
        }
      },
    })
    const vaults = {
      views: {
        value: [
          { number: 1, open: true },
        ],
      },
      doubtExport: async () => void steps.push('doubt'),
      run: async (_number: number, name: string) => {
        if (name === fails)
          throw new VaultError('NotOpen')
        return DATA
      },
    } as unknown as Vaults
    return {
      steps,
      run: () => exportPlain(vaults, 1, 'json'),
    }
  }

  it('is saved only after it was read back', async () => {
    const { steps, run } = make()
    expect(await run()).toEqual({ state: 'saved', file: 'export.json' })
    expect(steps).toEqual(['pick', 'write'])
    await expect(make({
      reads: toUtf8('invented'),
    }).run()).rejects.toMatchObject({ code: 'ReadBack' })
  })

  it('is nothing if the user cancels', async () => {
    const { steps, run } = make({ picked: null })
    expect(await run()).toBe(null)
    expect(steps).toEqual(['pick'])
  })

  it('was not written if the vault locks, because Chrome has emptied what was there', async () => {
    await expect(make({ fails: 'plainFile' }).run()).rejects.toMatchObject({ code: 'WriteBackup' })
  })

  it('picks no file, which Chrome would empty, if the vault or the key is gone before', async () => {
    const { steps, run } = make({ fails: 'plainParts' })
    await expect(run()).rejects.toMatchObject({ code: 'NotOpen' })
    expect(steps).toEqual([])
  })

  it('makes an earlier backup doubtful if it takes its place', async () => {
    const { steps, run } = make({ picked: 'y3p-2026-12-01-0900-7M2K.y3p' })
    await run()
    expect(steps).toEqual(['pick', 'doubt', 'write'])
  })
})

describe('passkeys of websites', () => {
  it('come back byte for byte, also from a locked entry and the trash', async () => {
    const both = vault.addEntry('password', [
      name('Both'),
      {
        type: 'password',
        value: toUtf8('invented'),
      },
      passkey(),
    ])
    vault.addEntry('password', [
      name('Only'),
      passkey({
        credentialId: Uint8Array.of(1),
        prfSecret: null,
        countsByTime: true,
        userHandle: new Uint8Array(),
        userName: '',
        displayName: '',
      }),
    ])
    vault.trash(vault.addEntry('password', [
      name('Trashed'),
      passkey({
        credentialId: Uint8Array.of(2),
      }),
    ]))
    const lock = vault.openLock(ownerOf(vault))
    vault.lockEntry(lock.entry(both))
    lock.wipe()
    openAll()
    expect(partsOf(vault, 'json')).toMatchObject({ omittedPasskeys: 0, unreadablePasskeys: [] })
    // Without the trash, as in these files.
    for (const format of ['csv', 'links'] as const)
      expect(partsOf(vault, format).omittedPasskeys).toBe(2)
    const passkeys = () => {
      const { complete, entries } = json()
      expect(complete).toBe(true)
      return Object.fromEntries(entries.map(({ name, passkey }: any) => [name, passkey]))
    }
    const before = passkeys()
    expect(before.Both).toEqual({
      credentialId: 'AP_-',
      algorithm: 'ES256',
      privateKey: 'MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgAQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyChRANCAARRXD1uueOWuQTT_sp_VP3NDMHpl783XcpRWtCmw7QDX0U2vjpQ8xj7-aVHWQKiIVAr7w1X4IxTsswKVvF9n5NU',
      prfSecret: 'BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc',
      counter: 'zero',
      rpId: 'forum.example',
      userHandle: 'AP_-',
      userName: 'alex',
      userDisplayName: 'Alex “ü”',
      createdAt: '2024-02-29T23:59:58.123Z',
    })
    expect(before.Only).toMatchObject({ prfSecret: null, counter: 'time', userHandle: '' })

    const { entries, refused } = (await loadImport()).readFile(plainFile(vault, 'json'), null)
    expect(refused).toEqual([])
    vault = await newVault()
    vault.addEntries(entries.map(item => toNewEntry(item).entry))
    openAll()
    expect(passkeys()).toEqual(before)
  })

  it('that cannot be written are named, and the file is not complete', () => {
    vault.addEntry('password', [
      name('Later'),
      passkey({ algorithm: 2 }),
    ])
    vault.addEntry('password', [
      name('Fine'),
      passkey(),
    ])
    openAll()
    expect(partsOf(vault, 'json').unreadablePasskeys).toEqual(['Later'])
    const { complete, entries } = json()
    expect(complete).toBe(false)
    expect(Object.fromEntries(entries.map(({ name, complete, passkey }: any) => [
      name,
      [complete, !!passkey],
    ]))).toEqual({
      Later: [false, false],
      Fine: [true, true],
    })
  })

  it('wipes both secrets when the user leaves the export', () => {
    const id = vault.addEntry('password', [
      passkey(),
    ])
    const keys = new Keys()
    const exported = passkeysOf(vault, ownerOf(vault))
    const { privateKey, prfSecret } = exported[id.toHex()]!
    keys.holdAll(vault.openLock(ownerOf(vault)), exported)
    expect(privateKey.some(Boolean)).toBe(true)
    expect(prfSecret!.some(Boolean)).toBe(true)
    keys.dropAll()
    expect(keys.forExport(id.toHex())).toBeUndefined()
    expect(privateKey.some(Boolean)).toBe(false)
    expect(prfSecret!.some(Boolean)).toBe(false)
  })

  it('that came after the password was given stop the export', () => {
    openAll()
    vault.addEntry('password', [
      name('New'),
      passkey(),
    ])
    expect(() => partsOf(vault, 'json')).toThrow('Changed')
    expect(() => text('json')).toThrow('Changed')
    expect(partsOf(vault, 'csv').omittedPasskeys).toBe(1)
  })
})

it('comes back as it was, except for the dates', async () => {
  const forum = vault.addEntry('password', [
    name(' Forum “ü” \n 🔑 '),
    { type: 'account', value: 'alex' },
    { type: 'icon', value: 'star' },
    { type: 'iconHue', value: 0 },
    {
      type: 'password',
      value: toUtf8('\uFEFF first "quoted" '),
    },
    { type: 'addWebsite', address: 'https://a.example', subdomains: true },
    { type: 'addWebsite', address: 'https://b.example', subdomains: false },
  ])
  for (const text of ['second', '', 'third']) {
    vault.edit(forum, [
      {
        type: 'password',
        value: toUtf8(text),
      },
      {
        type: 'notes',
        value: toUtf8(`notes of ${text}`),
      },
    ])
  }
  // Emptied, so only earlier versions have something.
  vault.edit(forum, [
    {
      type: 'notes',
      value: new Uint8Array(),
    },
  ])
  const code = vault.addEntry('code', [
    name('GitHub'),
    otp({ algorithm: 'sha256', digits: 8, period: 60 }),
  ])
  for (const period of [
    31,
    32,
    33,
    34,
    35,
    36,
    37,
    38,
    39,
    40,
    41,
    42,
  ]) {
    vault.edit(code, [
      otp({ period }),
    ])
  }
  vault.addEntry('token', [
    name('Registry'),
    {
      type: 'token',
      value: toUtf8('invented-token'),
    },
    { type: 'tokenExpiry', value: 20_820n } as EntryEdit,
  ])
  vault.addEntry('code', [
    name('Empty'),
  ])
  vault.trash(vault.addEntry('code', [
    name('In the trash'),
    otp({ digits: 7 }),
  ]))
  const comparable = () => (json().entries as any[])
    .map(({ changedAt, inTrash, inTrashSince, earlier, ...entry }) => ({
      ...entry,
      earlier: earlier.map(({ field, value }: any) => ({ field, value })),
    }))
    .sort((a, b) => a.name < b.name
      ? -1
      : 1)
  const before = comparable()
  expect(before.find(({ name }) => name === 'GitHub').earlier).toHaveLength(10)

  const { entries: items, refused } = (await loadImport()).readFile(plainFile(vault, 'json'), null)
  expect(refused).toEqual([])
  expect(items.filter(({ extra }) => extra!.inTrash).map(item => new TextDecoder().decode(item.name))).toEqual(['In the trash'])
  const entries = items.map((item) => {
    const { entry, leftOut, earlier } = toNewEntry(item)
    expect(leftOut).toEqual([])
    return { ...entry, earlier }
  })
  vault = await newVault()
  addEntries({ vault, changes: {} } as Saving, entries)
  expect(comparable()).toEqual(before)
  // The one without a code has nothing by which it could be known.
  expect(vault.lookFor(entries).map(({ type }) => type).sort()).toEqual([
    'same',
    'same',
    'same',
    'same',
    'sameName',
  ])
})

// `crates/y3p-client`, for the apps outside of a browser, writes the same files from this vault, and its tests compare
// them with these. After a change, `vitest -u` writes them again.
it.each([
  ['json', 'everything.json.fixture'],
  ['csv', 'passwords.csv'],
  ['links', 'codes.txt'],
] as const)('writes the same as the apps: %s', async (format, file) => {
  const files = path.resolve(import.meta.dirname, '../../../../crates/y3p-client/src/plain/files')
  const { backup, kit, password } = JSON.parse(readFileSync(path.join(files, 'vault.json'), 'utf8'))
  const restored = core.restoreBackup({
    file: Uint8Array.fromBase64(backup),
    credential: {
      type: 'kit',
      code: toUtf8(kit),
    },
    deviceName: 'Laptop',
    clock: CLOCK,
  })
  if (restored.type !== 'new')
    throw new TypeError('needs a newer version')
  vault = restored.vault
  const keys = new Keys()
  keys.holdAll(vault.openLock(ownerOf(vault, password)), passkeysOf(vault, ownerOf(vault, password)))
  giveKeys(vault, keys)
  vi.useFakeTimers({
    now: 1_798_821_659_662,
    toFake: ['Date'],
  })
  const written = text(format)
  vi.useRealTimers()
  await expect(written).toMatchFileSnapshot(path.join(files, file))
})
