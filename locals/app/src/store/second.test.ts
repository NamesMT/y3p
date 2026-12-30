import type { Row } from './second'
import { describe, expect, it } from 'vitest'
import { pack, unpack } from './second'
import { fileOf, rowOf } from './testing'

describe('pack and unpack', () => {
  it('give the whole row back', async () => {
    const row = rowOf({
      file: fileOf(['one', 'two'], 5000),
      removedAt: 5,
      exported: {
        at: 7,
        kitId: null,
        passwordSet: 2,
        entries: 3,
        mark: new Uint8Array([0, 255]),
      },
      kitSaved: 'kit',
    })
    expect(await unpack(await pack(row))).toEqual(row)
  })

  it('keep a state that they do not know', async () => {
    const state = {
      removed: true,
      large: 2n ** 64n - 1n,
      negative: -5n,
      half: 0.5,
      list: [
        'n',
        '5',
        ['b', 'AA=='],
        [],
        new Uint8Array(0),
        null,
        { n: '5', b: 5n },
      ],
      n: 'a name like that of a type',
      text: 'Ä 🔑 \0 "',
    }
    const row = rowOf({ state: state as never })
    expect((await unpack(await pack(row)))!.state).toEqual(state)
  })

  it('refuse what they cannot keep, and an empty file', async () => {
    for (const wrong of [
      new Map(),
      new Date(),
      Number.NaN,
      () => {},
    ]) {
      await expect(pack(rowOf({
        state: { wrong } as never,
      })), String(wrong)).rejects.toThrow(TypeError)
    }
    // This is what a buffer looks like that was given away to another worker.
    await expect(pack(rowOf({
      file: new Uint8Array(0),
    }))).rejects.toThrow(TypeError)
  })

  it('give nothing for a file that was cut, longer, or changed anywhere', async () => {
    const packed = await pack(rowOf({
      file: fileOf(['one'], 100),
    }))
    const found: (Row | null)[] = [await unpack(new Uint8Array([...packed, 0]))]
    for (let at = 0; at < packed.length; at++) {
      found.push(await unpack(packed.slice(0, at)))
      const changed = packed.slice()
      changed[at]! ^= 1 << (at % 8)
      found.push(await unpack(changed))
    }
    expect(found.every(row => row === null)).toBe(true)
  })

  it('give nothing for random files, also with the right checksum', async () => {
    for (let i = 0; i < 2000; i++) {
      const random = crypto.getRandomValues(new Uint8Array(i % 200))
      expect(await unpack(random)).toBeNull()
      if (random.length < 40)
        continue
      // A length that lies inside the file
      random.set([0, 0, 0, i % random.length], 32)
      random.set(new Uint8Array(await crypto.subtle.digest('SHA-256', random.subarray(32))))
      expect(await unpack(random)).toBeNull()
    }
  })
})
