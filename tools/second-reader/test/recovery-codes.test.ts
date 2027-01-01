// format.md, section 8, "Recovery codes of websites", and what lock.md and merging.md say about them.

import type { Fields, Json } from '../src/json.ts'
import { expect, it } from 'vitest'
import { unhex } from '../src/bytes.ts'
import { vaultAreas } from '../src/cases.ts'
import { fromJson } from '../src/json.ts'
import { entryLock, openValue, sealValue } from '../src/lock.ts'

const lock_key = '404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f'
const vaultId = unhex('000102030405060708090a0b0c0d0e0f')
const id = '0e'.repeat(16)
const key = entryLock(unhex(lock_key), vaultId, unhex(id))
const A = `h:${'a1'.repeat(8)}`
const D = `h:${'d1'.repeat(8)}`
const [ONE, TWO, THREE] = ['01', '02', '03'].map(byte => `h:${byte.repeat(16)}`) as [string, string, string]
const RED = [
  [ONE, 't:red'],
]
const BLUE = [
  [TWO, 't:blue'],
]

const sealed = (value: Json): string => `h:${sealValue(key, 18n, fromJson(value), new Uint8Array(24).fill(0x77)).toHex()}`
function version(tick: number, value: Json, seen: Json = [], device = A): Json {
  return [
    [`${tick}`, device],
    value,
    seen,
  ]
}
const history = (...versions: Json[]): Json => ['1', [], versions]
function marks(...ids: string[]): Json {
  return [
    '3',
    ids.map(one => [
      one,
      ['9', A],
      '1',
    ]),
  ]
}

function vaultJson(record: Fields, { type = 2, inTrash = false, device = 'a1' } = {}): Fields {
  const included = [
    [A, '50'],
    [D, '50'],
  ]
  const entry: Fields = { 1: `${type}`, 2: included, 3: record }
  if (inTrash)
    entry[4] = ['7', included]
  return {
    device_id: device.repeat(8),
    sequence: '4',
    salt: '01',
    shared: {
      1: {},
      2: [],
      3: [
        [`h:${id}`, entry],
      ],
      4: [],
    },
    notes: { 1: [], 2: [], 3: '60', 4: '0' },
  }
}

function run(area: string, record: Fields, input: Fields, type = 2): Fields {
  return vaultAreas[area]!({
    time_ms: '1000',
    clock_wrong: true,
    vault: vaultJson(record, { type }),
    ...input,
  })
}
function change(...changes: Fields[]): Fields {
  return {
    do: {
      change: { id, changes },
    },
  }
}
const recordAfter = (results: Fields): Fields => results.shared[3][0][1][3]
function compare(here: Fields, copy: Fields, options: Parameters<typeof vaultJson>[1] = {}, input: Fields = {}): Fields {
  return run('compare', here, {
    copy: vaultJson(copy, { device: 'd1', ...options }),
    ...input,
  })
}

it('writes marks last and by id, and none that is there already', () => {
  const record = recordAfter(run('edit', {
    18: history(version(5, RED)),
    258: marks(TWO),
  }, change(
    { used_code: THREE },
    {
      codes: [
        [TWO, 't:blue', true],
        [ONE, 't:red', true],
      ],
    },
    { field: 7, value: 't:pass' },
  )))
  expect(record[7][2][0][0]).toEqual(['61', A])
  expect(record[18][2][1]).toEqual(version(62, [
    [TWO, 't:blue'],
    [ONE, 't:red'],
  ], [
    [A, '5'],
  ]))
  expect(record[258]).toEqual([
    '3',
    [
      [
        ONE,
        ['63', A],
        '1',
      ],
      [
        TWO,
        ['9', A],
        '1',
      ],
      [
        THREE,
        ['64', A],
        '1',
      ],
    ],
  ])
})

it('makes the checks of an edit in their order', () => {
  const tooMany = Array.from({ length: 101 }, (_, i) => [`h:${i.toString(16).padStart(32, '0')}`, 't:x', false])
  const edit = (changes: Fields[], type = 2, record: Fields = {}) => () => run('edit', record, change(...changes), type)
  expect(edit([
    { codes: tooMany },
  ], 3)).toThrow('NotAllowedForType')
  expect(edit([
    {
      codes: [...tooMany, tooMany[0]!],
    },
  ])).toThrow('InvalidValue')
  expect(edit([
    { codes: tooMany },
  ])).toThrow('TooLarge')
  expect(edit([
    {
      codes: [
        [ONE, `t:${'é'.repeat(129)}`, false],
      ],
    },
  ])).toThrow('TooLarge')
  expect(edit([
    { used_code: 'h:01' },
  ])).toThrow('InvalidValue')
  expect(edit([
    {
      codes: [
        [ONE, 't:\uD800', false],
      ],
    },
  ], 3)).toThrow('InvalidValue')
  // Only what the user enters: a longer list can be picked.
  const long = history(version(5, tooMany.map(code => code.slice(0, 2))), version(6, RED, [
    [A, '5'],
  ]))
  const pick = {
    do: {
      pick: {
        id,
        field: 18,
        version: ['5', A],
      },
    },
  }
  expect(recordAfter(run('edit', { 18: long }, pick))[18][2]).toHaveLength(3)
})

it('has no versions of the marks', () => {
  for (const edit of [
    {
      clear: { id, field: 258 },
    },
    {
      pick: {
        id,
        field: 258,
        version: ['9', A],
      },
    },
    {
      show: { id, field: 258 },
    },
  ]) {
    expect(() => run('edit', {
      258: marks(ONE),
    }, { do: edit })).toThrow('NotAllowedForType')
  }
})

