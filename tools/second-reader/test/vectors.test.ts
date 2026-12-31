// One test for each area in vectors/. Each case must use every field that it has: an unknown one fails.

import type { Case, Fields } from '../src/json.ts'
import type { LocalPurpose } from '../src/local-secret.ts'
import type { Slot, SlotInputs } from '../src/slots.ts'
import { readdirSync } from 'node:fs'
import { describe, expect, it, vi } from 'vitest'
import { contentDigest, readBody } from '../src/body.ts'
import { bigEndian, hex, unhex } from '../src/bytes.ts'
import { sitePasskeyCase, vaultAreas } from '../src/cases.ts'
import { compareValues, decode, encode } from '../src/cbor.ts'
import { secretKeyOf } from '../src/crypto.ts'
import { check, VaultError } from '../src/errors.ts'
import { coversList, joinFields, joinLists, readHistory } from '../src/fields.ts'
import { bodyKey, checkStoredSize, fingerprint, openFile, writeFile } from '../src/file.ts'
import { fromJson, joinParts, mapFromJson, readCases, toJson, vectorsFolder, watchFields } from '../src/json.ts'
import { inGroups, kitChecksum, kitHashed, randomSymbols, readKit, writeKit } from '../src/kit.ts'
import { localSecretKey, openLocalSecret, sealLocalSecret } from '../src/local-secret.ts'
import { joinSlots, mergeShared } from '../src/merge.ts'
import { passwordBytes } from '../src/nfkc.ts'
import { checkUnlockedVault, openCode, readCodeContents, writeCode } from '../src/pairing.ts'
import { openWithPasskey, passkeyKey, sealForPasskey } from '../src/passkey.ts'
import { emptyRecoverySlot, makeSlot, MAX_SLOTS_BYTES, openSlot, readSlot, readSlots, slotsFingerprint, writeSlots } from '../src/slots.ts'
import { splitShared } from '../src/split.ts'
import { codeOfEntry, oneTimeCode } from '../src/totp.ts'

// Argon2id is slow here, so each input is hashed once.
vi.mock('@noble/hashes/argon2.js', async (importOriginal) => {
  const { argon2id } = await importOriginal<typeof import('@noble/hashes/argon2.js')>()
  const known = new Map<string, Uint8Array>()
  return {
    argon2id: (password: Uint8Array, salt: Uint8Array, options: object) => {
      const key = JSON.stringify([
        hex(password),
        hex(salt),
        options,
      ])
      known.set(key, known.get(key) ?? argon2id(password, salt, options as Parameters<typeof argon2id>[2]))
      return known.get(key)!
    },
  }
})

/** Hex of a file that `file.json` has in full. */
const fileOf = (name: string): string => joinParts(readCases('file').find(one => one.name === name)!.expect.file)

/** format.md, section 12. */
const EXAMPLE_VAULT_KEY = unhex('202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f')
const EXAMPLE_VAULT_ID = unhex('000102030405060708090a0b0c0d0e0f')

/** UTF-16 code units, which can have an unpaired surrogate. */
function textOf(units: string): string {
  return String.fromCharCode(...units.match(/.{4}/g)!.map(unit => Number.parseInt(unit, 16)))
}

/** What a writer must refuse. Reading it back would hide that, because the reader refuses it too. */
const notRefused: Fields = { written: true }

/** Does what the area says, and gives what `expect` must have. An error is thrown. */
type Run = (input: Fields, expected: Fields) => Fields

