import type { Edit, NewEntry, Vault } from '@y3p/core'
import type { Saving } from '../vault/operations'
import type { ImportEntry } from './add'
import { loadCore, toUtf8 } from '@y3p/core'
import { describe, expect, it } from 'vitest'
import { addEntries, lookFor, valuesOf } from './add'

async function newVault(): Promise<Vault> {
  const core = await loadCore()
  return core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'Laptop',
    kit: null,
    clock: { storageMs: null, jumpedMs: 0n },
  }).vault
}

/** A code whose secret is this number. */
function code(name: string, secret: number, more: Edit[] = []): NewEntry {
  return {
    kind: 'code',
    edits: [
      { type: 'name', value: name },
      {
        type: 'otp',
        secret: new Uint8Array(20).fill(secret),
        algorithm: 'sha1',
        digits: 6,
        period: 30,
      },
      ...more,
    ],
  }
}
const account = (value: string): Edit => ({ type: 'account', value })
function notes(text: string): Edit {
  return {
    type: 'notes',
    value: toUtf8(text),
  }
}
const website = (address: string): Edit => ({ type: 'addWebsite', address, subdomains: false })

const NOTHING = {
  id: null,
  withEntry: null,
  inTrash: false,
  differs: [],
  error: null,
}

describe('lookFor', () => {
  it('says what a vault has already, and where', async () => {
    const vault = await newVault()
    const [forum, shop] = vault.addEntries([
      code('Forum', 1),
      code('Shop', 2),
    ])
    vault.trash(forum!)
    expect(lookFor(vault, [
      code('New', 3),
      code('Old forum', 1),
      code('shop', 4),
      code('Again', 3),
      code('x'.repeat(1025), 5),
    ])).toEqual([
      { ...NOTHING, already: 'no' },
      {
        ...NOTHING,
        already: 'same',
        id: forum!.toHex(),
        withEntry: 'Forum',
        inTrash: true,
      },
      {
        ...NOTHING,
        already: 'sameName',
        id: shop!.toHex(),
        withEntry: 'Shop',
      },
      {
        ...NOTHING,
        already: 'repeated',
        withEntry: 'New',
      },
      { ...NOTHING, already: 'invalid', error: 'TooLarge' },
    ])
  })

  it.each<[string, Edit[], Edit[], string[]]>([
    ['nothing', [], [], []],
    [
      'the same values',
      [
        account('alex'),
        notes('Second phone'),
        website('https://a.example'),
        website('https://b.example'),
      ],
      [
        account('alex'),
        notes('Second phone'),
        website('https://b.example'),
      ],
      [],
    ],
    // They are not lost: the entry that stays has them.
    [
      'values that only the first one has',
      [
        account('alex'),
        notes('Second phone'),
        website('https://a.example'),
      ],
      [],
      [],
    ],
    [
      'values that only the second one has',
      [],
      [
        account('alex'),
        notes('Second phone'),
        website('https://a.example'),
      ],
      ['account', 'notes', 'websites'],
    ],
    [
      'other values',
      [
        account('alex'),
        notes('Second phone'),
        website('https://a.example'),
      ],
      [
        account('minh'),
        notes('First phone'),
        website('https://a.example'),
        website('https://b.example'),
      ],
      ['account', 'notes', 'websites'],
    ],
  ])('names what would stay behind: %s', async (_what, before, now, differs) => {
    const vault = await newVault()
    // Twice in one list
    expect(lookFor(vault, [
      code('Forum', 1, before),
      code('Forum', 1, now),
    ])[1]).toMatchObject({ already: 'repeated', differs })
    // In the vault, and then in its trash
    const [id] = vault.addEntries([
      code('Forum', 1, before),
    ])
    expect(lookFor(vault, [
      code('Forum', 1, now),
    ])).toMatchObject([
      { already: 'same', differs },
    ])
    vault.trash(id!)
    expect(lookFor(vault, [
      code('Forum', 1, now),
    ])).toMatchObject([
      { already: 'same', inTrash: true, differs },
    ])
  })

  it('never takes a login for the same if its passkey is new', async () => {
    const vault = await newVault()
    const login = (credential: number | null): NewEntry => ({
      kind: 'password',
      edits: [
        { type: 'name', value: 'Forum' },
        {
          type: 'password',
          value: toUtf8('invented'),
        },
        ...credential === null
          ? []
          : [
              {
                type: 'sitePasskey',
                credentialId: Uint8Array.of(credential),
                algorithm: 1,
                privateKey: new Uint8Array(32).fill(1),
                prfSecret: null,
                countsByTime: false,
                rpId: 'forum.example',
                userHandle: new Uint8Array(),
                userName: 'alex',
                displayName: 'Alex',
                createdMs: 0n,
              } as const,
            ],
      ],
    })
    const already = (...credentials: (number | null)[]) =>
      lookFor(vault, credentials.map(login)).map(({ already }) => already)
    addEntries({ vault, changes: {} } as unknown as Saving, [
      login(null),
    ])
    expect(already(null, 1)).toEqual(['same', 'sameName'])
    addEntries({ vault, changes: {} } as unknown as Saving, [
      login(1),
    ])
    expect(already(null, 1, 2, 2)).toEqual([
      'same',
      'same',
      'sameName',
      'repeated',
    ])
  })

  it('compares with the notes that are in use, and gives none', async () => {
    const vault = await newVault()
    const [id] = vault.addEntries([
      code('Forum', 1, [
        notes('invented-old'),
      ]),
    ])
    vault.edit(id!, [
      notes('invented-new'),
    ])
    const look = (text: string) => lookFor(vault, [
      code('Forum', 1, [
        notes(text),
      ]),
    ])
    expect(look('invented-new')[0]!.differs).toEqual([])
    expect(look('invented-old')[0]!.differs).toEqual(['notes'])
    expect(look('\uFEFFinvented-new')[0]!.differs).toEqual(['notes'])
    expect(JSON.stringify(look('invented-old'))).not.toContain('invented')
  })

  it('names earlier versions and an expiry date that the vault lacks', async () => {
    const vault = await newVault()
    const token = (now: string, expiry: bigint, ...earlier: string[]): ImportEntry => ({
      kind: 'token',
      edits: [
        { type: 'name', value: 'Registry' },
        {
          type: 'token',
          value: toUtf8(now),
        },
        { type: 'tokenExpiry', value: expiry },
      ],
      earlier: earlier.map(value => ({
        type: 'token',
        value: toUtf8(value),
      })),
    })
    addEntries({ vault, changes: {} } as Saving, [
      token('three', 9n, 'one', 'two'),
    ])
    const look = (entry: ImportEntry) => lookFor(vault, [entry])[0]
    expect(look(token('three', 9n, 'two', ''))).toMatchObject({ already: 'same', differs: [] })
    expect(look(token('three', 8n, 'zero', 'one'))).toMatchObject({
      already: 'same',
      differs: ['expiry', 'earlier'],
    })
    const withCodes = (...texts: string[]) => ({
      type: 'siteRecoveryCodes' as const,
      codes: texts.map((text, i) => ({
        id: crypto.getRandomValues(new Uint8Array(16)),
        text: toUtf8(text),
        used: i > 0,
      })),
    })
    const login = (now: string[], ...earlier: string[][]): ImportEntry => ({
      kind: 'password',
      edits: [
        { type: 'name', value: 'Shop' },
        {
          type: 'password',
          value: toUtf8('invented'),
        },
        ...now.length
          ? [
              withCodes(...now),
            ]
          : [],
      ],
      earlier: earlier.map(texts => withCodes(...texts)),
    })
    addEntries({ vault, changes: {} } as Saving, [
      login(['c', 'd'], ['a', 'b']),
    ])
    expect(look(login(['c', 'd'], ['a', 'b']))).toMatchObject({ already: 'same', differs: [] })
    expect(look(login([]))!.differs).toEqual([])
    // The first code is not marked as used here.
    const marked = login(['c', 'd'])
    marked.edits.forEach(edit => edit.type === 'siteRecoveryCodes' && edit.codes.forEach(code => code.used = true))
    expect(look(marked)!.differs).toEqual(['recoveryCodes'])
    expect(look(login(['c'], ['b']))!.differs).toEqual(['recoveryCodes', 'earlier'])
    // Without any in use, the earlier ones do not come into use.
    const { earlier, ...forum } = login([], ['a', 'b'])
    const edits: Edit[] = [
      { type: 'name', value: 'Forum' },
      ...forum.edits.slice(1),
    ]
    addEntries({ vault, changes: {} } as Saving, [
      { ...forum, edits, earlier },
    ])
    expect(vault.list().find(({ name }) => name === 'Forum')!.hasRecoveryCodes).toBe(false)
    const withOld = code('Forum', 1)
    addEntries({ vault, changes: {} } as Saving, [
      {
        ...withOld,
        earlier: code('', 2).edits.slice(1),
      },
    ])
    expect(look({
      ...withOld,
      earlier: code('', 2).edits.slice(1),
    })!.differs).toEqual([])
    expect(look({
      ...withOld,
      earlier: code('', 3).edits.slice(1),
    })!.differs).toEqual(['earlier'])
  })
})

