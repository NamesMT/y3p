// format.md, section 8, "Unknown secrets", and what lock.md and merging.md say about them.

import type { Value } from '../src/cbor.ts'
import type { Fields, Json } from '../src/json.ts'
import { expect, it } from 'vitest'
import { readBody } from '../src/body.ts'
import { bigEndian, hex, join, unhex } from '../src/bytes.ts'
import { vaultAreas } from '../src/cases.ts'
import { encode } from '../src/cbor.ts'
import { seal } from '../src/crypto.ts'
import { writeFile } from '../src/file.ts'
import { fromJson, joinParts, mapFromJson, readCases, toJson } from '../src/json.ts'
import { entryLock, isLocked, openValue, sealCopy, sealValue } from '../src/lock.ts'
import { joinEntries, mergeShared } from '../src/merge.ts'
import { writeSlots } from '../src/slots.ts'
import { readVaultFile } from '../src/vault.ts'

const lock_key = '404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f'
const lockKey = unhex(lock_key)
const vaultId = unhex('000102030405060708090a0b0c0d0e0f')
const id = '0e'.repeat(16)
const key = entryLock(lockKey, vaultId, unhex(id))
const A = `h:${'a1'.repeat(8)}`
const B = `h:${'b1'.repeat(8)}`

const nonceOf = (byte: number): Uint8Array => new Uint8Array(24).fill(byte)
const nonces = (count: number): string[] => Array.from({ length: count }, (_, i) => hex(nonceOf(i + 1)))
function sealed(field: number, value: Json, nonce = 0x77): string {
  return `h:${hex(sealValue(key, BigInt(field), fromJson(value), nonceOf(nonce)))}`
}
/** A sealed value that this version would never write. */
function forged(field: number, bytes: Uint8Array): Uint8Array {
  const plain = new Uint8Array(Math.ceil((4 + bytes.length) / 64) * 64)
  plain.set(bigEndian(bytes.length, 4))
  plain.set(bytes, 4)
  return join(nonceOf(9), seal(key, nonceOf(9), bigEndian(field, 1), plain))
}

function version(tick: number, value: Json, seen: Json = [], device = A): Json {
  return [
    [`${tick}`, device],
    value,
    seen,
  ]
}
const history = (...versions: Json[]): Json => ['1', [], versions]
function entryJson(record: Fields, type = 2): Fields {
  return {
    1: `${type}`,
    2: [
      [A, '50'],
      [B, '50'],
    ],
    3: record,
  }
}
function sharedJson(record: Fields, type = 2): Fields {
  return {
    1: {},
    2: [],
    3: [
      [
        `h:${id}`,
        entryJson(record, type),
      ],
    ],
    4: [],
  }
}
const notes = { 1: [], 2: [], 3: '60', 4: '0' }
function vaultJson(record: Fields, type = 2): Fields {
  return {
    device_id: 'a1'.repeat(8),
    sequence: '4',
    salt: '01',
    shared: sharedJson(record, type),
    notes,
  }
}

function run(area: string, record: Fields, input: Fields, type = 2): Fields {
  return vaultAreas[area]!({
    time_ms: '1000',
    clock_wrong: true,
    vault: vaultJson(record, type),
    ...input,
  })
}
/** The record of the entry after an edit. */
const after = (...input: Parameters<typeof run>): Fields => run(...input).shared[3][0][1][3]
const valuesOf = (field: any): Json[] => field[2].map((one: Json[]) => one[1])

function read(record: Fields, minReader = 1): Value {
  return readBody(encode(mapFromJson({
    ...sharedJson(record),
    5: notes,
  })), minReader, unhex('a1'.repeat(8)))
}

/** An array in arrays. */
function nested(depth: number): Value {
  return depth === 0
    ? 1n
    : [
        nested(depth - 1),
      ]
}

