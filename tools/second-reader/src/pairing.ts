// codes.md, section 4: pairing and storage update codes.

import type { CborMap, Value } from './cbor.ts'
import type { Shape } from './shapes.ts'
import { Buffer } from 'node:buffer'
import { bigEndian, equal, FORMAT_VERSION, join, label, readNumber, utf8 } from './bytes.ts'
import { decode, encode } from './cbor.ts'
import { deriveKey, hashPassword, open, seal } from './crypto.ts'
import { check } from './errors.ts'
import { inGroups, randomSymbols, readSymbols } from './kit.ts'
import { anything, asArray, asMap, bytes, deviceId, must, number, numbered, sequence, sorted, text, tuple } from './shapes.ts'

export type Purpose = 'pairing' | 'storage'

const PURPOSES = {
  pairing: {
    number: 1,
    prefix: 'y3p-pair:',
    keys: [1n, 2n, 3n, 4n, 5n],
  },
  storage: {
    number: 2,
    prefix: 'y3p-store:',
    keys: [1n, 3n],
  },
}
const MAGIC = utf8('Y3PC')
const MAX_BYTES = 65_536
const MAX_CHARACTERS = 87_382

/** What the key of a code needs beside the pairing password: the vault key, for a storage update code. */
function keyPart(purpose: Purpose, vaultKey: Uint8Array | null): Uint8Array {
  if (purpose === 'pairing')
    return new Uint8Array()
  check(vaultKey !== null, 'NotFound')
  return vaultKey
}

function codeKey(purpose: Purpose, password: string, part: Uint8Array, header: Uint8Array) {
  const salt = header.slice(8, 24)
  const hash = hashPassword(utf8(password), salt, header[7]!)
  return {
    hash,
    key: deriveKey(join(hash, part), salt, label(`code/${purpose}`)),
  }
}

/** The vault key is that of the unlocked vault, or `null`. A pairing code does not use it. */
export function writeCode(purpose: Purpose, vaultKey: Uint8Array | null, passwordRandom: Uint8Array, salt: Uint8Array, nonce: Uint8Array, contents: Value) {
  const part = keyPart(purpose, vaultKey)
  const symbols = randomSymbols(passwordRandom)
  const cbor = encode(contents)
  const header = join(MAGIC, bigEndian(FORMAT_VERSION, 2), Uint8Array.of(PURPOSES[purpose].number, 1), salt, nonce)
  const { hash, key } = codeKey(purpose, symbols, part, header)
  const all = join(header, seal(key, nonce, header, cbor))
  check(all.length <= MAX_BYTES, 'TooLarge')
  const code = PURPOSES[purpose].prefix + Buffer.from(all).toString('base64url')
  return {
    password: inGroups(symbols),
    cbor,
    header,
    hash,
    key,
    code,
  }
}

/** Steps 1 to 14: the CBOR in a code. The vault key is as in `writeCode`. */
export function openCode(purpose: Purpose, vaultKey: Uint8Array | null, typed: string, password: string): Uint8Array {
  const code = typed.replace(/[\t\n\r ]/g, '') // 1
  const other = purpose === 'pairing'
    ? 'storage'
    : 'pairing'
  check(!code.startsWith(PURPOSES[other].prefix), 'WrongCodeKind') // 2
  check(code.startsWith(PURPOSES[purpose].prefix), 'UnknownFormat') // 3
  const encoded = code.slice(PURPOSES[purpose].prefix.length)
  check([...encoded].length <= MAX_CHARACTERS, 'TooLarge') // 4
  const all = new Uint8Array(Buffer.from(encoded, 'base64url')) // 5
  check(Buffer.from(all).toString('base64url') === encoded, 'Damaged')
  const magic = all.slice(0, 4)
  check(equal(magic, MAGIC.slice(0, magic.length)), 'UnknownFormat') // 6
  check(all.length >= 6, 'Damaged') // 7
  check(readNumber(all.slice(4, 6)) === FORMAT_VERSION, 'UnknownFormat') // 8
  check(all.length >= 64, 'Damaged') // 9
  check(all[6] === PURPOSES[purpose].number, 'WrongCodeKind') // 10
  check(all[7] === 1 || all[7] === 2, 'Damaged') // 11
  const symbols = readSymbols(password, 10) // 12
  const part = keyPart(purpose, vaultKey) // 13
  const header = all.slice(0, 48)
  const cbor = open(codeKey(purpose, symbols, part, header).key, header.slice(24), header, all.slice(48))
  check(cbor !== undefined, 'WrongCredential') // 14
  return cbor
}

const flag: Shape = value => must(typeof value === 'boolean')

/** The settings of each kind of storage. */
const STORAGE_KINDS = numbered({
  1: numbered({ 1: text, 2: text }),
  2: numbered({
    1: text,
    2: text,
    3: text,
    4: text,
    5: text,
    6: text,
    7: flag,
  }),
  3: numbered({ 1: text, 2: text, 3: text }),
  4: numbered({ 1: text, 2: text }),
})

const storage: Shape = (value) => {
  tuple(number(1n, 4n), anything)(value)
  const [kind, settings] = value as [bigint, Value]
  for (const [key, shape] of STORAGE_KINDS.get(kind)!) {
    must(asMap(settings).has(key))
    shape(asMap(settings).get(key)!)
  }
}

const knownFiles: Shape = (value) => {
  sorted(tuple(deviceId, sequence, bytes(8)), ([id]) => id)(value)
  must(asArray(value).length > 0)
}

const CONTENTS = numbered({
  1: bytes(16),
  2: bytes(16),
  3: storage,
  4: bytes(32),
  5: knownFiles,
})

/** Steps 15 to 20: the contents of a code. */
export function readCodeContents(purpose: Purpose, cbor: Uint8Array): CborMap {
  const contents = asMap(decode(cbor)) // 15, 16
  const { keys } = PURPOSES[purpose]
  check(contents.keys().every(key => keys.includes(key)), 'NeedsNewerVersion') // 17
  const place = contents.get(3n)
  if (Array.isArray(place) && place.length === 2 && typeof place[0] === 'bigint') {
    const shapes = STORAGE_KINDS.get(place[0])
    check(shapes !== undefined, 'NeedsNewerVersion') // 18
    if (place[1] instanceof Map)
      check(place[1].keys().every(key => shapes.has(key)), 'NeedsNewerVersion') // 19
  }
  for (const key of keys) { // 20
    must(contents.has(key))
    CONTENTS.get(key)!(contents.get(key)!)
  }
  return contents
}

/** Step 21, for a storage update code. */
export function checkUnlockedVault(contents: CborMap, vaultId: Uint8Array): void {
  check(equal(contents.get(1n) as Uint8Array, vaultId), 'WrongPlace')
}
