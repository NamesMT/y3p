// format.md, sections 3, 5 and 6: vault files.

import type { Credential, Slot } from './slots.ts'
import { bigEndian, equal, FORMAT_VERSION, isZero, join, label, readNumber, utf8 } from './bytes.ts'
import { deriveKey, open, seal, sha256 } from './crypto.ts'
import { check } from './errors.ts'
import { checkCredential, MAX_SLOTS_BYTES, openSlot, PASSWORD_SLOT, readSlots, RECOVERY_SLOT } from './slots.ts'

export interface Place {
  vaultId: Uint8Array
  deviceId: Uint8Array
}

export interface HeaderFields extends Place {
  sequence: bigint
  minReader: number
  fileSalt: Uint8Array
  nonce: Uint8Array
  /** The slots bytes. */
  slots: Uint8Array
}

export interface OpenedHeader extends HeaderFields {
  slotList: Slot[]
  header: Uint8Array
  body: Uint8Array
}

const MAGIC = utf8('Y3PV')
const VAULT_FILE = 1
const FIXED_LENGTH = 101
const TAG_LENGTH = 16
const BLOCK = 32_768
const MAX_FILE_BYTES = 16_777_216
const MAX_STORED_BYTES = 4_194_304

export const fingerprint = (file: Uint8Array): Uint8Array => sha256(file)

export function bodyKey(fields: HeaderFields, vaultKey: Uint8Array) {
  const info = join(label('file'), fields.vaultId, fields.deviceId, bigEndian(fields.sequence, 8))
  return {
    info,
    key: deriveKey(vaultKey, fields.fileSalt, info),
  }
}

/** Section 3, and steps 4 and 5 of section 5. */
export function writeFile(fields: HeaderFields, vaultKey: Uint8Array, contents: Uint8Array): Uint8Array {
  const header = join(
    MAGIC,
    bigEndian(FORMAT_VERSION, 2),
    Uint8Array.of(VAULT_FILE),
    fields.vaultId,
    fields.deviceId,
    bigEndian(fields.sequence, 8),
    bigEndian(fields.minReader, 2),
    fields.fileSalt,
    fields.nonce,
    bigEndian(fields.slots.length, 4),
    fields.slots,
  )
  const plain = new Uint8Array(Math.ceil((4 + contents.length) / BLOCK) * BLOCK)
  plain.set(bigEndian(contents.length, 4))
  plain.set(contents, 4)
  const file = join(header, seal(bodyKey(fields, vaultKey).key, fields.nonce, header, plain))
  check(fields.slots.length <= MAX_SLOTS_BYTES && file.length <= MAX_FILE_BYTES, 'TooLarge')
  return file
}

/** Section 6, steps 2 to 6. */
function readStart(file: Uint8Array): void {
  const magic = file.slice(0, 4)
  check(equal(magic, MAGIC.slice(0, magic.length)), 'UnknownFormat') // 2
  check(file.length >= 6, 'Damaged') // 3
  check(readNumber(file.slice(4, 6)) === FORMAT_VERSION, 'UnknownFormat') // 4
  check(file.length >= 7, 'Damaged') // 5
  check(file[6] === VAULT_FILE, 'NeedsNewerVersion') // 6
}

/** Section 6, for a file from storage: one over 4 MiB is not opened. */
export function checkStoredSize(file: Uint8Array): void {
  if (file.length > MAX_STORED_BYTES) {
    readStart(file.slice(0, 7))
    check(false, 'TooLarge')
  }
}

/** Section 6, steps 1 to 11. */
export function readHeader(file: Uint8Array, place?: Place): OpenedHeader {
  check(file.length <= MAX_FILE_BYTES, 'TooLarge') // 1
  readStart(file)
  check(file.length >= FIXED_LENGTH, 'Damaged') // 7
  const sequence = readNumber(file.slice(31, 39))
  const minReader = Number(readNumber(file.slice(39, 41)))
  check(sequence !== 0n && minReader !== 0, 'Damaged')
  const n = Number(readNumber(file.slice(97, 101)))
  check(n <= MAX_SLOTS_BYTES, 'TooLarge') // 8
  const bodyLength = file.length - FIXED_LENGTH - n - TAG_LENGTH
  check(bodyLength >= BLOCK && bodyLength % BLOCK === 0, 'Damaged') // 9
  const slots = file.slice(FIXED_LENGTH, FIXED_LENGTH + n)
  const slotList = readSlots(slots) // 10
  const vaultId = file.slice(7, 23)
  const deviceId = file.slice(23, 31)
  if (place !== undefined)
    check(equal(vaultId, place.vaultId) && equal(deviceId, place.deviceId), 'WrongPlace') // 11
  return {
    vaultId,
    deviceId,
    sequence,
    minReader,
    fileSalt: file.slice(41, 73),
    nonce: file.slice(73, 97),
    slots,
    slotList,
    header: file.slice(0, FIXED_LENGTH + n),
    body: file.slice(FIXED_LENGTH + n),
  }
}

/** Section 6, steps 13 and 14: the contents. */
export function openBody(header: OpenedHeader, vaultKey: Uint8Array): Uint8Array {
  const plain = open(bodyKey(header, vaultKey).key, header.nonce, header.header, header.body)
  check(plain !== undefined, 'Damaged') // 13
  const end = 4 + Number(readNumber(plain.slice(0, 4))) // 14
  check(end <= plain.length && plain.length - end < BLOCK && isZero(plain.slice(end)), 'Damaged')
  return plain.slice(4, end)
}

/** "Opening one file", without reading the contents. */
export function openFile(file: Uint8Array, credential: Credential | { vaultKey: Uint8Array }, place?: Place) {
  if ('vaultKey' in credential) // 1
    check(credential.vaultKey.length === 32, 'InvalidValue')
  else
    checkCredential(credential)
  const header = readHeader(file, place) // 2
  let vaultKey: Uint8Array // 3
  if ('vaultKey' in credential) {
    vaultKey = credential.vaultKey
  }
  else {
    const type = 'password' in credential
      ? PASSWORD_SLOT
      : RECOVERY_SLOT
    vaultKey = openSlot(header.vaultId, header.slotList.find(slot => slot.type === type)!, credential).vaultKey
  }
  return {
    header,
    vaultKey,
    contents: openBody(header, vaultKey),
  } // 4
}