it('checks byte strings only in histories 18 to 255 of an entry', () => {
  const short = `h:${'00'.repeat(103)}`
  for (const field of [18, 255]) {
    for (const bytes of ['h:', short, `h:${'00'.repeat(105)}`]) {
      expect(() => read({
        [field]: history(version(1, bytes)),
      })).toThrow('InvalidContents')
      expect(() => read({
        [field]: history(version(1, bytes)),
      }, 2)).toThrow('InvalidContents')
    }
    read({
      [field]: history(version(1, `h:${'00'.repeat(104)}`)),
    })
    read({
      [field]: history(version(1, [short]), version(2, { 1: short }), version(3, null), version(4, true)),
    })
    read({
      [field]: [
        '0',
        ['1', A],
        short,
      ],
    })
    read({
      [field]: ['2', short],
    })
    read({
      [field]: [
        '3',
        [
          [
            short,
            ['1', A],
            short,
          ],
        ],
      ],
    })
  }
  for (const field of [11, 15, 256]) {
    read({
      [field]: history(version(1, short)),
    })
  }
  const outside = {
    18: history(version(1, short)),
  }
  readBody(encode(mapFromJson({
    ...sharedJson({}),
    1: outside,
    2: [
      [A, outside],
    ],
    5: notes,
    16: [
      ['h:01', outside],
    ],
  })), 1, unhex('a1'.repeat(8)))
})

it('opens any value except for bytes, empty text and one that is too deep', () => {
  for (const value of [
    null,
    false,
    0n,
    'x',
    [],
    new Map(),
    [
      new Uint8Array(3),
    ],
    nested(8),
  ] as Value[]) {
    const bytes = sealValue(key, 255n, value, nonceOf(1))
    expect(openValue(key, 255n, bytes)).toEqual(value)
    expect(() => openValue(key, 254n, bytes)).toThrow('Damaged')
    expect(() => openValue(undefined, 255n, bytes)).toThrow('Locked')
  }
  for (const value of [
    '',
    new Uint8Array(104),
    nested(9),
  ] as Value[])
    expect(() => openValue(key, 18n, forged(18, encode(value)))).toThrow('InvalidContents')
  expect(() => openValue(key, 18n, forged(18, Uint8Array.of(0x18, 0x01)))).toThrow('InvalidContents')
})

it('keeps the sealed value when joining, but only in a secret', () => {
  const bytes = sealed(18, 't:x')
  const greater = `t:${'x'.repeat(300)}` // Its encoded bytes are greater than those of the sealed value.
  const joined = (field: number, a: Json, b: Json, type = 2): Json => {
    const [x, y] = [a, b].map(one => mapFromJson(entryJson({ [field]: one }, type)))
    const result = toJson(joinEntries(x!, y!))
    expect(toJson(joinEntries(y!, x!))).toEqual(result)
    return (result as any)[3][field]
  }
  const [locked, plain] = [
    history(version(5, bytes)),
    history(version(5, greater)),
  ]
  for (const type of [2, 77]) {
    expect(joined(18, locked, plain, type)).toEqual(locked)
    expect(joined(255, locked, plain, type)).toEqual(locked)
  }
  expect(joined(16 + 240, locked, plain)).toEqual(plain)
  const mark = ['2', '1']
  expect(joined(18, locked, mark)).toEqual(mark)
  const single = [
    '0',
    ['5', A],
    greater,
  ]
  expect(joined(18, [
    '0',
    ['5', A],
    bytes,
  ], single)).toEqual(single)
})

it('seals unknown secrets last, by field and stamp', () => {
  const record = after('lock', {
    255: history(version(9, null)),
    18: history(version(6, 't:same'), version(7, 't:', [
      [A, '6'],
    ]), version(8, 't:same', [
      [A, '7'],
    ])),
    19: [
      '0',
      ['5', A],
      't:no secret',
    ],
    20: [
      '3',
      [
        [
          't:key',
          ['5', A],
          't:no secret',
        ],
      ],
    ],
    7: history(version(3, 't:pass')),
    8: history(version(4, 't:not of this type')),
    256: history(version(2, 't:no secret')),
  }, {
    do: { lock: id },
    lock_key,
    nonces: nonces(4),
  })
  expect(valuesOf(record[7])).toEqual([
    sealed(7, 't:pass', 1),
  ])
  expect(valuesOf(record[8])).toEqual([
    sealed(8, 't:not of this type', 2),
  ])
  const same = sealed(18, 't:same', 3)
  expect(valuesOf(record[18])).toEqual([same, 't:', same])
  expect(valuesOf(record[255])).toEqual([
    sealed(255, null, 4),
  ])
  expect(record[19][2]).toBe('t:no secret')
  expect(record[20][1][0][2]).toBe('t:no secret')
  expect(valuesOf(record[256])).toEqual(['t:no secret'])
  expect(record[16]).toEqual([
    '0',
    ['61', A],
    '1',
  ])
})

