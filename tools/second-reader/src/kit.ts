// codes.md, sections 2 and 3: symbols and the kit code.

import { bigEndian, equal, join, readNumber, utf8 } from './bytes.ts'
import { sha256 } from './crypto.ts'
import { check } from './errors.ts'

export const SYMBOLS = '0123456789ABCDEFGHJKMNPQRSTVWXYZ'

/** Reading typed symbols. */
export function readSymbols(typed: string, count: number): string {
  const symbols = typed
    .replace(/[\t\n\r -]/g, '') // 1
    .replace(/[a-z]/g, letter => letter.toUpperCase()) // 2
    .replaceAll('O', '0') // 3
    .replace(/[IL]/g, '1')
  check(symbols.length === count && [...symbols].every(symbol => SYMBOLS.includes(symbol)), 'TypingMistake') // 4
  return symbols
}

/** One random symbol for each byte. */
export function randomSymbols(random: Uint8Array): string {
  return Array.from(random, byte => SYMBOLS[byte % 32]).join('')
}

/** `XXXXX-XXXXX-...` */
export const inGroups = (symbols: string): string => symbols.match(/.{5}/g)!.join('-')

const KIT_VERSION = 1

/** What the checksum is calculated from. */
export function kitHashed(version: number, type: number, key: Uint8Array): Uint8Array {
  return join(utf8('y3p/kit'), Uint8Array.of(version, type), key)
}

export const kitChecksum = (hashed: Uint8Array): Uint8Array => sha256(hashed).slice(0, 2)

export function writeKit(type: number, key: Uint8Array): string {
  check((type === 1 || type === 2) && key.length === 16, 'InvalidValue')
  const checksum = kitChecksum(kitHashed(KIT_VERSION, type, key))
  let bits = BigInt(KIT_VERSION) << 2n | BigInt(type)
  bits = bits << 128n | readNumber(key)
  bits = bits << 16n | readNumber(checksum)
  const symbols = Array.from({ length: 30 }, (_, i) => SYMBOLS[Number(bits >> BigInt(145 - 5 * i) & 31n)])
  return inGroups(symbols.join(''))
}

export function readKit(typed: string): { type: number, key: Uint8Array } {
  const symbols = readSymbols(typed, 30) // 1
  const bits = [...symbols].reduce((bits, symbol) => bits << 5n | BigInt(SYMBOLS.indexOf(symbol)), 0n)
  const version = Number(bits >> 146n)
  const type = Number(bits >> 144n & 3n)
  const key = bigEndian(bits >> 16n & 2n ** 128n - 1n, 16)
  const checksum = bigEndian(bits & 0xFFFFn, 2)
  check(equal(checksum, kitChecksum(kitHashed(version, type, key))), 'TypingMistake') // 2
  check(version === KIT_VERSION, 'NeedsNewerVersion') // 3
  check(type === 1 || type === 2, 'InvalidValue') // 4
  return { type, key }
}