it('picks, clears and unlocks the codes of every known type', () => {
  const record = {
    18: history(version(5, sealed(RED)), version(6, sealed(BLUE), [
      [A, '5'],
    ])),
    258: marks(ONE),
  }
  for (const type of [1, 2, 3]) {
    const picked = recordAfter(run('lock', record, {
      do: {
        pick: {
          id,
          field: 18,
          version: ['5', A],
        },
      },
    }, type))
    expect(picked[18][2].at(-1)[1]).toBe(sealed(RED))
    const cleared = recordAfter(run('lock', record, {
      do: {
        clear: { id, field: 18 },
      },
    }, type))
    expect(cleared[18][2]).toHaveLength(1)
    const unlocked = recordAfter(run('lock', record, {
      do: { unlock: id },
      lock_key,
    }, type))
    expect(unlocked[18][2].at(-1)).toEqual(version(61, BLUE, [
      [A, '6'],
    ]))
    expect(unlocked[258]).toEqual(record[258])
  }
  expect(() => run('lock', record, {
    do: {
      clear: { id, field: 18 },
    },
  }, 77)).toThrow('NotAllowedForType')
})

it('marks a code of a locked entry without the key, and seals what is plain with it', () => {
  const record = {
    16: [
      '0',
      ['8', A],
      '1',
    ],
    18: history(version(5, RED)),
  }
  const mark = change({ used_code: ONE })
  expect(recordAfter(run('lock', record, mark))[18]).toEqual(record[18])
  const after = recordAfter(run('lock', record, {
    ...mark,
    lock_key,
    nonces: [
      '77'.repeat(24),
    ],
  }))
  expect(after[18][2][0][1]).toBe(sealed(RED))
  expect(after[258][1]).toEqual([
    [
      ONE,
      ['61', A],
      '1',
    ],
  ])
  expect(openValue(key, 18n, unhex(after[18][2][0][1].slice(2)))).toEqual(fromJson(RED))
})

it('shows each version with the marks of now, and no code for empty text', () => {
  const record = {
    18: history(version(5, RED), version(6, sealed(BLUE)), version(7, 't:'), version(8, [])),
    258: marks(TWO),
  }
  const show = {
    do: {
      show: { id, field: 18 },
    },
  }
  const versions = (blue: Json): Json => [
    [
      ['8', A],
      null,
    ],
    [
      ['7', A],
      [],
    ],
    [
      ['6', A],
      blue,
    ],
    [
      ['5', A],
      [
        [ONE, 't:red', false],
      ],
    ],
  ]
  expect(run('lock', record, { ...show, lock_key }).versions).toEqual(versions([
    [TWO, 't:blue', true],
  ]))
  expect(run('lock', record, show).versions).toEqual(versions(null))
})

it('brings all missing marks back with a list, also from the trash of the copy', () => {
  const here = {
    7: history(version(4, 't:pass')),
    18: history(version(5, BLUE)),
    258: marks(TWO),
  }
  const copy = {
    7: history(version(4, 't:other')),
    18: history(version(5, RED, [], D)),
    258: marks(ONE, TWO, THREE),
  }
  const list = {
    field: 18,
    version: ['5', D],
  }
  expect(compare(here, copy, { inTrash: true }).differences[0].fields).toEqual([
    {
      field: 7,
      version: ['4', A],
    },
    list,
  ])
  for (const inTrash of [false, true]) {
    const bring = (fields: Fields[]): Fields => recordAfter(compare(here, copy, { inTrash }, {
      picks: [
        { id, fields },
      ],
    }))
    const record = bring([list])
    expect(record[18][2].at(-1)[0]).toEqual(['61', A])
    expect(record[258][1]).toEqual([
      [
        ONE,
        ['62', A],
        '1',
      ],
      [
        TWO,
        ['9', A],
        '1',
      ],
      [
        THREE,
        ['63', A],
        '1',
      ],
    ])
    expect(bring([
      {
        field: 7,
        version: ['4', A],
      },
    ])[258]).toEqual(here[258])
  }
})

it('takes a current null of the copy as a value, also for a whole entry', () => {
  const here = {
    18: history(version(5, null), version(6, BLUE, [
      [A, '5'],
    ])),
  }
  const record = recordAfter(compare(here, {
    18: history(version(5, null)),
  }, {}, {
    picks: [
      { id },
    ],
  }))
  expect(record[18][2].at(-1)).toEqual(version(61, null, [
    [A, '6'],
  ]))
  expect(record[18][2]).toHaveLength(3)
})

it('takes no codes from a token', () => {
  const [entry] = compare({}, {
    258: marks(ONE),
  }, { type: 3 }).differences
  expect(entry.can_take).toBe(false)
})

it('copies codes and marks with their ids, each with a new tick', () => {
  const source = {
    ...vaultJson({
      18: history(version(5, RED)),
      258: marks(ONE, TWO),
    }),
    vault_id: '99'.repeat(16),
  }
  const target = vaultJson({})
  target.shared[3] = []
  const record = recordAfter(vaultAreas.copy!({
    time_ms: '1000',
    clock_wrong: true,
    vault: target,
    source,
  }))
  expect(record).toEqual({
    18: history(version(61, RED)),
    258: [
      '3',
      [
        [
          ONE,
          ['62', A],
          '1',
        ],
        [
          TWO,
          ['63', A],
          '1',
        ],
      ],
    ],
  })
})

it('names a new list as important for a backup, and a new mark as another change', () => {
  const lacks = (record: Fields): Fields => run('compare', record, {
    mark: [
      '1',
      [
        [A, '8'],
        [D, '50'],
      ],
      [`h:${id}`],
    ],
  })
  expect(lacks({
    18: history(version(9, RED)),
  })).toEqual({
    important: [id],
    others: 0,
  })
  expect(lacks({
    18: history(version(8, RED)),
    258: marks(ONE),
  })).toEqual({ important: [], others: 1 })
})