it('counts as locked because of the current unknown secret alone', () => {
  const change = {
    do: {
      change: {
        id,
        changes: [
          { field: 7, value: 't:new' },
        ],
      },
    },
  }
  const current = {
    18: history(version(5, sealed(18, 't:x'))),
  }
  const earlier = {
    18: history(version(5, sealed(18, 't:x')), version(6, 't:y', [
      [A, '5'],
    ])),
  }
  for (const type of [2, 77]) {
    expect(isLocked(mapFromJson(entryJson(current, type)))).toBe(true)
    expect(isLocked(mapFromJson(entryJson(earlier, type)))).toBe(false)
  }
  expect(isLocked(mapFromJson(entryJson({
    7: history(version(5, sealed(7, 't:x'))),
  }, 77)))).toBe(false)
  expect(() => run('lock', current, change)).toThrow('Locked')
  expect(valuesOf(after('lock', earlier, change)[7])).toEqual(['t:new'])
  expect(valuesOf(after('lock', current, {
    ...change,
    lock_key,
    nonces: nonces(1),
  })[7])).toEqual([
    sealed(7, 't:new', 1),
  ])
})

it('unlocks unknown secrets for good, each with a tick before that of field 16', () => {
  const old = sealed(18, 't:old')
  const now = sealed(18, ['h:0102', null])
  const record = after('lock', {
    7: history(version(3, sealed(7, 't:pass'))),
    18: history(version(4, old), version(5, now, [
      [A, '4'],
    ])),
    200: history(version(6, sealed(200, {}))),
    201: history(version(7, 't:plain')),
  }, {
    do: { unlock: id },
    lock_key,
  })
  expect(record[7][2].at(-1)).toEqual(version(61, 't:pass', [
    [A, '3'],
  ]))
  expect(record[18][2]).toEqual([
    version(4, old),
    version(5, now, [
      [A, '4'],
    ]),
    version(62, ['h:0102', null], [
      [A, '5'],
    ]),
  ])
  expect(record[200][2].at(-1)).toEqual(version(63, {}, [
    [A, '6'],
  ]))
  expect(valuesOf(record[201])).toEqual(['t:plain'])
  expect(record[16]).toEqual([
    '0',
    ['64', A],
    '0',
  ])
})

it('does not unlock for good while an unknown secret is in conflict or does not open', () => {
  const input = {
    do: { unlock: id },
    lock_key,
  }
  const conflict = history(version(5, sealed(18, 't:x')), version(6, sealed(18, 't:y'), [], B))
  expect(() => run('lock', { 18: conflict }, input)).toThrow('NeedsNewerVersion')
  // Before the key is asked for, and after everything that this version can say itself.
  expect(() => run('lock', { 18: conflict }, {
    do: { unlock: id },
  })).toThrow('NeedsNewerVersion')
  const known = history(version(5, sealed(7, 't:x')), version(6, sealed(7, 't:y'), [], B))
  expect(() => run('lock', { 7: known, 18: conflict }, input)).toThrow('NotAllowedForType')
  const open = history(version(5, 't:x'), version(6, 't:y', [], B))
  expect(() => run('lock', { 18: open }, input)).toThrow('NotAllowedForType')
  expect(() => run('lock', {
    18: history(version(5, sealed(19, 't:x'))),
  }, input)).toThrow('Damaged')
  const deep = `h:${hex(forged(18, encode(nested(9))))}`
  expect(() => run('lock', {
    18: history(version(5, deep)),
  }, input)).toThrow('InvalidContents')
})

it('does not edit or show an unknown secret', () => {
  const record = {
    18: history(version(5, 't:x'), version(6, 't:y', [
      [A, '5'],
    ])),
  }
  for (const edit of [
    {
      change: {
        id,
        changes: [
          { field: 18, value: 't:z' },
        ],
      },
    },
    {
      pick: {
        id,
        field: 18,
        version: ['5', A],
      },
    },
    {
      clear: { id, field: 18 },
    },
    {
      show: { id, field: 18 },
    },
  ])
    expect(() => run('lock', record, { do: edit, lock_key })).toThrow('NotAllowedForType')
})

