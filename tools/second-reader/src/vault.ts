// merging.md, section 7, "The saved vault": an open vault, and the file that it came from.

import type { CborMap, Value } from './cbor.ts'
import type { Clock, Upload } from './clock.ts'
import type { Place } from './file.ts'
import type { Entries, ErasedEntries, Records, Trash } from './merge.ts'
import type { List, Stamp } from './shapes.ts'
import type { Slot } from './slots.ts'
import { contentDigest, readBody, sharedOf } from './body.ts'
import { equal } from './bytes.ts'
import { encode } from './cbor.ts'
import { noteTime, raiseClock } from './clock.ts'
import { check } from './errors.ts'
import { coversList, joinPairs } from './fields.ts'
import { fingerprint, openFile, writeFile } from './file.ts'
import { writeSlots } from './slots.ts'

export const MAX_UPLOAD_BYTES = 4_194_304
const MAX_FILE_BYTES = 16_777_216
const MAX_SLOTS_BYTES = 262_144
const MAX_OWN_UPLOADS = 1000

/** A genuine file, with its contents. */
export interface VaultFile extends Place {
  sequence: bigint
  fingerprint: Uint8Array
  size: number
  shared: CborMap
  notes: CborMap
  slots: Slot[]
}

export type Mark = 'none' | 'started' | 'finished'

/** About the last finished upload. */
export interface Finished {
  digest: Uint8Array
  clock: bigint
  repeats: number
}

export interface Vault extends Place {
  vaultKey: Uint8Array
  shared: CborMap
  notes: CborMap
  slots: Slot[]
  /** The sequence of the next file. */
  next: bigint
  saved?: VaultFile
  finished?: Finished
  isReadOnly: boolean
  isRemoved: boolean
  clock: Clock
}

export const shortOf = (whole: Uint8Array): Uint8Array => whole.slice(0, 8)

/** Reads a genuine file, whose minimum reader version is 1. */
export function readVaultFile(file: Uint8Array, vaultKey: Uint8Array, place?: Place): VaultFile {
  const { header, contents } = openFile(file, { vaultKey }, place)
  check(header.minReader === 1, 'NeedsNewerVersion')
  const body = readBody(contents, header.minReader, header.deviceId)
  return {
    vaultId: header.vaultId,
    deviceId: header.deviceId,
    sequence: header.sequence,
    fingerprint: fingerprint(file),
    size: file.length,
    shared: sharedOf(body),
    notes: body.get(5n) as CborMap,
    slots: header.slotList,
  }
}

/** A copy that an edit or a round can change. Values inside the maps are never changed, only replaced. */
export function copyOf(vault: Vault): Vault {
  return {
    ...vault,
    shared: new Map(vault.shared),
    notes: new Map(vault.notes),
  }
}

export function digestOf(vault: Pick<Vault, 'shared' | 'slots'>): Uint8Array {
  return contentDigest(vault.shared, writeSlots(vault.slots))
}

export const ownUploads = (notes: CborMap): Upload[] => notes.get(1n) as Upload[]

/** Adds a file of this device to notes 1, unless it is there already. */
export function addUpload(notes: CborMap, { sequence, fingerprint, notes: inside }: VaultFile): void {
  const uploads = ownUploads(notes)
  const short = shortOf(fingerprint)
  if (!uploads.some(([, other]) => equal(other, short))) {
    notes.set(1n, uploads.concat([
      [
        sequence,
        short,
        inside.get(3n) as bigint,
      ],
    ]).slice(-MAX_OWN_UPLOADS))
  }
}

/** Opening the saved file. */
export function openSaved(file: VaultFile, vaultKey: Uint8Array, mark: Mark, checkTheClock: (notes: CborMap) => Clock): Vault {
  const notes = new Map(file.notes)
  notes.delete(6n) // Section 14: only one file has the notice.
  raiseClock(notes, file.notes, file.shared, file.slots) // 1
  if (mark !== 'none') // 2
    addUpload(notes, file)
  if (mark === 'finished') { // 3
    notes.set(7n, [
      file.sequence,
      digestOf(file),
    ])
  }
  const clock = checkTheClock(notes)
  noteTime(notes, clock)
  return {
    vaultId: file.vaultId,
    deviceId: file.deviceId,
    vaultKey,
    shared: file.shared,
    notes,
    slots: file.slots,
    next: file.sequence + 1n,
    saved: file,
    isReadOnly: false,
    isRemoved: false,
    clock,
  }
}

