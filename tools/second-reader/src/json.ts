// The forms of vectors/README.md.

import type { CborMap, Value } from '../src/cbor.ts'
import { readFileSync } from 'node:fs'
import { FORMAT_VERSION, hex, unhex } from '../src/bytes.ts'

export type Json = string | number | boolean | null | Json[] | { [key: string]: Json }
export type Fields = Record<string, any>

export interface Case {
  name: string
  input: Fields
  expect: Fields
}

export const vectorsFolder = new URL('../../../vectors/', import.meta.url)

export function readCases(area: string): Case[] {
  const { format, cases, ...rest } = JSON.parse(readFileSync(new URL(`${area}.json`, vectorsFolder), 'utf8'))
  if (format !== FORMAT_VERSION.toString(16).padStart(4, '0') || Object.keys(rest).length > 0)
    throw new Error(`${area}.json has another form`)
  return cases
}

/** CBOR values. */
export function fromJson(json: Json): Value {
  if (json === null || typeof json === 'boolean')
    return json
  if (Array.isArray(json))
    return json.map(fromJson)
  if (typeof json === 'object') {
    return new Map(Object.entries(json).map(([key, value]) => [
      BigInt(key),
      fromJson(value),
    ]))
  }
  if (typeof json === 'string' && json.startsWith('h:'))
    return unhex(json.slice(2))
  if (typeof json === 'string' && json.startsWith('t:'))
    return json.slice(2)
  if (typeof json === 'string' && /^\d+$/.test(json))
    return BigInt(json)
  throw new Error(`Not a CBOR value: ${JSON.stringify(json)}`)
}

export const mapFromJson = (json: Json): CborMap => fromJson(json) as CborMap

export function toJson(value: Value): Json {
  if (value === null || typeof value === 'boolean')
    return value
  if (typeof value === 'bigint')
    return value.toString()
  if (typeof value === 'string')
    return `t:${value}`
  if (value instanceof Uint8Array)
    return `h:${hex(value)}`
  if (Array.isArray(value))
    return value.map(toJson)
  return Object.fromEntries([...value].map(([key, item]) => [
    key.toString(),
    toJson(item),
  ]))
}

/** A long value in parts, joined to one string. */
export function joinParts(value: Json, fileOf?: (name: string) => string): string {
  if (typeof value === 'string')
    return value
  if (Array.isArray(value))
    return value.map(part => joinParts(part, fileOf)).join('')
  const { repeat, times, file_of: name, start, end, ...rest } = value as Fields
  if (Object.keys(rest).length > 0)
    throw new Error(`Unknown part: ${Object.keys(value as Fields)}`)
  return name === undefined
    ? repeat.repeat(times)
    : fileOf!(name).slice(start * 2, end * 2)
}

/** The fields of an object, and which of them were read. */
export function watchFields(fields: Fields): { fields: Fields, unread: () => string[] } {
  const read = new Set<string | symbol>()
  return {
    fields: new Proxy(fields, {
      get(target, key) {
        read.add(key)
        return Reflect.get(target, key)
      },
    }),
    unread: () => Object.keys(fields).filter(key => !read.has(key)),
  }
}
