import type { PlainFormat } from '@local/ui'
import type { EntrySummary, Vault } from '@y3p/core'
import type { CodeItem } from '@y3p/import'
import type { Vaults } from '../vault/client'
import type { Saving } from '../vault/operations'
import { Buffer } from 'node:buffer'
import { loadCore, toUtf8 } from '@y3p/core'
import { loadImport, toNewEntry } from '@y3p/import'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { forge } from '../../../../packages/core/src/testing'
import { addEntries } from '../import/add'
import { VaultError } from '../vault/protocol'
import { CLOCK } from '../vault/unlock'
import { exportPlain, partsOf, plainFile } from './plain'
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

let vault: Vault
beforeEach(async () => {
  vault = await newVault()
})
async function newVault(): Promise<Vault> {
  return (await loadCore()).createVault({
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
  ])
  vault.edit(id, [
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
      token: null,
      expiresOn: null,
      code: null,
      notes: 'two\nlines',
      icon: null,
      iconHue: null,
      changedAt: expect.stringMatching(/^\d{4}-\d\d-\d\dT[\d:.]+Z$/),
      inTrash: true,
      inTrashSince: expect.stringMatching(/^\d{4}-\d\d-\d\dT[\d:.]+Z$/),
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
  expect(partsOf(vault)).toEqual({
    entries: 5,
    trash: 1,
    codes: 3,
    passwords: 1,
    leftOut: [],
    hasUnknown: false,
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
  expect(partsOf(vault)).toMatchObject({ entries: 4, passwords: 2, codes: 1 })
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
  expect(partsOf(vault)).toMatchObject({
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
  expect(partsOf(vault).codes).toBe(1)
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
  expect(partsOf(vault)).toMatchObject({ codes: 1, hasUnknown: true })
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
  expect(partsOf(vault)).toMatchObject({ leftOut: [], hasUnknown: true })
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

describe('the file', () => {
  const DATA = toUtf8('invented contents')
  afterEach(() => void vi.unstubAllGlobals())

  function make({ picked = 'export.json', fails = false, reads = DATA }: { picked?: string | null, fails?: boolean, reads?: Uint8Array } = {}) {
    const steps: string[] = []
    vi.stubGlobal('window', {
      showSaveFilePicker: async () => {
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
      run: async () => {
        if (fails)
          throw new VaultError('Locked')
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
    expect(steps).toEqual(['write'])
    await expect(make({
      reads: toUtf8('invented'),
    }).run()).rejects.toMatchObject({ code: 'ReadBack' })
  })

  it('is nothing if the user cancels', async () => {
    const { steps, run } = make({ picked: null })
    expect(await run()).toBe(null)
    expect(steps).toEqual([])
  })

  it('was not written if the vault locks, because Chrome has emptied what was there', async () => {
    await expect(make({ fails: true }).run()).rejects.toMatchObject({ code: 'WriteBackup' })
  })

  it('makes an earlier backup doubtful if it takes its place', async () => {
    const { steps, run } = make({ picked: 'y3p-2026-12-01-0900-7M2K.y3p' })
    await run()
    expect(steps).toEqual(['doubt', 'write'])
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
  expect(items.filter(({ own }) => own!.inTrash).map(item => new TextDecoder().decode(item.name))).toEqual(['In the trash'])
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