it('compares what is inside of unknown secrets, and takes none', () => {
  const compare = (here: Json, copy: Json, keys: Fields = { lock_key, copy_lock_key: lock_key }): Fields[] =>
    run('compare', { 18: here }, {
      copy: {
        ...vaultJson({ 18: copy }),
        device_id: 'd1'.repeat(8),
      },
      ...keys,
    }).differences
  const here = history(version(5, sealed(18, 't:x', 1)))
  expect(compare(here, history(version(5, sealed(18, 't:x', 2))))).toEqual([])
  expect(compare(here, history(version(5, 't:x')))).toEqual([])
  expect(compare(here, history(version(5, sealed(18, 't:y'))))).toEqual([
    {
      id,
      here: 'live',
      can_take: false,
      fields: [],
    },
  ])
  const damaged = history(version(5, sealed(19, 't:x')))
  expect(compare(damaged, damaged)).toEqual([])
  expect(compare(here, damaged)).toHaveLength(1)
  expect(() => compare(here, here, { lock_key })).toThrow('Locked')
  expect(() => compare(here, here, { copy_lock_key: lock_key })).toThrow('Locked')

  // `null` is a value, and empty text is none.
  const [none, empty] = [null, 't:'].map(value => history(version(5, value)))
  expect(compare(empty!, none!)).toHaveLength(1)
  expect(compare(none!, none!)).toEqual([])
  expect(compare(none!, empty!)).toEqual([])
})

it('lists an entry in the trash of the copy for a lost unknown secret, without a field', () => {
  const compare = (here: Fields, copy: Fields): Fields[] => {
    const theirs = vaultJson(copy)
    const entry = theirs.shared[3][0][1]
    entry[4] = ['7', entry[2]]
    return run('compare', here, {
      copy: {
        ...theirs,
        device_id: 'd1'.repeat(8),
      },
    }).differences
  }
  const x = history(version(5, 't:x'))
  const xThenY = history(version(5, 't:x'), version(6, 't:y', [
    [A, '5'],
  ]))
  const single = [
    '0',
    ['5', A],
    't:x',
  ]
  const listed = (fields: Json[] = []): Fields[] => [
    expect.objectContaining({ id, can_take: false, fields }) as Fields,
  ]
  expect(compare({}, { 18: x })).toEqual(listed())
  expect(compare({ 18: single }, { 18: x })).toEqual(listed())
  expect(compare({}, {
    18: history(version(5, null)),
  })).toEqual(listed())
  expect(compare({}, {
    18: history(version(5, 't:')),
  })).toEqual([])
  expect(compare({ 18: xThenY }, { 18: x })).toEqual([])
  expect(compare({}, { 18: single })).toEqual([])
  expect(compare({}, { 256: x })).toEqual([])
})

it('leaves an entry with an unknown secret when copying, without asking for a key', () => {
  const { copied, left } = vaultAreas.copy!({
    time_ms: '1000',
    clock_wrong: true,
    vault: {
      ...vaultJson({}),
      shared: { 1: {}, 2: [], 3: [], 4: [] },
    },
    source: {
      ...vaultJson({
        18: history(version(5, sealed(18, 't:x'))),
      }),
      vault_id: '99'.repeat(16),
    },
  })
  expect(copied).toEqual([])
  expect(left).toEqual([id])
})

it('names a new version of an unknown secret as important, but not one that was sealed in place', () => {
  const lacks = (tick: string): Fields => run('compare', {
    18: history(version(5, sealed(18, 't:x'))),
  }, {
    mark: [
      '1',
      [
        [A, tick],
        [B, '50'],
      ],
      [`h:${id}`],
    ],
  })
  expect(lacks('49')).toEqual({
    important: [id],
    others: 0,
  })
  expect(lacks('50')).toEqual({ important: [], others: 0 })
})