describe('addEntries', () => {
  it.each([
    [1, undefined],
    [9, undefined],
    [10, 'import'],
  ])('of %d keeps the state from before as: %s', async (count, before) => {
    const vault = await newVault()
    const changes: Saving['changes'] = {}
    addEntries({ vault, changes } as Saving, Array.from({ length: count }, (_, at) => code(`Entry ${at}`, at)))
    expect(vault.list()).toHaveLength(count)
    expect(changes).toEqual(before
      ? { before }
      : {})
  })

  it('refuses more than a vault can hold, also in earlier versions', async () => {
    const vault = await newVault()
    const long = (at: number): Edit => ({
      type: 'notes',
      value: new Uint8Array(60_000).fill(97 + at),
    })
    const entries = (count: number) => Array.from({ length: count }, (_, at): ImportEntry => ({
      ...code(`Entry ${at}`, at),
      earlier: Array.from({ length: 10 }, (_, version) => long(version)),
    }))
    expect(() => addEntries({ vault, changes: {} } as Saving, entries(6))).toThrow(expect.objectContaining({ code: 'TooLarge' }))
    const other = await newVault()
    addEntries({ vault: other, changes: {} } as Saving, entries(4))
    expect(other.list()).toHaveLength(4)
  })
})

it('reads the values of an entry that is not in the vault yet', () => {
  expect(valuesOf(code('Forum', 1))).toEqual({
    name: 'Forum',
    account: null,
    notes: null,
    websites: [],
    expiry: null,
    recoveryCodes: [],
  })
  expect(valuesOf(code('Forum', 1, [
    account('alex'),
    notes('\uFEFFa'),
    website('https://a.example'),
  ]))).toEqual({
    name: 'Forum',
    account: 'alex',
    // Bytes, which can be wiped
    notes: toUtf8('\uFEFFa'),
    websites: ['https://a.example'],
    expiry: null,
    recoveryCodes: [],
  })
})
