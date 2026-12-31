// format.md, section 8, "Passkeys of websites": the form of fields 17 and 257.

import type { Value } from './cbor.ts'
import type { Shape } from './shapes.ts'
import { utf8 } from './bytes.ts'
import { compareValues } from './cbor.ts'
import { bytes, date, must, number, orNull, text, tuple } from './shapes.ts'

const ES256 = 1n

function between(min: number, max: number): Shape {
  return value => must(value instanceof Uint8Array && value.length >= min && value.length <= max)
}

const rpId: Shape = (value) => {
  must(typeof value === 'string')
  const { length } = utf8(value)
  must(length >= 1 && length <= 253)
}

const SAME = [
  number(1n, 65_535n),
  between(1, 1023),
  rpId,
  between(0, 64),
]

export const passkeySecret: Shape = (value) => {
  tuple(...SAME, between(1, 4096), orNull(bytes(32)), number(0n, 1n))(value)
  const [algorithm, , , , privateKey] = value as Value[]
  if (algorithm === ES256)
    bytes(32)(privateKey!)
}

export const passkeyInfo: Shape = tuple(...SAME, text, text, date)

export function hasShape(value: Value, shape: Shape): boolean {
  try {
    shape(value)
    return true
  }
  catch {
    return false
  }
}

/** Whether both have their form and are about the same passkey. */
export function fits(secret: Value, info: Value): boolean {
  return hasShape(secret, passkeySecret) && hasShape(info, passkeyInfo)
    && compareValues((secret as Value[]).slice(0, SAME.length), (info as Value[]).slice(0, SAME.length)) === 0
}