it('seals the entry in an earlier copy', () => {
  const vaultKey = unhex('202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f')
  const { slots } = readVaultFile(unhex(joinParts(readCases('file')[0]!.expect.file)), vaultKey)
  const fields = {
    vaultId,
    deviceId: unhex('d1'.repeat(8)),
    sequence: 7n,
    fileSalt: new Uint8Array(32),
    nonce: nonceOf(0),
    slots: writeSlots(slots),
  }
  const copy = (contents: Uint8Array, minReader = 1): Uint8Array => writeFile({ ...fields, minReader }, vaultKey, contents)
  const contentsOf = (record: Fields): Uint8Array => encode(mapFromJson({
    ...sharedJson(record),
    5: notes,
  }))
  let used = 0
  const run = (file: Uint8Array, entries = [id], vault = vaultId): Uint8Array | undefined => {
    used = 0
    return sealCopy(file, vault, vaultKey, entries.map(unhex), lockKey, {
      nonce: () => nonceOf(++used),
      fileSalt: new Uint8Array(32).fill(5),
      fileNonce: nonceOf(5),
    })
  }

  // The entry is not locked there. Equal values share their bytes.
  const record = {
    7: history(version(1, 't:pass')),
    18: history(version(2, 't:x'), version(3, 't:x', [
      [A, '2'],
    ]), version(4, 't:', [
      [A, '3'],
    ])),
  }
  const before = readVaultFile(copy(contentsOf(record)), vaultKey)
  const file = readVaultFile(run(copy(contentsOf(record)))!, vaultKey)
  expect(used).toBe(2)
  const same = sealed(18, 't:x', 2)
  expect(toJson(file.shared)).toEqual(sharedJson({
    7: history(version(1, sealed(7, 't:pass', 1))),
    18: history(version(2, same), version(3, same, [
      [A, '2'],
    ]), version(4, 't:', [
      [A, '3'],
    ])),
  }))
  expect(file).toEqual({ ...before, shared: file.shared, fingerprint: file.fingerprint })

  // Several entries, in the order in which they are named
  const other = 'ee'.repeat(16)
  const shared = sharedJson(record)
  shared[3] = [
    ...shared[3],
    [
      `h:${other}`,
      entryJson({
        7: history(version(1, 't:pass')),
      }, 2),
    ],
  ]
  expect(run(copy(encode(mapFromJson({ ...shared, 5: notes }))), [other, id])).toBeDefined()
  expect(used).toBe(3)

  // Nothing to do is no failure.
  expect(run(copy(contentsOf(record)), [
    'ff'.repeat(16),
  ])).toBeUndefined()
  expect(run(copy(contentsOf({
    7: history(version(1, 't:')),
  })))).toBeUndefined()

  // A newer copy fails before its contents are read, and one of another vault too.
  expect(() => run(copy(contentsOf(record), 2))).toThrow('NeedsNewerVersion')
  expect(() => run(copy(Uint8Array.of(0xFF), 2))).toThrow('NeedsNewerVersion')
  expect(() => run(copy(Uint8Array.of(0xFF)))).toThrow('Damaged')
  expect(() => run(copy(contentsOf(record)), [id], new Uint8Array(16))).toThrow('WrongPlace')
})

it('recovers both codes and their independent usage marks from a merged backup', () => {
  const sample = readCases('merge').find(c => c.name === 'future recovery codes: retain the seal and both offline uses')!
  const shared = mergeShared(mapFromJson(sample.input.a), mapFromJson(sample.input.b))
  const backup = readCases('restore').find(c => c.name === 'restore future recovery codes with the kit')!
  expect(backup.input.backup.shared[3]).toEqual((toJson(shared) as Fields)[3])
  const restored = vaultAreas.restore!(backup.input)
  expect(restored.shared[3]).toEqual(sample.expect.merged[3])
  const entry = restored.shared[3][0][1]
  expect(isLocked(mapFromJson(entry))).toBe(true)
  const record = entry[3]
  const secret = fromJson(record[18][2][0][1])
  expect(() => openValue(undefined, 18n, secret)).toThrow('Locked')
  const codes = openValue(key, 18n, secret)
  const used = record[258][1].map(([item, , value]: Json[]) => {
    expect(value).toBe('1')
    return item
  })
  expect(toJson(codes)).toEqual([
    [used[0], 't:red'],
    [used[1], 't:blue'],
  ])
  expect(used).toHaveLength(2)
})
