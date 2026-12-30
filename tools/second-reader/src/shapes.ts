// format.md, section 8, "Building blocks": checks of the shape of CBOR values. All of them give `InvalidContents`.

import type { CborMap, Value } from './cbor.ts'
import { MAX_NUMBER, MAX_TICK } from './bytes.ts'
import { compareValues } from './cbor.ts'
import { check } from './errors.ts'

export type Stamp = [tick: bigint, deviceId: Uint8Array]
/** A list of seen edits: at most one tick for each device id. */
export type List = [deviceId: Uint8Array, tick: bigint][]

/** Refuses a value that does not have the shape. */
export type Shape = (value: Value) => void

export function must(ok: boolean): asserts ok {
  check(ok, 'InvalidContents')
}

export function asArray(value: Value | undefined): Value[] {
  must(Array.isArray(value))
  return value
}

export function asMap(value: Value | undefined): CborMap {
  must(value instanceof Map)
  return value
}

/** The number of bytes, or any number of them. */
export function bytes(length?: number): Shape {
  return value =>
    must(value instanceof Uint8Array && (length === undefined || value.length === length))
}

export function number(min: bigint, max: bigint): Shape {
  return value =>
    must(typeof value === 'bigint' && value >= min && value <= max)
}

export const text: Shape = value => must(typeof value === 'string')

export const anything: Shape = () => {}

export const orNull = (shape: Shape): Shape => value => value === null || shape(value)

/** An array with exactly these items. */
export function tuple(...shapes: Shape[]): Shape {
  return (value) => {
    const items = asArray(value)
    must(items.length === shapes.length)
    shapes.forEach((shape, i) => shape(items[i]!))
  }
}

/** An array in ascending order of the encoded key, without repeats. */
export function sorted(item: Shape, keyOf: (item: any) => Value, most = Infinity): Shape {
  return (value) => {
    const items = asArray(value)
    must(items.length <= most)
    items.forEach(item)
    const keys = items.map(keyOf)
    must(keys.every((key, i) => i === 0 || compareValues(keys[i - 1]!, key) < 0))
  }
}

/** A table by key or field number. */
export function numbered<T>(table: Record<number, T>): Map<bigint, T> {
  return new Map(Object.entries(table).map(([key, value]) => [
    BigInt(key),
    value,
  ]))
}

export const date = number(0n, MAX_NUMBER)
export const sequence = number(1n, MAX_NUMBER)
export const tick = number(1n, MAX_TICK)
export const deviceId = bytes(8)
export const stamp = tuple(tick, deviceId)
export const list = sorted(tuple(deviceId, tick), ([id]) => id)