/** format.md, section 5: writing a file. */
export function sealVault(vault: Vault, fileSalt: Uint8Array, nonce: Uint8Array, notes = vault.notes): Uint8Array {
  check(!vault.isReadOnly, 'ReadOnly')
  check(vault.next < 2n ** 64n, 'ClockExhausted')
  const sealed = new Map(notes)
  noteTime(sealed, vault.clock)
  checkSize({ ...vault, notes: sealed })
  const file = writeFile({
    vaultId: vault.vaultId,
    deviceId: vault.deviceId,
    sequence: vault.next,
    minReader: 1,
    fileSalt,
    nonce,
    slots: writeSlots(vault.slots),
  }, vault.vaultKey, encode(new Map(vault.shared).set(5n, sealed)))
  readVaultFile(file, vault.vaultKey, vault)
  return file
}

/** format.md, section 5, step 5. */
export function checkSize({ shared, notes, slots }: Pick<Vault, 'shared' | 'notes' | 'slots'>, most = MAX_FILE_BYTES): void {
  const largest = new Map(notes).set(7n, [
    2n ** 64n - 1n,
    new Uint8Array(32),
  ])
  const contents = encode(new Map(shared).set(5n, largest)).length
  const slotBytes = writeSlots(slots).length
  check(slotBytes <= MAX_SLOTS_BYTES, 'TooLarge')
  check(101 + slotBytes + Math.ceil((4 + contents) / 32_768) * 32_768 + 16 <= most, 'TooLarge')
}

// Entries

export const entriesOf = (shared: CborMap): Entries => shared.get(3n) as Entries
export const erasedOf = (shared: CborMap): ErasedEntries => shared.get(4n) as ErasedEntries
export const devicesOf = (shared: CborMap): Records => shared.get(2n) as Records

export function lookUp<T>(pairs: [Uint8Array, T][], id: Uint8Array): T | undefined {
  return pairs.find(([other]) => equal(other, id))?.[1]
}

/** The pairs with this one, in place of any with the same id. */
export function withPair<T>(pairs: [Uint8Array, T][], id: Uint8Array, value: T): [Uint8Array, T][] {
  return joinPairs(withoutId(pairs, id), [
    [id, value],
  ], (_, y) => y)
}

export function withoutId<T>(pairs: [Uint8Array, T][], id: Uint8Array): [Uint8Array, T][] {
  return pairs.filter(([other]) => !equal(other, id))
}

export function isInTrash(entry: CborMap): boolean {
  const trash = entry.get(4n) as Trash | undefined
  return trash !== undefined && coversList(trash[1], entry.get(2n) as List)
}

export const isVisible = (entry: CborMap | undefined): entry is CborMap => entry !== undefined && !isInTrash(entry)

/** merging.md, section 7, step 1, and section 6, check 1. */
export function wasRemoved({ isRemoved, shared, deviceId }: Vault): boolean {
  return isRemoved || (lookUp(devicesOf(shared), deviceId)?.has(4n) ?? false)
}

export function checkTakesEdits(vault: Vault): void {
  check(!vault.isReadOnly && !wasRemoved(vault), 'ReadOnly')
}

export const included = (entry: CborMap): List => entry.get(2n) as List
export const recordOf = (entry: CborMap): CborMap => entry.get(3n) as CborMap

/** The list with one more stamp. */
export function addStamp(list: List, [tick, deviceId]: Stamp): List {
  return joinPairs(list, [
    [deviceId, tick],
  ], (x, y) => x > y
    ? x
    : y)
}

export const valueOf = (field: Value | undefined): Value | undefined => (field as Value[] | undefined)?.[2]
