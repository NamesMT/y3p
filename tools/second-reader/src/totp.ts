// codes.md, section 6: one-time codes.

import type { CborMap } from './cbor.ts'
import type { Version } from './fields.ts'
import type { Entries, Trash } from './merge.ts'
import type { List } from './shapes.ts'
import { hmac } from '@noble/hashes/hmac.js'
import { sha1 } from '@noble/hashes/legacy.js'
import { sha256, sha512 } from '@noble/hashes/sha2.js'
import { bigEndian, equal, MAX_NUMBER, readNumber } from './bytes.ts'
import { check } from './errors.ts'
import { coversList } from './fields.ts'
import { openValue } from './lock.ts'

const HASHES = new Map([
  [1n, sha1],
  [2n, sha256],
  [3n, sha512],
])

export interface CodeSettings {
  secret: Uint8Array
  algorithm: bigint
  digits: bigint
  period: bigint
}

export function oneTimeCode({ secret, algorithm, digits, period }: CodeSettings, milliseconds: bigint) {
  const hash = HASHES.get(algorithm) // 1
  check(hash !== undefined
    && secret.length >= 1 && secret.length <= 128
    && digits >= 6n && digits <= 8n
    && period >= 1n && period <= 300n
    && milliseconds >= 0n && milliseconds <= MAX_NUMBER, 'InvalidValue')
  const seconds = milliseconds / 1000n // 2
  const counter = seconds / period
  const mac = hmac(hash, secret, bigEndian(counter, 8)) // 3
  const offset = mac.at(-1)! % 16 // 4
  const number = readNumber(mac.slice(offset, offset + 4)) & 0x7FFFFFFFn // 5
  const code = (number % 10n ** digits).toString().padStart(Number(digits), '0') // 6
  const secondsLeft = period - seconds % period // 7
  return {
    counter,
    mac,
    offset,
    number,
    code,
    secondsLeft,
  }
}

const CODE_FIELD = 6n

/** The code of an entry in shared contents that were checked. */
export function codeOfEntry(shared: CborMap, id: Uint8Array, milliseconds: bigint, key?: Uint8Array) {
  const entry = (shared.get(3n) as Entries).find(([other]) => equal(other, id))?.[1] // 1
  const trash = entry?.get(4n) as Trash | undefined
  check(entry !== undefined && !(trash && coversList(trash[1], entry.get(2n) as List)), 'NotFound')
  check([1n, 2n].includes(entry.get(1n) as bigint), 'NotAllowedForType') // 2
  const field = (entry.get(3n) as CborMap).get(CODE_FIELD) as [bigint, List, Version[]] | undefined // 3
  const current = field?.[2].at(-1)
  check(current !== undefined, 'NotFound')
  const [secret, algorithm, digits, period] = openValue(key, CODE_FIELD, current[1]) as [Uint8Array, bigint, bigint, bigint]
  return oneTimeCode({ secret, algorithm, digits, period }, milliseconds)
}
