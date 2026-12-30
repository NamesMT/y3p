// The command for crossing tests with another implementation. README.md describes both JSON forms.
//
//   node src/cross.ts <in.json> <out.json>

import type { CborMap } from './cbor.ts'
import type { Place } from './file.ts'
import type { Fields, Json } from './json.ts'
import type { Credential } from './slots.ts'
import { readFileSync, writeFileSync } from 'node:fs'
import process from 'node:process'
import { readBody, sharedOf } from './body.ts'
import { equal, hex, unhex } from './bytes.ts'
import { vaultAreas } from './cases.ts'
import { decode, encode } from './cbor.ts'
import { check, VaultError } from './errors.ts'
import { openFile, writeFile } from './file.ts'
import { joinSlots, mergeShared } from './merge.ts'
import { passwordBytes } from './nfkc.ts'
import { writeSlots } from './slots.ts'

interface CrossCase {
  name: string
  a: string
  b: string
  key: { vault_key: string } | { password: string, secret_key: string }
  device_id: string
  sequence: string
  file_salt: string
  nonce: string
  notes?: string
}

function openVault(file: string, key: CrossCase['key'], place?: Place) {
  const credential: Credential | { vaultKey: Uint8Array } = 'vault_key' in key
    ? {
        vaultKey: unhex(key.vault_key),
      }
    : {
        secretKey: unhex(key.secret_key),
        password: passwordBytes(key.password),
      }
  return openFile(unhex(file), credential, place)
}

function runCase(input: CrossCase): { file: string, contents: string } {
  const a = openVault(input.a, input.key)
  const bodyOfA = readBody(a.contents, a.header.minReader, a.header.deviceId)
  check(a.header.minReader === 1, 'ReadOnly')

  const idOfB = unhex(input.b).slice(23, 31)
  const b = openVault(input.b, input.key, { vaultId: a.header.vaultId, deviceId: idOfB })
  check(equal(a.vaultKey, b.vaultKey), 'Damaged')
  check(b.header.minReader === 1, 'NeedsNewerVersion')
  const bodyOfB = readBody(b.contents, b.header.minReader, b.header.deviceId)

  const notes = input.notes === undefined
    ? bodyOfA.get(5n)!
    : decode(unhex(input.notes))
  const body: CborMap = mergeShared(sharedOf(bodyOfA), sharedOf(bodyOfB)).set(5n, notes)
  const contents = encode(body)
  const place = {
    vaultId: a.header.vaultId,
    deviceId: unhex(input.device_id),
  }
  const file = writeFile({
    ...place,
    sequence: BigInt(input.sequence),
    minReader: 1,
    fileSalt: unhex(input.file_salt),
    nonce: unhex(input.nonce),
    slots: writeSlots(joinSlots(a.header.slotList, b.header.slotList)),
  }, a.vaultKey, contents)

  // format.md, section 5, step 6: read the result back.
  readBody(openFile(file, { vaultKey: a.vaultKey }, place).contents, 1, place.deviceId)
  return {
    file: hex(file),
    contents: hex(contents),
  }
}

const [inputPath, outputPath] = process.argv.slice(2)
if (inputPath === undefined || outputPath === undefined)
  throw new Error('Usage: node src/cross.ts <in.json> <out.json>')

/** A step of a device: a case of vectors/README.md, whose files are names in `files`. */
interface Step { area: string, input: Fields }

function withFiles(value: Json, files: Record<string, string>): Json {
  if (Array.isArray(value))
    return value.map(item => withFiles(item, files))
  if (typeof value !== 'object' || value === null)
    return value
  return Object.fromEntries(Object.entries(value).map(([key, item]) => [
    key,
    key === 'file'
      ? files[item as string]!
      : withFiles(item, files),
  ]))
}

function orError<T>(run: () => T): T | { error: string } {
  try {
    return run()
  }
  catch (error) {
    if (error instanceof VaultError)
      return { error: error.code }
    throw error
  }
}

const { cases = [], steps = [], files = {} } = JSON.parse(readFileSync(inputPath, 'utf8')) as {
  cases?: CrossCase[]
  steps?: Step[]
  files?: Record<string, string>
}
const results = {
  cases: cases.map(input => ({
    name: input.name,
    ...orError(() => runCase(input)),
  })),
  steps: steps.map(({ area, input }) => orError(() => vaultAreas[area]!(withFiles(input, files) as Fields))),
}
writeFileSync(outputPath, `${JSON.stringify(results)}\n`)
