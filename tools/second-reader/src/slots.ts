// format.md, section 4: slots.

import { bigEndian, compare, equal, FORMAT_VERSION, isZero, join, label, MAX_TICK, readNumber } from './bytes.ts'
import { expand, extract, hashPassword, open, seal, sha256 } from './crypto.ts'
import { check } from './errors.ts'

export interface Slot {
  type: number
  id: Uint8Array
  tick: bigint
  deviceId: Uint8Array
  contents: Uint8Array
}

export const PASSWORD_SLOT = 1
export const RECOVERY_SLOT = 2
export const MAX_SLOTS_BYTES = 262_144
export const PASSWORD_BYTES = 185
const HEAD_LENGTH = 37
const NO_ID = new Uint8Array(16)

export type Credential = { password: Uint8Array, secretKey: Uint8Array } | { recoveryCode: Uint8Array }

/** "Opening one file", step 1, for what is given as bytes. */
export function checkCredential(credential: Credential): void {
  const key = 'password' in credential
    ? credential.secretKey
    : credential.recoveryCode
  check(key.length === 16, 'InvalidValue')
}

/** A password slot of a later version: empty, or with another setting than 1 or 2. */
export function isLaterPassword({ type, contents }: Slot): boolean {
  return type === PASSWORD_SLOT && contents[0] !== 1 && contents[0] !== 2
}

/** What the slots are ordered by. */
export const slotKey = (slot: Slot): Uint8Array => join(Uint8Array.of(slot.type), slot.id)

/** Splits the slots bytes, and does all checks of section 6, step 10. */
export function readSlots(input: Uint8Array): Slot[] {
  const slots: Slot[] = []
  for (let rest = input; rest.length > 0;) {
    const { slot, length } = readSlot(rest)
    if (slots.length > 0)
      check(compare(slotKey(slots.at(-1)!), slotKey(slot)) < 0, 'Damaged')
    slots.push(slot)
    rest = rest.slice(length)
  }
  for (const type of [PASSWORD_SLOT, RECOVERY_SLOT])
    check(slots.filter(slot => slot.type === type).length === 1, 'Damaged')
  return slots
}

/** Reads the first slot in `input`. */
export function readSlot(input: Uint8Array): { slot: Slot, length: number } {
  check(input.length >= HEAD_LENGTH, 'Damaged')
  const length = HEAD_LENGTH + Number(readNumber(input.slice(33, 37)))
  check(input.length >= length, 'Damaged')
  const slot: Slot = {
    type: input[0]!,
    id: input.slice(1, 17),
    tick: readNumber(input.slice(17, 25)),
    deviceId: input.slice(25, 33),
    contents: input.slice(HEAD_LENGTH, length),
  }
  check(slot.tick >= 1n && slot.tick <= MAX_TICK, 'Damaged')
  if (slot.type === PASSWORD_SLOT)
    check(isZero(slot.id) && (isLaterPassword(slot) || slot.contents.length === PASSWORD_BYTES), 'Damaged')
  if (slot.type === RECOVERY_SLOT)
    check(isZero(slot.id) && (slot.contents.length === 168 || slot.contents.length === 0), 'Damaged')
  return { slot, length }
}

export function writeSlots(slots: Slot[]): Uint8Array {
  return join(...slots.map(({ type, id, tick, deviceId, contents }) =>
    join(Uint8Array.of(type), id, bigEndian(tick, 8), deviceId, bigEndian(contents.length, 4), contents)))
}

export const slotsFingerprint = (slots: Uint8Array): Uint8Array => sha256(slots)

function slotAad(vaultId: Uint8Array, slot: Omit<Slot, 'contents'>, setting: number): Uint8Array {
  return join(bigEndian(FORMAT_VERSION, 2), Uint8Array.of(slot.type), slot.id, vaultId, bigEndian(slot.tick, 8), slot.deviceId, Uint8Array.of(setting))
}

/** `root`, `wrap` and `check` of a slot, and for a password slot also `hash`. */
function slotKeys(credential: Credential, vaultId: Uint8Array, slotSalt: Uint8Array, hashSalt: Uint8Array, setting: number) {
  const isPassword = 'password' in credential
  const hash = isPassword
    ? hashPassword(credential.password, hashSalt, setting)
    : undefined
  const root = extract(slotSalt, isPassword
    ? join(hash!, credential.secretKey)
    : credential.recoveryCode)
  const name = isPassword ? 'password' : 'recovery'
  return {
    hash,
    root,
    wrap: expand(root, join(label(`${name}/wrap`), vaultId)),
    check: expand(root, join(label(`${name}/check`), vaultId)),
  }
}

export interface SlotInputs {
  tick: bigint
  deviceId: Uint8Array
  /** For a password slot only. */
  setting?: number
  hashSalt?: Uint8Array
  slotSalt: Uint8Array
  nonce: Uint8Array
}

export function makeSlot(vaultId: Uint8Array, credential: Credential, vaultKey: Uint8Array, lockKey: Uint8Array, inputs: SlotInputs) {
  const { tick, deviceId, setting = 0, hashSalt = new Uint8Array(), slotSalt, nonce } = inputs
  const type = 'password' in credential
    ? PASSWORD_SLOT
    : RECOVERY_SLOT
  const keys = slotKeys(credential, vaultId, slotSalt, hashSalt, setting)
  const head = { type, id: NO_ID, tick, deviceId }
  const aad = slotAad(vaultId, head, setting)
  const wrappedKeys = seal(keys.wrap, nonce, aad, join(vaultKey, lockKey))
  const start = type === PASSWORD_SLOT
    ? join(Uint8Array.of(setting), hashSalt)
    : new Uint8Array()
  const slot: Slot = {
    ...head,
    contents: join(start, slotSalt, nonce, wrappedKeys, keys.check),
  }
  return { ...keys, aad, wrappedKeys, slot }
}

export function emptyRecoverySlot(tick: bigint, deviceId: Uint8Array): Slot {
  return {
    type: RECOVERY_SLOT,
    id: NO_ID,
    tick,
    deviceId,
    contents: new Uint8Array(),
  }
}

/** Only the vault key stays with the open vault. */
export function openSlot(vaultId: Uint8Array, slot: Slot, credential: Credential) {
  checkCredential(credential)
  check(!isLaterPassword(slot), 'NeedsNewerVersion') // 1
  check(slot.contents.length > 0, 'WrongCredential')
  const start = slot.type === PASSWORD_SLOT
    ? 17
    : 0
  const setting = start === 0
    ? 0
    : slot.contents[0]!
  const hashSalt = slot.contents.slice(1, 17)
  const rest = slot.contents.slice(start)
  const keys = slotKeys(credential, vaultId, rest.slice(0, 32), hashSalt, setting)
  check(equal(keys.check, rest.slice(136)), 'WrongCredential') // 2. Not in constant time: this tool is only for tests.
  const plain = open(keys.wrap, rest.slice(32, 56), slotAad(vaultId, slot, setting), rest.slice(56, 136))
  check(plain !== undefined, 'Damaged') // 3
  return {
    vaultKey: plain.slice(0, 32),
    lockKey: plain.slice(32),
  }
}
