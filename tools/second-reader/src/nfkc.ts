// codes.md, section 1: the master password, with NFKC (UAX #15) for the data of Unicode 18.0.0.

import { utf8 } from './bytes.ts'
import { check } from './errors.ts'
import { CLASSES, COMPOSITIONS, DECOMPOSITIONS } from './unicode-18.ts'

const parse = (code: string): number => Number.parseInt(code, 16)
const entries = (table: string): string[][] => table.trim().split(/\s/).map(entry => entry.split('='))

const classes = new Map(entries(CLASSES).map(([code, value]) => [
  parse(code!),
  Number(value),
]))
const decompositions = new Map(entries(DECOMPOSITIONS).map(([code, to]) => [
  parse(code!),
  to!.split(',').map(parse),
]))
const compositions = new Map(entries(COMPOSITIONS).map(([code, from]) => [
  from!.split(',').map(parse).join(),
  parse(code!),
]))

const classOf = (code: number): number => classes.get(code) ?? 0

// Hangul syllables are calculated: The Unicode Standard, section 3.12.
const S = 0xAC00
const L = 0x1100
const V = 0x1161
const T = 0x11A7
const L_COUNT = 19
const V_COUNT = 21
const T_COUNT = 28

function decompose(code: number): number[] {
  const syllable = code - S
  if (syllable < 0 || syllable >= L_COUNT * V_COUNT * T_COUNT)
    return decompositions.get(code) ?? [code]
  const l = L + Math.floor(syllable / (V_COUNT * T_COUNT))
  const v = V + Math.floor(syllable / T_COUNT) % V_COUNT
  const t = T + syllable % T_COUNT
  return t === T
    ? [l, v]
    : [l, v, t]
}

function composePair(a: number, b: number): number | undefined {
  if (a >= L && a < L + L_COUNT && b >= V && b < V + V_COUNT)
    return S + ((a - L) * V_COUNT + b - V) * T_COUNT
  const syllable = a - S
  if (syllable >= 0 && syllable < L_COUNT * V_COUNT * T_COUNT && syllable % T_COUNT === 0 && b > T && b < T + T_COUNT)
    return a + b - T
  return compositions.get(`${a},${b}`)
}

export function nfkc(text: string): string {
  // Decompose, and put marks between two starters in the order of their classes.
  const codes: number[] = []
  let marks: number[] = []
  const flush = (): void => {
    codes.push(...marks.sort((a, b) => classOf(a) - classOf(b)))
    marks = []
  }
  for (const char of text) {
    for (const code of decompose(char.codePointAt(0)!)) {
      if (classOf(code) === 0) {
        flush()
        codes.push(code)
      }
      else {
        marks.push(code)
      }
    }
  }
  flush()

  // Compose each code point with the last starter, unless something between them blocks it.
  const result: number[] = []
  let starter = -1
  for (const code of codes) {
    const last = result.length - 1
    const blocked = last > starter && classOf(result[last]!) >= classOf(code)
    const composed = starter >= 0 && !blocked
      ? composePair(result[starter]!, code)
      : undefined
    if (composed !== undefined) {
      result[starter] = composed
      continue
    }
    result.push(code)
    if (classOf(code) === 0)
      starter = result.length - 1
  }
  return result.map(code => String.fromCodePoint(code)).join('')
}

/** What goes into Argon2id for a master password. */
export function passwordBytes(text: string): Uint8Array {
  check(text.isWellFormed(), 'InvalidValue') // 1
  const normal = nfkc(text) // 2
  check([...normal].length >= 4, 'PasswordTooShort') // 3
  const bytes = utf8(normal) // 4
  check(bytes.length < 2 ** 32, 'TooLarge')
  return bytes
}
