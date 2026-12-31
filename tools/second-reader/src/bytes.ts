// format.md, section 1: basic values.

import { Buffer } from 'node:buffer'

/** Text as UTF-8. Text in "quotes" in a formula is always ASCII. */
export const utf8 = (text: string): Uint8Array => new TextEncoder().encode(text)

/** `P"text"`: the text after the label prefix. */
export const label = (text: string): Uint8Array => utf8(`y3p/1/${text}`)

export const joinAll = (parts: Uint8Array[]): Uint8Array => new Uint8Array(Buffer.concat(parts))

/** `a || b || ...` */
export const join = (...parts: Uint8Array[]): Uint8Array => joinAll(parts)

export const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString('hex')

export function unhex(text: string): Uint8Array {
  if (!/^(?:[0-9a-f]{2})*$/.test(text))
    throw new TypeError('Not lower-case hex')
  return new Uint8Array(Buffer.from(text, 'hex'))
}

/** A number as big-endian bytes with a fixed width. */
export function bigEndian(value: bigint | number, width: number): Uint8Array {
  return unhex(BigInt(value).toString(16).padStart(width * 2, '0'))
}

export function readNumber(bytes: Uint8Array): bigint {
  return BigInt(`0x0${hex(bytes)}`)
}

/** Byte order: below 0 if `a` is smaller, 0 if both are equal. */
export const compare = (a: Uint8Array, b: Uint8Array): number => Buffer.compare(a, b)

export const equal = (a: Uint8Array, b: Uint8Array): boolean => compare(a, b) === 0

export const isZero = (bytes: Uint8Array): boolean => bytes.every(byte => byte === 0)

export const FORMAT_VERSION = 0x0002n
export const MAX_NUMBER = 2n ** 64n - 1n
export const MAX_TICK = 2n ** 63n - 1n