const areas: Record<string, Run> = {
  'cbor': (input, expected) => {
    if ('utf16' in input) {
      return {
        cbor: hex(encode(textOf(input.utf16))),
      }
    }
    if ('a' in input)
      return { order: ['less', 'equal', 'greater'][Math.sign(compareValues(fromJson(input.a), fromJson(input.b))) + 1] }
    const bytes = unhex(joinParts(input.cbor))
    const value = decode(bytes)
    expect(hex(encode(value)) === hex(bytes)).toBe(true)
    if (!('value' in expected))
      return {}
    expect(hex(encode(fromJson(expected.value)))).toBe(hex(bytes))
    return {
      value: toJson(value),
    }
  },

  'nfkc': (input) => {
    const text = 'text' in input
      ? input.text
      : textOf(input.utf16)
    return {
      password_bytes: hex(passwordBytes(text)),
    }
  },

  'kit': (input, expected) => {
    if ('random' in input) {
      return {
        kit_id: randomSymbols(unhex(input.random)),
      }
    }
    if ('code' in input) {
      const { type, key } = readKit(input.code)
      return {
        type,
        key: hex(key),
      }
    }
    const key = unhex(input.key)
    const code = writeKit(input.type, key)
    if ('error' in expected)
      return notRefused
    expect(readKit(code)).toEqual({ type: input.type, key })
    const hashed = kitHashed(1, input.type, key)
    return {
      hashed: hex(hashed),
      checksum: hex(kitChecksum(hashed)),
      code,
    }
  },

  'totp': (input) => {
    const { time_ms } = input
    if ('shared' in input) {
      const shared = mapFromJson(checkedShared(input.shared))
      const { code, secondsLeft } = codeOfEntry(shared, unhex(input.id), BigInt(time_ms))
      return {
        code,
        seconds_left: Number(secondsLeft),
      }
    }
    const { secret, algorithm, digits, period } = input
    const settings = {
      secret: unhex(secret),
      algorithm: BigInt(algorithm),
      digits: BigInt(digits),
      period: BigInt(period),
    }
    const { counter, mac, offset, number, code, secondsLeft } = oneTimeCode(settings, BigInt(time_ms))
    return {
      counter: counter.toString(),
      mac: hex(mac),
      offset,
      number: Number(number),
      code,
      seconds_left: Number(secondsLeft),
    }
  },

  'password-slot': (input) => {
    const credential = () => ({
      secretKey: unhex(input.secret_key),
      password: passwordBytes(input.password),
    })
    const vaultId = unhex(input.vault_id)
    if ('slot' in input)
      return openedKeys(openSlot(vaultId, readWholeSlot(input.slot), credential()))
    const made = makeSlot(vaultId, credential(), unhex(input.vault_key), unhex(input.lock_key), {
      ...slotInputs(input),
      setting: input.setting,
      hashSalt: unhex(input.hash_salt),
    })
    const slot = readWholeSlot(hex(writeSlots([made.slot])))
    expect(openedKeys(openSlot(vaultId, slot, credential()))).toEqual({ vault_key: input.vault_key, lock_key: input.lock_key })
    return {
      hash: hex(made.hash!),
      ...slotResults(made),
    }
  },

  'recovery-slot': (input) => {
    const vaultId = unhex(input.vault_id)
    if ('slot' in input) {
      return openedKeys(openSlot(vaultId, readWholeSlot(input.slot), {
        recoveryCode: unhex(input.recovery_code),
      }))
    }
    if (input.recovery_code === null) {
      return {
        slot: hex(writeSlots([
          emptyRecoverySlot(BigInt(input.tick), unhex(input.device_id)),
        ])),
      }
    }
    const credential = {
      recoveryCode: unhex(input.recovery_code),
    }
    const made = makeSlot(vaultId, credential, unhex(input.vault_key), unhex(input.lock_key), slotInputs(input))
    const slot = readWholeSlot(hex(writeSlots([made.slot])))
    expect(openedKeys(openSlot(vaultId, slot, credential))).toEqual({ vault_key: input.vault_key, lock_key: input.lock_key })
    return slotResults(made)
  },

  'slots': (input, expected) => {
    const bytes = unhex(joinParts(input.slots))
    check(bytes.length <= MAX_SLOTS_BYTES, 'TooLarge') // Step 8. In a file it comes before the slots.
    const slots = readSlots(bytes)
    expect(hex(writeSlots(slots))).toBe(hex(bytes))
    for (const slot of expected.slots)
      slot.contents = joinParts(slot.contents)
    return {
      slots: slots.map(({ type, id, tick, deviceId, contents }) =>
        ({
          type,
          slot_id: hex(id),
          tick: tick.toString(),
          device_id: hex(deviceId),
          contents: hex(contents),
        })),
      fingerprint: hex(slotsFingerprint(bytes)),
    }
  },

  'file': (input, expected) => {
    const vaultKey = unhex(input.vault_key)
    if ('file' in input) {
      const file = unhex(joinParts(input.file, fileOf))
      if (input.from_storage)
        checkStoredSize(file)
      const place = input.place && {
        vaultId: unhex(input.place.vault_id),
        deviceId: unhex(input.place.device_id),
      }
      return {
        contents: hex(openFile(file, { vaultKey }, place).contents),
      }
    }
    const contents = joinParts(input.contents)
    const place = {
      vaultId: unhex(input.vault_id),
      deviceId: unhex(input.device_id),
    }
    const fields = {
      ...place,
      sequence: BigInt(input.sequence),
      minReader: input.min_reader,
      fileSalt: unhex(input.file_salt),
      nonce: unhex(input.nonce),
      slots: unhex(joinParts(input.slots)),
    }
    const file = writeFile(fields, vaultKey, unhex(contents))
    if ('error' in expected)
      return notRefused
    const opened = openFile(file, { vaultKey }, place)
    expect(opened.header).toMatchObject(fields)
    expect(hex(opened.contents) === contents).toBe(true)
    // The largest files are not in their case.
    if (!('file' in expected)) {
      return {
        fingerprint: hex(fingerprint(file)),
      }
    }
    expect(joinParts(expected.file)).toBe(hex(file))
    const { info, key } = bodyKey(fields, vaultKey)
    return {
      info: hex(info),
      body_key: hex(key),
      file: expected.file,
      fingerprint: hex(fingerprint(file)),
    }
  },

  'pairing': (input, expected) => runCode('pairing', input, expected),
  'storage-update': (input, expected) => runCode('storage', input, expected),

  'local-secret': (input) => {
    const ids = [
      unhex(input.vault_key),
      unhex(input.vault_id),
      unhex(input.device_id),
      input.purpose as LocalPurpose,
    ] as const
    if ('local_secret' in input) {
      return {
        plain: hex(openLocalSecret(...ids, unhex(input.local_secret))),
      }
    }
    const secret = sealLocalSecret(...ids, unhex(input.nonce), unhex(input.plain))
    expect(hex(openLocalSecret(...ids, secret))).toBe(input.plain)
    const { info, key } = localSecretKey(...ids)
    return {
      info: hex(info),
      key: hex(key),
      local_secret: hex(secret),
    }
  },

  'passkey': (input) => {
    const vaultId = unhex(input.vault_id)
    const secret = unhex(input.secret)
    const lock = 'lock_key' in input || 'sealed_lock_key' in input
    const purpose = lock ? 'passkey/lock' : 'passkey'
    const plain = lock ? 'lock_key' : 'vault_key'
    const field = lock ? 'sealed_lock_key' : 'sealed_key'
    if (field in input) {
      return {
        [plain]: hex(openWithPasskey(purpose, vaultId, secret, unhex(input[field]))),
      }
    }
    const sealed = sealForPasskey(purpose, unhex(input[plain]), vaultId, secret, unhex(input.nonce))
    expect(hex(openWithPasskey(purpose, vaultId, secret, sealed))).toBe(input[plain])
    const { info, key } = passkeyKey(purpose, vaultId, secret)
    return {
      info: hex(info),
      key: hex(key),
      [field]: hex(sealed),
    }
  },

  'body': (input, expected) => {
    const cbor = unhex(joinParts(input.cbor))
    if ('value' in input)
      expect(hex(encode(fromJson(input.value)))).toBe(hex(cbor))
    const body = readBody(cbor, input.min_reader, unhex(input.device_id))
    if (input.min_reader === 1)
      expect(hex(encode(body))).toBe(hex(cbor))
    const results: Fields = {
      value: toJson(body),
    }
    if ('slots' in input)
      results.content_digest = hex(contentDigest(body, unhex(input.slots)))
    expect('content_digest' in expected).toBe('slots' in input)
    return results
  },

  'fields': (input) => {
    if ('history' in input) {
      const { current, replaced, hasConflict } = readHistory(fromJson(input.history))
      return {
        current: toJson(current),
        replaced: replaced.map(toJson),
        conflict: hasConflict,
      }
    }
    if ('list' in input) {
      const [list, other] = [input.list, input.other].map(list => fromJson(list) as Parameters<typeof joinLists>[0])
      const joined = toJson(joinLists(list!, other!))
      expect(toJson(joinLists(other!, list!))).toEqual(joined)
      return {
        covers: coversList(list!, other!),
        joined,
      }
    }
    return {
      joined: joinBothWays(input.a, input.b, (a, b) => toJson(joinFields(fromJson(a), fromJson(b)))),
    }
  },

  'merge': (input, expected) => {
    if ('a_slots' in input) {
      expected.merged_slots = joinParts(expected.merged_slots)
      const joinHex = (a: string, b: string): string => hex(writeSlots(joinSlots(readSlots(unhex(a)), readSlots(unhex(b)))))
      return {
        merged_slots: joinBothWays(joinParts(input.a_slots), joinParts(input.b_slots), joinHex),
      }
    }
    return {
      merged: joinBothWays(input.a, input.b, mergeJson),
    }
  },

  'erase': (input) => {
    if ('files' in input) {
      return {
        merged: input.files.reduce(mergeJson),
      }
    }
    return {
      merged: joinBothWays(input.a, input.b, mergeJson),
    }
  },

  'split': ({ shared, old, new: fresh, common }) =>
    ({
      shared: checkedShared(toJson(splitShared(mapFromJson(checkedShared(shared)), unhex(old), unhex(fresh), BigInt(common)))),
    }),

  'site-passkey': sitePasskeyCase,
  ...vaultAreas,
}

