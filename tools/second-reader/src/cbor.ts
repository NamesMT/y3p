// format.md, section 7: CBOR.

import { bigEndian, compare, joinAll, readNumber, utf8 } from './bytes.ts'
import { check } from './errors.ts'

export type Value = bigint | Uint8Array | string | boolean | null | Value[] | CborMap
export type CborMap = Map<bigint, Value>

const MAX_ITEMS = 4_000_000
const MAX_DEPTH = 16

const TYPE = {
  number: 0,
  bytes: 2,
  text: 3,
  array: 4,
  map: 5,
} as const

/** Decode exactly one item that fills all bytes. */
export function decode(input: Uint8Array, maxDepth = MAX_DEPTH): Value {
  const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
  let position = 0
  let items = 0

  function take(length: number | bigint): Uint8Array {
    check(length <= input.length - position, 'Damaged')
    return input.subarray(position, position += Number(length))
  }

  /** The number of a first byte: in its low 5 bits, or in the 1, 2, 4 or 8 bytes after it. */
  function readArgument(low: number): bigint {
    if (low < 24)
      return BigInt(low)
    check(low <= 27, 'Damaged')
    const width = 1 << (low - 24)
    const value = readNumber(take(width))
    // The first number that does not fit in the next shorter form.
    check(value >= (width === 1
      ? 24n
      : 1n << BigInt(width * 4)), 'Damaged')
    return value
  }

  function readText(bytes: Uint8Array): string {
    try {
      return decoder.decode(bytes)
    }
    catch {
      return check(false, 'Damaged') as never
    }
  }

  function readItem(depth: number, isKey: boolean): Value {
    check(position < input.length, 'Damaged') // 1
    items += 1
    check(items <= MAX_ITEMS, 'TooLarge') // 2

    const first = input[position++]! // 3
    const type = first >> 5
    check(!isKey || type === TYPE.number, 'Damaged')
    if (first === 0xF4)
      return false
    if (first === 0xF5)
      return true
    if (first === 0xF6)
      return null
    check(Object.values<number>(TYPE).includes(type), 'Damaged')
    const argument = readArgument(first & 31)
    if (type === TYPE.number)
      return argument

    if (type === TYPE.bytes) // 4
      return take(argument).slice()
    if (type === TYPE.text)
      return readText(take(argument))

    check(depth < maxDepth, 'Damaged') // 5
    const itemsInside = type === TYPE.map
      ? argument * 2n
      : argument
    check(itemsInside <= input.length - position, 'Damaged') // 6

    if (type === TYPE.array) {
      const array: Value[] = []
      for (let i = 0; i < argument; i++)
        array.push(readItem(depth + 1, false))
      return array
    }
    const map: CborMap = new Map()
    let before = -1n
    for (let i = 0; i < argument; i++) {
      const key = readItem(depth + 1, true) as bigint
      check(key > before, 'Damaged') // 7
      before = key
      map.set(key, readItem(depth + 1, false))
    }
    return map
  }

  const value = readItem(0, false)
  check(position === input.length, 'Damaged')
  return value
}

export function encode(value: Value): Uint8Array {
  const parts: Uint8Array[] = []
  let items = 0

  function writeHead(type: number, argument: bigint | number): void {
    const width = [0, 1, 2, 4, 8].find(width => argument < (width
      ? 1n << BigInt(width * 8)
      : 24n))
    if (width === undefined)
      throw new RangeError('Over 64 bits')
    if (width === 0)
      parts.push(Uint8Array.of(type << 5 | Number(argument)))
    else
      parts.push(Uint8Array.of(type << 5 | 24 + Math.log2(width)), bigEndian(argument, width))
  }

  function writeItem(value: Value): void {
    items += 1
    check(items <= MAX_ITEMS, 'TooLarge')
    if (value === null) {
      parts.push(Uint8Array.of(0xF6))
    }
    else if (typeof value === 'boolean') {
      parts.push(Uint8Array.of(value ? 0xF5 : 0xF4))
    }
    else if (typeof value === 'bigint') {
      writeHead(TYPE.number, value)
    }
    else if (typeof value === 'string') {
      check(value.isWellFormed(), 'InvalidValue') // Section 8: `utf8` would replace the wrong characters.
      const bytes = utf8(value)
      writeHead(TYPE.text, bytes.length)
      parts.push(bytes)
    }
    else if (value instanceof Uint8Array) {
      writeHead(TYPE.bytes, value.length)
      parts.push(value)
    }
    else if (Array.isArray(value)) {
      writeHead(TYPE.array, value.length)
      value.forEach(writeItem)
    }
    else {
      writeHead(TYPE.map, value.size)
      const ascending = [
        ...value.keys(),
      ].sort((a, b) => Number(a - b))
      for (const key of ascending) {
        writeItem(key)
        writeItem(value.get(key)!)
      }
    }
  }

  writeItem(value)
  return joinAll(parts)
}

/** Compares two values by their encoded bytes. */
export const compareValues = (a: Value, b: Value): number => compare(encode(a), encode(b))
