import type { Core } from './core'
import type { Edit, NewEntry } from './types'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { loadCore, toUtf8 } from './index'
import { codeOf, Device, NOW } from './testing'

let core: Core
beforeAll(async () => {
  core = await loadCore()
})

beforeEach(() => {
  vi.useFakeTimers({
    toFake: ['Date'],
    now: NOW,
  })
})
afterEach(() => {
  vi.useRealTimers()
})

function codeEntry(name: string, first: number, digits = 6): NewEntry {
  const secret = new Uint8Array(20).fill(7)
  secret[0] = first
  return {
    kind: 'code',
    edits: [
      { type: 'name', value: name },
      { type: 'account', value: 'me@example.com' },
      {
        type: 'otp',
        secret,
        algorithm: 'sha1',
        digits,
        period: 30,
      },
    ],
  }
}

function login(name: string, password: string, ...others: Edit[]): NewEntry {
  return {
    kind: 'password',
    edits: [
      { type: 'name', value: name },
      {
        type: 'password',
        value: toUtf8(password),
      },
      ...others,
    ],
  }
}

describe('adding imported entries', () => {
  it('says what is there already, and adds the rest in one change', () => {
    const device = Device.create(core)
    const { vault } = device
    const list = [
      codeEntry('Example', 1),
      codeEntry('Mail', 2),
      codeEntry('mail ', 3),
      codeEntry('Same as the third', 3),
      codeEntry('Bad', 4, 5),
    ]
    const [first, second] = vault.addEntries([
      list[0]!,
      codeEntry('Mail', 9),
    ])
    vault.trash(first!)
    device.save()
    const found = vault.lookFor(list)
    expect(found).toEqual([
      { type: 'same', id: first },
      { type: 'sameName', id: second },
      { type: 'sameName', id: second },
      { type: 'repeated', index: 2 },
      { type: 'invalid', error: 'InvalidValue' },
    ])
    expect(vault.needsSaving()).toBe(false)

    const chosen = list.filter((_, index) => ['no', 'sameName'].includes(found[index]!.type))
    const ids = vault.addEntries(chosen)
    expect(ids).toHaveLength(2)
    device.save()
    device.reopen()
    const names = new Map(device.vault.list().map(({ id, name }) => [
      id.toHex(),
      name,
    ]))
    expect(names.size).toBe(4)
    expect(ids.map(id => names.get(id.toHex()))).toEqual(['Mail', 'mail '])
    expect(device.vault.lookFor(chosen)).toEqual(ids.map(id => ({ type: 'same', id })))
  })

  it('adds nothing if one entry is wrong', () => {
    const { vault } = Device.create(core)
    const good = login('Good', 'crimson')
    const wrong: [NewEntry, string][] = [
      [
        codeEntry('Bad', 1, 5),
        'InvalidValue',
      ],
      [
        login('x'.repeat(1025), 'crimson'),
        'TooLarge',
      ],
      [
        login('Bad', 'crimson', {
          type: 'token',
          value: toUtf8('abc'),
        }),
        'NotAllowedForType',
      ],
    ]
    for (const [entry, code] of wrong) {
      expect(codeOf(() => vault.addEntries([good, entry]))).toBe(code)
      expect(vault.lookFor([good, entry])).toEqual([
        { type: 'no' },
        { type: 'invalid', error: code },
      ])
    }
    expect(vault.list()).toEqual([])
    expect(vault.needsSaving()).toBe(false)
  })

  it('refuses more than 3 MiB', () => {
    const { vault } = Device.create(core)
    const note: Edit = {
      type: 'notes',
      value: new Uint8Array(64 * 1024).fill(120),
    }
    const list = Array.from({ length: 48 }, (_, index) => login(`Entry ${index}`, 'crimson', note))
    expect(codeOf(() => vault.addEntries(list))).toBe('TooLarge')
    expect(vault.list()).toEqual([])
    expect(vault.addEntries(list.slice(1))).toHaveLength(47)
  })

  it('refuses mistakes without stopping the core', () => {
    const { vault } = Device.create(core)
    const wrong: NewEntry[] = [
      { kind: 'other' as never, edits: [] },
      {
        kind: 'code',
        edits: [
          { type: 'other' } as never,
        ],
      },
      {
        kind: 'code',
        edits: [
          { type: 'name', value: '\uD800' },
        ],
      },
    ]
    for (const entry of wrong) {
      expect(codeOf(() => vault.lookFor([entry]))).toBe('InvalidValue')
      expect(codeOf(() => vault.addEntries([
        login('Good', 'crimson'),
        entry,
      ]))).toBe('InvalidValue')
    }
    expect(vault.lookFor([])).toEqual([])
    expect(vault.addEntries([])).toEqual([])
    expect(vault.needsSaving()).toBe(false)
    vault.lock()
    expect(codeOf(() => vault.lookFor([]))).toBe('HandleUsed')
  })
})