function readWholeSlot(text: string): Slot {
  const { slot, length } = readSlot(unhex(text))
  expect(length * 2).toBe(text.length)
  return slot
}

function slotInputs(input: Fields): SlotInputs {
  return {
    tick: BigInt(input.tick),
    deviceId: unhex(input.device_id),
    slotSalt: unhex(input.slot_salt),
    nonce: unhex(input.nonce),
  }
}

function openedKeys({ vaultKey, lockKey }: ReturnType<typeof openSlot>): Fields {
  return {
    vault_key: hex(vaultKey),
    lock_key: hex(lockKey),
  }
}

function slotResults({ root, wrap, check, aad, wrappedKeys, slot }: ReturnType<typeof makeSlot>): Fields {
  return {
    root: hex(root),
    wrap: hex(wrap),
    check: hex(check),
    aad: hex(aad),
    wrapped_keys: hex(wrappedKeys),
    slot: hex(writeSlots([slot])),
  }
}

/**
 * The key of the unlocked vault, or `null` without one. Only a case with a whole storage update code uses it.
 * It is that of format.md, section 12, unless the case has another.
 */
function unlockedKey(purpose: 'pairing' | 'storage', input: Fields): Uint8Array | null {
  if (purpose === 'pairing')
    return null
  if (!('vault_key' in input))
    return EXAMPLE_VAULT_KEY
  return input.vault_key === null
    ? null
    : unhex(input.vault_key)
}

function runCode(purpose: 'pairing' | 'storage', input: Fields, expected: Fields): Fields {
  if (!('password_random' in input)) {
    const cbor = 'code' in input
      ? openCode(purpose, unlockedKey(purpose, input), joinParts(input.code), input.password)
      : unhex(joinParts(input.cbor))
    if ('contents' in input)
      expect(hex(encode(fromJson(input.contents)))).toBe(hex(cbor))
    const contents = readCodeContents(purpose, cbor)
    if ('unlocked_vault' in input)
      checkUnlockedVault(contents, unhex(input.unlocked_vault))
    return {
      contents: toJson(contents),
    }
  }
  const contents = 'cbor' in input
    ? decode(unhex(joinParts(input.cbor)))
    : fromJson(input.contents)
  const vaultKey = unlockedKey(purpose, input)
  const { password, cbor, header, hash, key, code } = writeCode(purpose, vaultKey, unhex(input.password_random), unhex(input.salt), unhex(input.nonce), contents)
  if ('error' in expected)
    return notRefused
  expect(password).toBe(inGroups(randomSymbols(unhex(input.password_random))))
  expect(toJson(readCodeContents(purpose, openCode(purpose, vaultKey, code, password)))).toEqual(toJson(contents))
  if (!('code' in expected))
    return {}
  return {
    password,
    cbor: hex(cbor),
    header: hex(header),
    hash: hex(hash),
    key: hex(key),
    code,
  }
}

/** Shared contents, after the checks of a body with empty notes. */
function checkedShared(shared: any): any {
  const body = new Map([
    ...mapFromJson(shared),
    [
      5n,
      mapFromJson({
        1: [],
        2: [],
        3: '0',
        4: '0',
      }),
    ],
  ])
  readBody(encode(body), 1, bigEndian(0, 8))
  return shared
}

function mergeJson(a: any, b: any): any {
  return checkedShared(toJson(mergeShared(mapFromJson(checkedShared(a)), mapFromJson(checkedShared(b)))))
}

/** Joins in both orders, and the result with each side and with itself. */
function joinBothWays<T>(a: T, b: T, join: (a: T, b: T) => T): T {
  const joined = join(a, b)
  expect(join(b, a)).toEqual(joined)
  for (const again of [a, b, joined]) {
    expect(join(joined, again)).toEqual(joined)
    expect(join(again, joined)).toEqual(joined)
  }
  return joined
}

function runCase(run: Run, { input, expect: expected }: Case): void {
  const watchedInput = watchFields(input)
  let results: Fields
  try {
    results = run(watchedInput.fields, expected)
  }
  catch (error) {
    if (!(error instanceof VaultError))
      throw error
    results = { error: error.code }
  }
  expect(results).toEqual(expected)
  expect(watchedInput.unread()).toEqual([])
}

describe('vectors', () => {
  // `sync.json` is about storage and not the format: the extension tests it.
  it('has a test for each file', () => {
    const files = readdirSync(vectorsFolder).filter(name => name.endsWith('.json') && name !== 'sync.json')
    expect(Object.keys(areas).map(area => `${area}.json`).sort()).toEqual(files.sort())
  })

  it.each(Object.keys(areas))('%s', (area) => {
    const failures: string[] = []
    for (const one of readCases(area)) {
      try {
        runCase(areas[area]!, one)
      }
      catch (error) {
        failures.push(`${one.name}: ${(error as Error).message.slice(0, 1000)}`)
      }
    }
    expect(failures).toEqual([])
  })
})

it('calculates the secret key from the vault key', () => {
  expect(hex(secretKeyOf(EXAMPLE_VAULT_KEY, EXAMPLE_VAULT_ID))).toBe('c8d83d248ca2ef3f927e81fdb9890780')
})
